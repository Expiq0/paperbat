use crate::{PdfError, Result};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, render,
};
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
