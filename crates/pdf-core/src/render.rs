use crate::{PdfError, Result};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, render,
};
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageExportFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedPage {
    pub page_number: u32,
    pub width: u32,
    pub height: u32,
    pub png_bytes: Vec<u8>,
}

fn pixmap_to_rgba_image(pixmap: &hayro::vello_cpu::Pixmap) -> Result<RgbaImage> {
    let width = pixmap.width() as u32;
    let height = pixmap.height() as u32;
    let raw = pixmap.data_as_u8_slice();

    // vello_cpu::Pixmap stores premultiplied RGBA8; un-premultiply onto white paper background
    let mut out = Vec::with_capacity(raw.len());
    for px in raw.as_chunks::<4>().0 {
        let a = px[3] as u32;
        if a == 255 {
            out.extend_from_slice(&[px[0], px[1], px[2], 255]);
        } else if a == 0 {
            out.extend_from_slice(&[255, 255, 255, 255]);
        } else {
            // Composite premultiplied pixel over solid white paper: C_out = C_premul + (255 - a)
            let inv = 255 - a;
            let r = (px[0] as u32 + inv).min(255) as u8;
            let g = (px[1] as u32 + inv).min(255) as u8;
            let b = (px[2] as u32 + inv).min(255) as u8;
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }

    RgbaImage::from_raw(width, height, out)
        .ok_or_else(|| PdfError::Render("Failed to construct RGBA buffer from pixmap".into()))
}

pub fn render_page_png_from_bytes(
    pdf_bytes: Vec<u8>,
    page_1based: u32,
    scale: f32,
) -> Result<RenderedPage> {
    let clamped_scale = scale.clamp(0.15, 4.0);
    let pdf = Pdf::new(Arc::new(pdf_bytes))
        .map_err(|e| PdfError::Render(format!("Could not parse PDF for rendering: {e:?}")))?;
    let pages = pdf.pages();
    let total = pages.len() as u32;
    if page_1based == 0 || page_1based > total {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total,
        });
    }

    let page = &pages[(page_1based - 1) as usize];
    let cache = RenderCache::new();
    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let pixmap_settings = PixmapSettings {
        x_scale: clamped_scale,
        y_scale: clamped_scale,
        ..Default::default()
    };

    let pixmap = render(
        page,
        &cache,
        &interpreter_settings,
        &render_settings,
        &pixmap_settings,
    );
    let rgba = pixmap_to_rgba_image(&pixmap)?;
    let width = rgba.width();
    let height = rgba.height();

    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba).write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;

    Ok(RenderedPage {
        page_number: page_1based,
        width,
        height,
        png_bytes,
    })
}

pub fn render_page_png(path: &Path, page_1based: u32, scale: f32) -> Result<RenderedPage> {
    let bytes = std::fs::read(path)?;
    render_page_png_from_bytes(bytes, page_1based, scale)
}

const MAX_CACHED_DOCS: usize = 4;
const MAX_CACHED_PAGES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
struct DocKey {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl DocKey {
    fn from_path(path: &Path) -> Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PageKey {
    doc: DocKey,
    page: u32,
    scale_milli: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderCacheStats {
    pub doc_hits: u64,
    pub doc_misses: u64,
    pub page_hits: u64,
    pub page_misses: u64,
}

struct CachedDoc {
    key: DocKey,
    pdf: Arc<Pdf>,
}

struct RenderCacheInner {
    docs: VecDeque<CachedDoc>,
    pages: VecDeque<(PageKey, Arc<RenderedPage>)>,
    stats: RenderCacheStats,
}

#[derive(Clone, Default)]
pub struct PdfRenderCache {
    inner: Arc<Mutex<RenderCacheInner>>,
}

impl Default for RenderCacheInner {
    fn default() -> Self {
        Self {
            docs: VecDeque::with_capacity(MAX_CACHED_DOCS),
            pages: VecDeque::with_capacity(MAX_CACHED_PAGES),
            stats: RenderCacheStats::default(),
        }
    }
}

impl PdfRenderCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stats(&self) -> RenderCacheStats {
        self.inner.lock().map(|g| g.stats).unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.docs.clear();
            guard.pages.clear();
        }
    }

    fn get_or_load_doc(&self, key: &DocKey) -> Result<Arc<Pdf>> {
        if let Ok(mut guard) = self.inner.lock()
            && let Some(pos) = guard.docs.iter().position(|d| &d.key == key)
        {
            let entry = guard.docs.remove(pos).expect("position valid");
            let pdf = Arc::clone(&entry.pdf);
            guard.docs.push_back(entry);
            guard.stats.doc_hits += 1;
            return Ok(pdf);
        }

        let bytes = std::fs::read(&key.path)?;
        let pdf =
            Arc::new(Pdf::new(Arc::new(bytes)).map_err(|e| {
                PdfError::Render(format!("Could not parse PDF for rendering: {e:?}"))
            })?);

        if let Ok(mut guard) = self.inner.lock() {
            guard.stats.doc_misses += 1;
            guard.docs.retain(|d| d.key.path != key.path);
            if guard.docs.len() >= MAX_CACHED_DOCS {
                guard.docs.pop_front();
            }
            guard.docs.push_back(CachedDoc {
                key: key.clone(),
                pdf: Arc::clone(&pdf),
            });
            guard
                .pages
                .retain(|(pk, _)| pk.doc.path != key.path || &pk.doc == key);
        }
        Ok(pdf)
    }

    pub fn render_page_png(
        &self,
        path: &Path,
        page_1based: u32,
        scale: f32,
    ) -> Result<Arc<RenderedPage>> {
        let clamped_scale = scale.clamp(0.15, 4.0);
        let scale_milli = (clamped_scale * 1000.0).round() as u32;
        let doc_key = DocKey::from_path(path)?;
        let page_key = PageKey {
            doc: doc_key.clone(),
            page: page_1based,
            scale_milli,
        };

        if let Ok(mut guard) = self.inner.lock()
            && let Some(pos) = guard.pages.iter().position(|(k, _)| k == &page_key)
        {
            let (k, v) = guard.pages.remove(pos).expect("position valid");
            let out = Arc::clone(&v);
            guard.pages.push_back((k, v));
            guard.stats.page_hits += 1;
            return Ok(out);
        }

        let pdf = self.get_or_load_doc(&doc_key)?;
        let pages = pdf.pages();
        let total = pages.len() as u32;
        if page_1based == 0 || page_1based > total {
            return Err(PdfError::PageOutOfRange {
                page: page_1based,
                total,
            });
        }

        let page = &pages[(page_1based - 1) as usize];
        let cache = RenderCache::new();
        let interpreter_settings = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings {
            x_scale: clamped_scale,
            y_scale: clamped_scale,
            ..Default::default()
        };

        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );
        let rgba = pixmap_to_rgba_image(&pixmap)?;
        let width = rgba.width();
        let height = rgba.height();

        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgba8(rgba)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;

        let rendered = Arc::new(RenderedPage {
            page_number: page_1based,
            width,
            height,
            png_bytes,
        });

        if let Ok(mut guard) = self.inner.lock() {
            guard.stats.page_misses += 1;
            guard.pages.retain(|(k, _)| k != &page_key);
            if guard.pages.len() >= MAX_CACHED_PAGES {
                guard.pages.pop_front();
            }
            guard.pages.push_back((page_key, Arc::clone(&rendered)));
        }

        Ok(rendered)
    }
}

pub fn export_pages_to_images(
    input: &Path,
    output_dir: &Path,
    format: ImageExportFormat,
    dpi: f32,
    pages: Option<&[u32]>,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(output_dir)?;
    let bytes = std::fs::read(input)?;
    let pdf = Pdf::new(Arc::new(bytes))
        .map_err(|e| PdfError::Render(format!("Could not parse PDF for export: {e:?}")))?;

    let all_pages = pdf.pages();
    let total = all_pages.len() as u32;
    let target_pages: Vec<u32> = match pages {
        Some(list) if !list.is_empty() => {
            for &p in list {
                if p == 0 || p > total {
                    return Err(PdfError::PageOutOfRange { page: p, total });
                }
            }
            list.to_vec()
        }
        _ => (1..=total).collect(),
    };

    let scale = (dpi / 72.0).clamp(0.5, 5.0);
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "page".into());

    let cache = RenderCache::new();
    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let pixmap_settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        ..Default::default()
    };

    let mut written = Vec::with_capacity(target_pages.len());
    for p in target_pages {
        let page = &all_pages[(p - 1) as usize];
        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );
        let rgba = pixmap_to_rgba_image(&pixmap)?;
        let dyn_img = DynamicImage::ImageRgba8(rgba);

        let ext = match format {
            ImageExportFormat::Png => "png",
            ImageExportFormat::Jpeg => "jpg",
        };
        let out_path = output_dir.join(format!("{stem}_page_{p:03}.{ext}"));
        match format {
            ImageExportFormat::Png => dyn_img.save_with_format(&out_path, ImageFormat::Png)?,
            ImageExportFormat::Jpeg => {
                dyn_img
                    .to_rgb8()
                    .save_with_format(&out_path, ImageFormat::Jpeg)?;
            }
        }
        written.push(out_path);
    }

    Ok(written)
}
