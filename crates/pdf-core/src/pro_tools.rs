use crate::edit_in_place::{mat_point, norm_rect_to_pdf, page_rotation};
use crate::page::{begin_overlay, displayed_size, displayed_to_user, winansi};
use crate::{PdfError, Result, RgbColor, extract_text, render_page_png};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use lopdf::{
    Document, Object, ObjectId, Stream,
    content::{Content, Operation},
    dictionary,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NormPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CropMargins {
    /// Fractions of page dimensions to trim (0.0..=0.4)
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderFooterConfig {
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub include_page_numbers: bool,
    pub bates_prefix: Option<String>,
    pub bates_start: u32,
    pub font_size: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareReport {
    pub page_number: u32,
    pub pages_a: u32,
    pub pages_b: u32,
    pub diff_pixel_percent: f32,
    pub diff_png_bytes: Vec<u8>,
    pub added_lines: Vec<String>,
    pub removed_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSummary {
    pub word_count: usize,
    pub estimated_read_minutes: u32,
    pub page_count: u32,
    pub key_points: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    Invoice,
    Resume,
    MeetingNotes,
    Flyer,
    CoverLetter,
    Proposal,
    Contract,
    Certificate,
}

fn page_box(doc: &Document, page_id: ObjectId) -> [f32; 4] {
    let mut current = Some(page_id);
    for _ in 0..16 {
        let Some(id) = current else { break };
        let Ok(Object::Dictionary(dict)) = doc.get_object(id) else {
            break;
        };
        if let Ok(mb) = dict.get(b"MediaBox") {
            let resolved = match mb {
                Object::Reference(r) => doc.get_object(*r).ok(),
                other => Some(other),
            };
            if let Some(Object::Array(arr)) = resolved
                && arr.len() == 4
            {
                let nums: Vec<f32> = arr
                    .iter()
                    .filter_map(|o| match o {
                        Object::Real(f) => Some(*f as f32),
                        Object::Integer(i) => Some(*i as f32),
                        _ => None,
                    })
                    .collect();
                if nums.len() == 4 {
                    return [nums[0], nums[1], nums[2], nums[3]];
                }
            }
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    [0.0, 0.0, 595.0, 842.0]
}

fn ensure_font(doc: &mut Document, page_id: ObjectId, bold: bool) -> Result<String> {
    let base = if bold { "Helvetica-Bold" } else { "Helvetica" };
    let key = if bold { "PBProB" } else { "PBPro" };
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => base, "Encoding" => "WinAnsiEncoding",
    });

    let mut resources = crate::edit_in_place::page_resources(doc, page_id);
    let mut fonts = match resources.get(b"Font").ok() {
        Some(Object::Reference(r)) => doc
            .get_object(*r)
            .ok()
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default(),
        Some(Object::Dictionary(d)) => d.clone(),
        _ => lopdf::Dictionary::new(),
    };
    fonts.set(key.as_bytes(), Object::Reference(font_id));
    resources.set("Font", Object::Dictionary(fonts));
    if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(|o| o.as_dict_mut()) {
        page_dict.set("Resources", Object::Dictionary(resources));
    }
    Ok(key.to_string())
}

/// Strip hidden document metadata (/Info dictionary and /Metadata XMP streams) for privacy/redaction hygiene.
pub fn sanitize_metadata(input: &Path, output: &Path) -> Result<u32> {
    let mut doc = Document::load(input)?;
    let mut stripped = 0u32;

    if let Some(info_ref) = doc.trailer.remove(b"Info") {
        if let Ok(id) = info_ref.as_reference() {
            doc.objects.remove(&id);
        }
        stripped += 1;
    }

    if let Ok(cat_id) = doc.trailer.get(b"Root").and_then(Object::as_reference)
        && let Ok(cat) = doc.get_object_mut(cat_id).and_then(Object::as_dict_mut)
        && let Some(meta_ref) = cat.remove(b"Metadata")
    {
        if let Ok(id) = meta_ref.as_reference() {
            doc.objects.remove(&id);
        }
        stripped += 1;
    }

    doc.prune_objects();
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(stripped)
}

/// Embed a native PDF Sticky Note annotation (/Subtype /Text) + visible comment marker badge.
#[allow(clippy::too_many_arguments)]
pub fn add_sticky_note(
    input: &Path,
    page_1based: u32,
    author: &str,
    comment: &str,
    x_norm: f32,
    y_norm: f32,
    output: &Path,
) -> Result<()> {
    if comment.trim().is_empty() {
        return Err(PdfError::InvalidInput(
            "Comment text cannot be empty".into(),
        ));
    }
    let mut doc = Document::load(input)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total,
        });
    };

    let (page_w, page_h) = displayed_size(&doc, page_id);
    let x_pt = x_norm.clamp(0.02, 0.95) * page_w;
    let y_pt = (page_h - y_norm.clamp(0.02, 0.95) * page_h - 18.0).max(8.0);

    let to_user = displayed_to_user(&doc, page_id);
    let (ax, ay) = mat_point(to_user, x_pt, y_pt);
    let (bx, by) = mat_point(to_user, x_pt + 18.0, y_pt + 18.0);
    let annot_id = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => vec![ax.min(bx).into(), ay.min(by).into(), ax.max(bx).into(), ay.max(by).into()],
        "Contents" => lopdf::text_string(comment),
        "T" => lopdf::text_string(if author.trim().is_empty() { "Paperbat" } else { author }),
        "Name" => "Comment",
        "C" => vec![1.0.into(), 0.82.into(), 0.12.into()],
    });

    // Attach to page's /Annots array
    let existing_annots = {
        let pd = doc.get_object(page_id)?.as_dict()?;
        match pd.get(b"Annots").ok() {
            Some(Object::Array(arr)) => arr.clone(),
            Some(Object::Reference(r)) => doc
                .get_object(*r)
                .ok()
                .and_then(|o| o.as_array().ok())
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    };
    let mut annots = existing_annots;
    annots.push(Object::Reference(annot_id));
    if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        pd.set("Annots", Object::Array(annots));
    }

    // Also render a clean visible amber sticky-note icon badge so every viewer displays it
    let font = ensure_font(&mut doc, page_id, true)?;
    let mut content = begin_overlay(&doc, page_id)?;
    content.operations.push(Operation::new(
        "rg",
        vec![0.98.into(), 0.78.into(), 0.14.into()],
    ));
    content.operations.push(Operation::new(
        "re",
        vec![x_pt.into(), y_pt.into(), 18.0.into(), 18.0.into()],
    ));
    content.operations.push(Operation::new("f", vec![]));
    content.operations.push(Operation::new(
        "RG",
        vec![0.62.into(), 0.42.into(), 0.04.into()],
    ));
    content
        .operations
        .push(Operation::new("w", vec![1.0.into()]));
    content.operations.push(Operation::new(
        "re",
        vec![x_pt.into(), y_pt.into(), 18.0.into(), 18.0.into()],
    ));
    content.operations.push(Operation::new("S", vec![]));
    content.operations.push(Operation::new("BT", vec![]));
    content.operations.push(Operation::new(
        "rg",
        vec![0.2.into(), 0.14.into(), 0.02.into()],
    ));
    content.operations.push(Operation::new(
        "Tf",
        vec![Object::Name(font.into_bytes()), 11.0.into()],
    ));
    content.operations.push(Operation::new(
        "Td",
        vec![(x_pt + 5.5).into(), (y_pt + 5.0).into()],
    ));
    content
        .operations
        .push(Operation::new("Tj", vec![winansi("!")]));
    content.operations.push(Operation::new("ET", vec![]));
    content.operations.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Draw crisp multi-stroke vector freehand ink directly onto a PDF page.
pub fn add_freehand_ink(
    input: &Path,
    page_1based: u32,
    strokes: &[Vec<NormPoint>],
    stroke_width: f32,
    color: RgbColor,
    output: &Path,
) -> Result<()> {
    if strokes.is_empty() {
        return Err(PdfError::InvalidInput("No ink strokes provided".into()));
    }
    let mut doc = Document::load(input)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total,
        });
    };

    let (page_w, page_h) = displayed_size(&doc, page_id);
    let c = color.clamp();
    let width = stroke_width.clamp(0.5, 16.0);

    let mut content = begin_overlay(&doc, page_id)?;
    content.operations.push(Operation::new(
        "RG",
        vec![c.r.into(), c.g.into(), c.b.into()],
    ));
    content
        .operations
        .push(Operation::new("w", vec![width.into()]));
    content.operations.push(Operation::new("J", vec![1.into()])); // round cap
    content.operations.push(Operation::new("j", vec![1.into()])); // round join

    for stroke in strokes {
        if stroke.len() < 2 {
            continue;
        }
        let first = stroke[0];
        let fx = first.x.clamp(0.0, 1.0) * page_w;
        let fy = (1.0 - first.y.clamp(0.0, 1.0)) * page_h;
        content
            .operations
            .push(Operation::new("m", vec![fx.into(), fy.into()]));
        for pt in &stroke[1..] {
            let px = pt.x.clamp(0.0, 1.0) * page_w;
            let py = (1.0 - pt.y.clamp(0.0, 1.0)) * page_h;
            content
                .operations
                .push(Operation::new("l", vec![px.into(), py.into()]));
        }
        content.operations.push(Operation::new("S", vec![]));
    }
    content.operations.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Crop page margins via PDF /CropBox across all or selected pages.
pub fn crop_pages(
    input: &Path,
    margins: CropMargins,
    pages: Option<&[u32]>,
    output: &Path,
) -> Result<u32> {
    let mut doc = Document::load(input)?;
    let page_map = doc.get_pages();
    let target_set: Option<HashSet<u32>> = pages
        .filter(|p| !p.is_empty())
        .map(|p| p.iter().copied().collect());

    let mut cropped = 0u32;
    for (pnum, page_id) in page_map {
        if target_set.as_ref().is_some_and(|s| !s.contains(&pnum)) {
            continue;
        }
        let mb = page_box(&doc, page_id);
        let (left, top) = (margins.left.clamp(0.0, 0.4), margins.top.clamp(0.0, 0.4));
        let [x0, y0, x1, y1] = norm_rect_to_pdf(
            left,
            top,
            1.0 - left - margins.right.clamp(0.0, 0.4),
            1.0 - top - margins.bottom.clamp(0.0, 0.4),
            mb,
            page_rotation(&doc, page_id),
        );
        if x1 <= x0 + 20.0 || y1 <= y0 + 20.0 {
            return Err(PdfError::InvalidInput("Crop margins are too large".into()));
        }
        if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
            pd.set(
                "CropBox",
                Object::Array(vec![x0.into(), y0.into(), x1.into(), y1.into()]),
            );
            cropped += 1;
        }
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(cropped)
}

/// Add running headers, footers, page numbers ("Page N of M"), and sequential Bates numbering.
pub fn add_header_footer_bates(
    input: &Path,
    cfg: &HeaderFooterConfig,
    output: &Path,
) -> Result<u32> {
    let mut doc = Document::load(input)?;
    let page_list: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().collect();
    let total = page_list.len() as u32;
    let size = cfg.font_size.clamp(7.0, 20.0);

    for (idx, (page_num, page_id)) in page_list.into_iter().enumerate() {
        let font = ensure_font(&mut doc, page_id, false)?;
        let (w, h) = displayed_size(&doc, page_id);

        let mut content = begin_overlay(&doc, page_id)?;

        let mut draw_line = |text: String, x: f32, y: f32| {
            content.operations.push(Operation::new("BT", vec![]));
            content.operations.push(Operation::new(
                "rg",
                vec![0.25.into(), 0.25.into(), 0.3.into()],
            ));
            content.operations.push(Operation::new(
                "Tf",
                vec![Object::Name(font.as_bytes().to_vec()), size.into()],
            ));
            content
                .operations
                .push(Operation::new("Td", vec![x.into(), y.into()]));
            content
                .operations
                .push(Operation::new("Tj", vec![winansi(text)]));
            content.operations.push(Operation::new("ET", vec![]));
        };

        if let Some(ref hdr) = cfg.header_text
            && !hdr.trim().is_empty()
        {
            draw_line(hdr.trim().to_string(), 36.0, h - 26.0);
        }

        if let Some(ref ftr) = cfg.footer_text
            && !ftr.trim().is_empty()
        {
            draw_line(ftr.trim().to_string(), 36.0, 18.0);
        }

        if cfg.include_page_numbers {
            let label = format!("Page {page_num} of {total}");
            let est_w = label.len() as f32 * size * 0.52;
            draw_line(label, (w - est_w) * 0.5, 18.0);
        }

        if let Some(ref prefix) = cfg.bates_prefix
            && !prefix.trim().is_empty()
        {
            let bates = format!("{}{:06}", prefix.trim(), cfg.bates_start + idx as u32);
            let est_w = bates.len() as f32 * size * 0.56;
            draw_line(bates, w - est_w - 32.0, 18.0);
        }

        content.operations.push(Operation::new("Q", vec![]));
        doc.change_page_content(page_id, content.encode()?)?;
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(total)
}

/// Update standard PDF `/Info` document properties (Title, Author, Subject, Keywords).
pub fn update_metadata(
    input: &Path,
    title: Option<&str>,
    author: Option<&str>,
    subject: Option<&str>,
    keywords: Option<&str>,
    output: &Path,
) -> Result<()> {
    let mut doc = Document::load(input)?;
    let info_id = if let Ok(Object::Reference(id)) = doc.trailer.get(b"Info") {
        *id
    } else {
        let id = doc.add_object(dictionary! {});
        doc.trailer.set("Info", Object::Reference(id));
        id
    };

    if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(info_id) {
        let apply = |d: &mut lopdf::Dictionary, key: &[u8], val: Option<&str>| {
            if let Some(v) = val {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    d.remove(key);
                } else {
                    d.set(key, lopdf::text_string(trimmed));
                }
            }
        };
        apply(dict, b"Title", title);
        apply(dict, b"Author", author);
        apply(dict, b"Subject", subject);
        apply(dict, b"Keywords", keywords);
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Visually and textually compare two PDFs on a given 1-based page (highlights changed pixels in magenta).
pub fn compare_pdfs(path_a: &Path, path_b: &Path, page_1based: u32) -> Result<CompareReport> {
    let doc_a = Document::load(path_a)?;
    let doc_b = Document::load(path_b)?;
    let pages_a = doc_a.get_pages().len() as u32;
    let pages_b = doc_b.get_pages().len() as u32;
    let page = page_1based.clamp(1, pages_a.min(pages_b).max(1));

    let ren_a = render_page_png(path_a, page.min(pages_a), 1.0)?;
    let ren_b = render_page_png(path_b, page.min(pages_b), 1.0)?;

    let img_a = image::load_from_memory(&ren_a.png_bytes)?.to_rgba8();
    let img_b = image::load_from_memory(&ren_b.png_bytes)?.to_rgba8();

    let w = img_a.width().max(img_b.width());
    let h = img_a.height().max(img_b.height());
    let mut diff_img = RgbaImage::new(w, h);

    let mut changed_pixels = 0u64;
    let total_pixels = (w as u64) * (h as u64);

    for y in 0..h {
        for x in 0..w {
            let pa = if x < img_a.width() && y < img_a.height() {
                *img_a.get_pixel(x, y)
            } else {
                Rgba([255, 255, 255, 255])
            };
            let pb = if x < img_b.width() && y < img_b.height() {
                *img_b.get_pixel(x, y)
            } else {
                Rgba([255, 255, 255, 255])
            };

            let delta = (pa[0] as i16 - pb[0] as i16).abs()
                + (pa[1] as i16 - pb[1] as i16).abs()
                + (pa[2] as i16 - pb[2] as i16).abs();

            if delta > 24 {
                changed_pixels += 1;
                diff_img.put_pixel(x, y, Rgba([235, 35, 115, 255]));
            } else {
                // Soften unchanged background so differences pop out unmistakably
                let r = ((pb[0] as u16 + 255) / 2) as u8;
                let g = ((pb[1] as u16 + 255) / 2) as u8;
                let b = ((pb[2] as u16 + 255) / 2) as u8;
                diff_img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
    }

    let mut diff_png_bytes = Vec::new();
    DynamicImage::ImageRgba8(diff_img)
        .write_to(&mut Cursor::new(&mut diff_png_bytes), ImageFormat::Png)?;

    let text_a = extract_text(path_a, Some(&[page.min(pages_a)])).unwrap_or_default();
    let text_b = extract_text(path_b, Some(&[page.min(pages_b)])).unwrap_or_default();

    let set_a: HashSet<String> = text_a
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let set_b: HashSet<String> = text_b
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();

    let added_lines: Vec<String> = set_b.difference(&set_a).take(25).cloned().collect();
    let removed_lines: Vec<String> = set_a.difference(&set_b).take(25).cloned().collect();

    let diff_pixel_percent = if total_pixels > 0 {
        (changed_pixels as f32 / total_pixels as f32) * 100.0
    } else {
        0.0
    };

    Ok(CompareReport {
        page_number: page,
        pages_a,
        pages_b,
        diff_pixel_percent,
        diff_png_bytes,
        added_lines,
        removed_lines,
    })
}

/// 100% offline, zero-API extractive document summarizer in pure Rust (TF-weighted key sentences).
pub fn summarize_pdf(path: &Path, max_points: usize) -> Result<PdfSummary> {
    let doc = Document::load(path)?;
    let page_count = doc.get_pages().len() as u32;
    let raw = extract_text(path, None).unwrap_or_default();
    let words: Vec<&str> = raw.split_whitespace().collect();
    let word_count = words.len();
    let estimated_read_minutes = ((word_count as f32) / 210.0).ceil().max(1.0) as u32;

    let stop: HashSet<&str> = [
        "the", "and", "for", "that", "with", "this", "from", "have", "are", "was", "were", "will",
        "your", "into", "about", "yang", "dan", "untuk", "dari", "dengan", "pada", "adalah", "ini",
        "itu", "atau", "dalam",
    ]
    .into_iter()
    .collect();

    let mut freq: HashMap<String, usize> = HashMap::new();
    for w in &words {
        let clean: String = w
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if clean.len() >= 4 && !stop.contains(clean.as_str()) {
            *freq.entry(clean).or_insert(0) += 1;
        }
    }

    let sentences: Vec<String> = raw
        .replace('\r', "\n")
        .split(['\n', '.', '!', '?'])
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| s.len() >= 24 && s.len() <= 260)
        .collect();

    let mut scored: Vec<(usize, usize, String)> = sentences
        .into_iter()
        .enumerate()
        .map(|(idx, s)| {
            let score: usize = s
                .split_whitespace()
                .map(|w| {
                    let clean: String = w
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .collect::<String>()
                        .to_lowercase();
                    freq.get(&clean).copied().unwrap_or(0)
                })
                .sum();
            (idx, score, s)
        })
        .collect();

    scored.sort_by_key(|b| std::cmp::Reverse(b.1));
    let mut top: Vec<(usize, String)> = scored
        .into_iter()
        .take(max_points.clamp(1, 10))
        .map(|(idx, _, s)| (idx, s))
        .collect();
    // Restore original reading order
    top.sort_by_key(|(idx, _)| *idx);

    let key_points: Vec<String> = if top.is_empty() {
        vec!["Document contains minimal extractable text (possibly scanned images).".into()]
    } else {
        top.into_iter().map(|(_, s)| s).collect()
    };

    Ok(PdfSummary {
        word_count,
        estimated_read_minutes,
        page_count,
        key_points,
    })
}

struct TemplateCanvas {
    ops: Vec<Operation>,
}

const FONT_HEL: &str = "F1";
const FONT_HEL_B: &str = "F2";
const FONT_HEL_I: &str = "F3";
const FONT_TIM: &str = "F4";
const FONT_TIM_B: &str = "F5";
const FONT_TIM_I: &str = "F6";
const FONT_COU: &str = "F7";
const FONT_COU_B: &str = "F8";

impl TemplateCanvas {
    fn new() -> Self {
        Self { ops: Vec::new() }
    }

    fn font_family_of(key: &str) -> (&'static str, bool) {
        match key {
            FONT_HEL_B => ("sans", true),
            FONT_HEL_I => ("sans", false),
            FONT_TIM => ("serif", false),
            FONT_TIM_B => ("serif", true),
            FONT_TIM_I => ("serif", false),
            FONT_COU => ("mono", false),
            FONT_COU_B => ("mono", true),
            _ => ("sans", false),
        }
    }

    fn measure(&self, font: &str, size: f32, text: &str) -> f32 {
        let (fam, bold) = Self::font_family_of(font);
        crate::edit_in_place::estimate_text_width(text, size, fam, bold)
    }

    fn set_fill(&mut self, c: (f32, f32, f32)) {
        self.ops.push(Operation::new(
            "rg",
            vec![c.0.into(), c.1.into(), c.2.into()],
        ));
    }

    fn set_stroke(&mut self, c: (f32, f32, f32)) {
        self.ops.push(Operation::new(
            "RG",
            vec![c.0.into(), c.1.into(), c.2.into()],
        ));
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: (f32, f32, f32)) {
        self.ops.push(Operation::new("q", vec![]));
        self.set_fill(c);
        self.ops.push(Operation::new(
            "re",
            vec![x.into(), y.into(), w.into(), h.into()],
        ));
        self.ops.push(Operation::new("f", vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, lw: f32, c: (f32, f32, f32)) {
        self.ops.push(Operation::new("q", vec![]));
        self.set_stroke(c);
        self.ops.push(Operation::new("w", vec![lw.into()]));
        self.ops.push(Operation::new(
            "re",
            vec![x.into(), y.into(), w.into(), h.into()],
        ));
        self.ops.push(Operation::new("S", vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    #[allow(clippy::too_many_arguments)]
    fn rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<(f32, f32, f32)>,
        stroke: Option<((f32, f32, f32), f32)>,
    ) {
        let rr = r.min(w * 0.45).min(h * 0.45).max(0.5);
        let k = rr * 0.552_284_7;
        let (x0, y0, x1, y1) = (x, y, x + w, y + h);
        self.ops.push(Operation::new("q", vec![]));
        if let Some(fc) = fill {
            self.set_fill(fc);
        }
        if let Some((sc, lw)) = stroke {
            self.set_stroke(sc);
            self.ops.push(Operation::new("w", vec![lw.into()]));
        }
        self.ops
            .push(Operation::new("m", vec![(x0 + rr).into(), y0.into()]));
        self.ops
            .push(Operation::new("l", vec![(x1 - rr).into(), y0.into()]));
        self.ops.push(Operation::new(
            "c",
            vec![
                (x1 - rr + k).into(),
                y0.into(),
                x1.into(),
                (y0 + rr - k).into(),
                x1.into(),
                (y0 + rr).into(),
            ],
        ));
        self.ops
            .push(Operation::new("l", vec![x1.into(), (y1 - rr).into()]));
        self.ops.push(Operation::new(
            "c",
            vec![
                x1.into(),
                (y1 - rr + k).into(),
                (x1 - rr + k).into(),
                y1.into(),
                (x1 - rr).into(),
                y1.into(),
            ],
        ));
        self.ops
            .push(Operation::new("l", vec![(x0 + rr).into(), y1.into()]));
        self.ops.push(Operation::new(
            "c",
            vec![
                (x0 + rr - k).into(),
                y1.into(),
                x0.into(),
                (y1 - rr + k).into(),
                x0.into(),
                (y1 - rr).into(),
            ],
        ));
        self.ops
            .push(Operation::new("l", vec![x0.into(), (y0 + rr).into()]));
        self.ops.push(Operation::new(
            "c",
            vec![
                x0.into(),
                (y0 + rr - k).into(),
                (x0 + rr - k).into(),
                y0.into(),
                (x0 + rr).into(),
                y0.into(),
            ],
        ));
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        self.ops.push(Operation::new(paint, vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn polygon(&mut self, pts: &[(f32, f32)], fill: (f32, f32, f32)) {
        if pts.len() < 3 {
            return;
        }
        self.ops.push(Operation::new("q", vec![]));
        self.set_fill(fill);
        self.ops
            .push(Operation::new("m", vec![pts[0].0.into(), pts[0].1.into()]));
        for &(px, py) in &pts[1..] {
            self.ops
                .push(Operation::new("l", vec![px.into(), py.into()]));
        }
        self.ops.push(Operation::new("h", vec![]));
        self.ops.push(Operation::new("f", vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32, lw: f32, c: (f32, f32, f32)) {
        self.ops.push(Operation::new("q", vec![]));
        self.set_stroke(c);
        self.ops.push(Operation::new("w", vec![lw.into()]));
        self.ops
            .push(Operation::new("m", vec![x0.into(), y.into()]));
        self.ops
            .push(Operation::new("l", vec![x1.into(), y.into()]));
        self.ops.push(Operation::new("S", vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn vline(&mut self, x: f32, y0: f32, y1: f32, lw: f32, c: (f32, f32, f32)) {
        self.ops.push(Operation::new("q", vec![]));
        self.set_stroke(c);
        self.ops.push(Operation::new("w", vec![lw.into()]));
        self.ops
            .push(Operation::new("m", vec![x.into(), y0.into()]));
        self.ops
            .push(Operation::new("l", vec![x.into(), y1.into()]));
        self.ops.push(Operation::new("S", vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn circle(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<(f32, f32, f32)>,
        stroke: Option<((f32, f32, f32), f32)>,
    ) {
        let k = r * 0.552_284_7;
        self.ops.push(Operation::new("q", vec![]));
        if let Some(fc) = fill {
            self.set_fill(fc);
        }
        if let Some((sc, lw)) = stroke {
            self.set_stroke(sc);
            self.ops.push(Operation::new("w", vec![lw.into()]));
        }
        self.ops
            .push(Operation::new("m", vec![(cx + r).into(), cy.into()]));
        self.ops.push(Operation::new(
            "c",
            vec![
                (cx + r).into(),
                (cy + k).into(),
                (cx + k).into(),
                (cy + r).into(),
                cx.into(),
                (cy + r).into(),
            ],
        ));
        self.ops.push(Operation::new(
            "c",
            vec![
                (cx - k).into(),
                (cy + r).into(),
                (cx - r).into(),
                (cy + k).into(),
                (cx - r).into(),
                cy.into(),
            ],
        ));
        self.ops.push(Operation::new(
            "c",
            vec![
                (cx - r).into(),
                (cy - k).into(),
                (cx - k).into(),
                (cy - r).into(),
                cx.into(),
                (cy - r).into(),
            ],
        ));
        self.ops.push(Operation::new(
            "c",
            vec![
                (cx + k).into(),
                (cy - r).into(),
                (cx + r).into(),
                (cy - k).into(),
                (cx + r).into(),
                cy.into(),
            ],
        ));
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        self.ops.push(Operation::new(paint, vec![]));
        self.ops.push(Operation::new("Q", vec![]));
    }

    fn seal_rosette(
        &mut self,
        cx: f32,
        cy: f32,
        outer_r: f32,
        inner_r: f32,
        points: usize,
        c: (f32, f32, f32),
    ) {
        let mut verts = Vec::with_capacity(points * 2);
        for i in 0..(points * 2) {
            let ang = (i as f32) * std::f32::consts::PI / (points as f32);
            let r = if i % 2 == 0 { outer_r } else { inner_r };
            verts.push((cx + r * ang.cos(), cy + r * ang.sin()));
        }
        self.polygon(&verts, c);
    }

    fn checkbox(&mut self, x: f32, y: f32, size: f32, checked: bool, accent: (f32, f32, f32)) {
        if checked {
            self.rounded_rect(x, y, size, size, 1.8, Some(accent), None);
            self.ops.push(Operation::new("q", vec![]));
            self.set_stroke((1.0, 1.0, 1.0));
            self.ops.push(Operation::new("w", vec![1.2_f32.into()]));
            self.ops.push(Operation::new("J", vec![1i64.into()]));
            self.ops.push(Operation::new("j", vec![1i64.into()]));
            self.ops.push(Operation::new(
                "m",
                vec![(x + size * 0.22).into(), (y + size * 0.50).into()],
            ));
            self.ops.push(Operation::new(
                "l",
                vec![(x + size * 0.43).into(), (y + size * 0.28).into()],
            ));
            self.ops.push(Operation::new(
                "l",
                vec![(x + size * 0.78).into(), (y + size * 0.72).into()],
            ));
            self.ops.push(Operation::new("S", vec![]));
            self.ops.push(Operation::new("Q", vec![]));
        } else {
            self.rounded_rect(
                x,
                y,
                size,
                size,
                1.8,
                Some((1.0, 1.0, 1.0)),
                Some(((0.62, 0.67, 0.74), 0.8)),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_raw(
        &mut self,
        font: &str,
        size: f32,
        x: f32,
        y: f32,
        c: (f32, f32, f32),
        text: &str,
        tc: f32,
    ) {
        let bytes = crate::edit_in_place::encode_winansi_bytes(text);
        self.ops.push(Operation::new("BT", vec![]));
        self.set_fill(c);
        self.ops
            .push(Operation::new("Tf", vec![font.into(), size.into()]));
        if tc.abs() > 0.001 {
            self.ops.push(Operation::new("Tc", vec![tc.into()]));
        }
        self.ops
            .push(Operation::new("Td", vec![x.into(), y.into()]));
        self.ops.push(Operation::new(
            "Tj",
            vec![Object::String(bytes, lopdf::StringFormat::Literal)],
        ));
        if tc.abs() > 0.001 {
            self.ops.push(Operation::new("Tc", vec![0.0.into()]));
        }
        self.ops.push(Operation::new("ET", vec![]));
    }

    fn text_left(&mut self, font: &str, size: f32, x: f32, y: f32, c: (f32, f32, f32), text: &str) {
        self.text_raw(font, size, x, y, c, text, 0.0);
    }

    fn text_right(
        &mut self,
        font: &str,
        size: f32,
        x_right: f32,
        y: f32,
        c: (f32, f32, f32),
        text: &str,
    ) {
        let w = self.measure(font, size, text);
        self.text_raw(font, size, x_right - w, y, c, text, 0.0);
    }

    fn text_center(
        &mut self,
        font: &str,
        size: f32,
        cx: f32,
        y: f32,
        c: (f32, f32, f32),
        text: &str,
    ) {
        let w = self.measure(font, size, text);
        self.text_raw(font, size, cx - w * 0.5, y, c, text, 0.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn text_center_tracked(
        &mut self,
        font: &str,
        size: f32,
        cx: f32,
        y: f32,
        c: (f32, f32, f32),
        text: &str,
        tc: f32,
    ) {
        let extra = if text.chars().count() > 1 {
            tc * (text.chars().count() - 1) as f32
        } else {
            0.0
        };
        let w = self.measure(font, size, text) + extra;
        self.text_raw(font, size, cx - w * 0.5, y, c, text, tc);
    }

    fn eyebrow(&mut self, font: &str, size: f32, x: f32, y: f32, c: (f32, f32, f32), text: &str) {
        self.text_raw(font, size, x, y, c, text, 1.15);
    }

    fn wrap_text(&self, font: &str, size: f32, text: &str, max_w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in text.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if !cur.is_empty() && self.measure(font, size, &cand) > max_w {
                lines.push(cur);
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        lines
    }
}

/// Generate clean, print-grade pure-Rust PDF templates across 8 business, career, legal & event layouts.
pub fn create_template_pdf(kind: TemplateKind, output: &Path) -> Result<()> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let mk_font = |doc: &mut Document, base: &str| {
        doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => base,
            "Encoding" => "WinAnsiEncoding",
        })
    };
    let f1 = mk_font(&mut doc, "Helvetica");
    let f2 = mk_font(&mut doc, "Helvetica-Bold");
    let f3 = mk_font(&mut doc, "Helvetica-Oblique");
    let f4 = mk_font(&mut doc, "Times-Roman");
    let f5 = mk_font(&mut doc, "Times-Bold");
    let f6 = mk_font(&mut doc, "Times-Italic");
    let f7 = mk_font(&mut doc, "Courier");
    let f8 = mk_font(&mut doc, "Courier-Bold");
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => f1, "F2" => f2, "F3" => f3, "F4" => f4,
            "F5" => f5, "F6" => f6, "F7" => f7, "F8" => f8,
        },
    });

    let ink = (0.094, 0.094, 0.110);
    let slate = (0.310, 0.345, 0.404);
    let muted = (0.455, 0.490, 0.545);
    let rule = (0.886, 0.902, 0.925);
    let surface = (0.973, 0.980, 0.988);
    let zebra = (0.984, 0.988, 0.992);

    let (page_w, page_h) = match kind {
        TemplateKind::Certificate => (841.89_f32, 595.28_f32),
        _ => (595.28_f32, 841.89_f32),
    };

    let mut cv = TemplateCanvas::new();
    let title: &'static str;

    match kind {
        TemplateKind::Invoice => {
            title = "Invoice INV-2026-001";
            let accent = (0.745, 0.071, 0.235);
            let accent_tint = (0.996, 0.949, 0.957);
            let mx = 48.0_f32;
            let cw = page_w - mx * 2.0;

            cv.fill_rect(0.0, page_h - 5.0, page_w, 5.0, accent);
            cv.rounded_rect(mx, 742.0, 34.0, 34.0, 7.0, Some(accent), None);
            cv.text_center(FONT_HEL_B, 14.0, mx + 17.0, 754.0, (1.0, 1.0, 1.0), "NS");
            cv.text_left(
                FONT_HEL_B,
                15.0,
                mx + 44.0,
                761.0,
                ink,
                "Northstar Studio LLC",
            );
            cv.text_left(
                FONT_HEL,
                8.8,
                mx + 44.0,
                747.0,
                muted,
                "Design & Software Engineering",
            );

            cv.text_right(
                FONT_HEL_B,
                28.0,
                page_w - mx,
                754.0,
                (0.06, 0.09, 0.16),
                "INVOICE",
            );
            cv.rounded_rect(
                page_w - mx - 76.0,
                725.0,
                76.0,
                18.0,
                9.0,
                Some(accent_tint),
                Some((accent, 0.6)),
            );
            cv.text_center(
                FONT_HEL_B,
                7.5,
                page_w - mx - 38.0,
                731.0,
                accent,
                "DUE IN 30 DAYS",
            );

            cv.text_right(FONT_COU_B, 9.0, page_w - mx, 704.0, ink, "INV-2026-001");
            cv.text_right(FONT_HEL, 8.5, page_w - mx - 88.0, 704.0, muted, "Invoice #");
            cv.text_right(FONT_HEL, 8.8, page_w - mx, 690.0, ink, "December 24, 2026");
            cv.text_right(FONT_HEL, 8.5, page_w - mx - 88.0, 690.0, muted, "Issued");
            cv.text_right(FONT_HEL_B, 8.8, page_w - mx, 676.0, ink, "January 23, 2027");
            cv.text_right(FONT_HEL, 8.5, page_w - mx - 88.0, 676.0, muted, "Due Date");

            // Bill From / Bill To card
            cv.rounded_rect(mx, 586.0, cw, 74.0, 6.0, Some(surface), Some((rule, 0.6)));
            cv.vline(mx + cw * 0.5, 598.0, 648.0, 0.6, rule);
            cv.eyebrow(FONT_HEL_B, 7.2, mx + 16.0, 642.0, accent, "BILL FROM");
            cv.text_left(
                FONT_HEL_B,
                10.0,
                mx + 16.0,
                626.0,
                ink,
                "Northstar Studio LLC",
            );
            cv.text_left(
                FONT_HEL,
                8.8,
                mx + 16.0,
                613.0,
                slate,
                "240 Market Street, Suite 400",
            );
            cv.text_left(
                FONT_HEL,
                8.8,
                mx + 16.0,
                600.0,
                slate,
                "billing@northstar.studio  •  Tax ID 45-910283",
            );

            let rx = mx + cw * 0.5 + 16.0;
            cv.eyebrow(FONT_HEL_B, 7.2, rx, 642.0, accent, "BILL TO");
            cv.text_left(FONT_HEL_B, 10.0, rx, 626.0, ink, "Meridian Product Group");
            cv.text_left(FONT_HEL, 8.8, rx, 613.0, slate, "Attn: Accounts Payable");
            cv.text_left(
                FONT_HEL,
                8.8,
                rx,
                600.0,
                slate,
                "ap@meridian.example  •  PO-8841",
            );

            // Line items table
            let ty = 554.0_f32;
            let col_qty = mx + cw * 0.62;
            let col_rate = mx + cw * 0.80;
            let col_amt = page_w - mx - 12.0;
            cv.rounded_rect(mx, ty - 22.0, cw, 24.0, 4.0, Some((0.06, 0.09, 0.16)), None);
            cv.eyebrow(
                FONT_HEL_B,
                7.3,
                mx + 12.0,
                ty - 13.0,
                (1.0, 1.0, 1.0),
                "DESCRIPTION",
            );
            cv.text_right(FONT_HEL_B, 7.3, col_qty, ty - 13.0, (1.0, 1.0, 1.0), "QTY");
            cv.text_right(
                FONT_HEL_B,
                7.3,
                col_rate,
                ty - 13.0,
                (1.0, 1.0, 1.0),
                "RATE",
            );
            cv.text_right(
                FONT_HEL_B,
                7.3,
                col_amt,
                ty - 13.0,
                (1.0, 1.0, 1.0),
                "AMOUNT",
            );

            let rows = [
                (
                    "Core Architecture & Systems Audit",
                    "Review, profiling, and roadmap deliverable",
                    "1",
                    "$1,800.00",
                    "$1,800.00",
                ),
                (
                    "Desktop UI Redesign & Component Kit",
                    "Responsive dark/light layouts and icons",
                    "1",
                    "$1,250.00",
                    "$1,250.00",
                ),
                (
                    "Performance Tuning & QA Sprint",
                    "Automated test coverage and release checks",
                    "8 hrs",
                    "$120.00",
                    "$960.00",
                ),
                (
                    "Documentation & Team Handoff",
                    "Runbooks, build guide, and Q&A session",
                    "1",
                    "$400.00",
                    "$400.00",
                ),
            ];
            let mut ry = ty - 22.0;
            for (i, (item, sub, qty, rate, amt)) in rows.iter().enumerate() {
                let rh = 44.0;
                ry -= rh;
                if i % 2 == 1 {
                    cv.fill_rect(mx, ry, cw, rh, zebra);
                }
                cv.hline(mx, mx + cw, ry, 0.5, rule);
                cv.text_left(FONT_HEL_B, 9.6, mx + 12.0, ry + 24.0, ink, item);
                cv.text_left(FONT_HEL, 8.2, mx + 12.0, ry + 11.0, muted, sub);
                cv.text_right(FONT_HEL, 9.2, col_qty, ry + 19.0, slate, qty);
                cv.text_right(FONT_HEL, 9.2, col_rate, ry + 19.0, slate, rate);
                cv.text_right(FONT_HEL_B, 9.4, col_amt, ry + 19.0, ink, amt);
            }

            // Totals summary
            let sum_x = page_w - mx - 210.0;
            let mut sy = ry - 26.0;
            cv.text_left(FONT_HEL, 9.2, sum_x, sy, muted, "Subtotal");
            cv.text_right(FONT_HEL, 9.4, col_amt, sy, ink, "$4,410.00");
            sy -= 18.0;
            cv.text_left(FONT_HEL, 9.2, sum_x, sy, muted, "Tax (10%)");
            cv.text_right(FONT_HEL, 9.4, col_amt, sy, ink, "$441.00");
            sy -= 18.0;
            cv.text_left(FONT_HEL, 9.2, sum_x, sy, muted, "Credits / Discount");
            cv.text_right(FONT_HEL, 9.4, col_amt, sy, (0.05, 0.58, 0.42), "-$151.00");
            sy -= 34.0;
            cv.rounded_rect(
                sum_x - 10.0,
                sy,
                220.0,
                28.0,
                5.0,
                Some(accent_tint),
                Some((accent, 0.8)),
            );
            cv.text_left(FONT_HEL_B, 10.0, sum_x, sy + 10.0, accent, "TOTAL DUE");
            cv.text_right(
                FONT_HEL_B,
                12.5,
                col_amt,
                sy + 9.0,
                (0.06, 0.09, 0.16),
                "$4,700.00",
            );

            // Notes & footer
            cv.eyebrow(
                FONT_HEL_B,
                7.2,
                mx,
                ry - 24.0,
                muted,
                "PAYMENT INSTRUCTIONS",
            );
            cv.text_left(
                FONT_HEL,
                8.6,
                mx,
                ry - 39.0,
                slate,
                "Bank Transfer: Meridian National Bank",
            );
            cv.text_left(
                FONT_COU,
                8.2,
                mx,
                ry - 52.0,
                slate,
                "ACCT 0042-8819-3320  |  SWIFT MNBAUS33",
            );
            cv.text_left(
                FONT_HEL,
                8.6,
                mx,
                ry - 66.0,
                muted,
                "Reference INV-2026-001 on your payment.",
            );

            cv.hline(mx, page_w - mx, 66.0, 0.6, rule);
            cv.text_left(
                FONT_HEL,
                8.0,
                mx,
                50.0,
                muted,
                "Thank you for your business. Questions? Reply to billing@northstar.studio.",
            );
            cv.text_right(FONT_HEL, 8.0, page_w - mx, 50.0, muted, "Page 1 of 1");
        }

        TemplateKind::Resume => {
            title = "Resume - Alex Rivera";
            let navy = (0.118, 0.227, 0.541);
            let tint = (0.937, 0.965, 1.0);
            let side_w = 192.0_f32;
            let main_x = side_w + 26.0;
            let main_r = page_w - 42.0;
            let main_w = main_r - main_x;

            // Left sidebar background
            cv.fill_rect(0.0, 0.0, side_w, page_h, surface);
            cv.fill_rect(0.0, page_h - 6.0, page_w, 6.0, navy);
            cv.vline(side_w, 0.0, page_h - 6.0, 0.7, rule);

            // Sidebar header monogram
            cv.circle(46.0, 774.0, 22.0, Some(navy), None);
            cv.text_center(FONT_HEL_B, 14.0, 46.0, 769.0, (1.0, 1.0, 1.0), "AR");
            cv.text_left(FONT_HEL_B, 11.5, 76.0, 778.0, ink, "Alex Rivera");
            cv.text_left(FONT_HEL, 8.2, 76.0, 764.0, navy, "Staff Engineer");

            // Sidebar sections
            let sx = 24.0;
            let sw = side_w - 48.0;
            let mut sy = 716.0;
            cv.eyebrow(FONT_HEL_B, 7.3, sx, sy, navy, "CONTACT");
            cv.hline(sx, sx + sw, sy - 6.0, 0.9, navy);
            for line in [
                "alex.rivera@example.com",
                "+1 (415) 555-0194",
                "github.com/alexrivera",
                "San Francisco, CA",
            ] {
                sy -= 16.0;
                cv.text_left(FONT_HEL, 8.3, sx, sy, slate, line);
            }

            sy -= 30.0;
            cv.eyebrow(FONT_HEL_B, 7.3, sx, sy, navy, "CORE SKILLS");
            cv.hline(sx, sx + sw, sy - 6.0, 0.9, navy);
            let skills = [
                ("Rust & Systems", 0.95_f32),
                ("Distributed APIs", 0.90),
                ("TypeScript / Web", 0.82),
                ("SQL & Storage", 0.85),
                ("CI/CD & Linux", 0.88),
            ];
            for (name, pct) in skills {
                sy -= 20.0;
                cv.text_left(FONT_HEL_B, 8.1, sx, sy, ink, name);
                sy -= 7.0;
                cv.rounded_rect(sx, sy, sw, 4.0, 2.0, Some((0.86, 0.90, 0.95)), None);
                cv.rounded_rect(sx, sy, sw * pct, 4.0, 2.0, Some(navy), None);
            }

            sy -= 30.0;
            cv.eyebrow(FONT_HEL_B, 7.3, sx, sy, navy, "TOOLKIT");
            cv.hline(sx, sx + sw, sy - 6.0, 0.9, navy);
            let pills = [
                "Tokio",
                "PostgreSQL",
                "Docker",
                "Tauri",
                "WASM",
                "gRPC",
                "Redis",
                "Git",
            ];
            let mut px = sx;
            let mut py = sy - 24.0;
            for p in pills {
                let pw = cv.measure(FONT_HEL, 7.4, p) + 12.0;
                if px + pw > sx + sw {
                    px = sx;
                    py -= 19.0;
                }
                cv.rounded_rect(
                    px,
                    py,
                    pw,
                    14.0,
                    3.0,
                    Some(tint),
                    Some(((0.76, 0.84, 0.97), 0.5)),
                );
                cv.text_center(FONT_HEL, 7.4, px + pw * 0.5, py + 4.3, navy, p);
                px += pw + 5.0;
            }

            sy = py - 28.0;
            cv.eyebrow(FONT_HEL_B, 7.3, sx, sy, navy, "EDUCATION");
            cv.hline(sx, sx + sw, sy - 6.0, 0.9, navy);
            cv.text_left(FONT_HEL_B, 8.8, sx, sy - 22.0, ink, "B.S. Computer Science");
            cv.text_left(
                FONT_HEL,
                8.0,
                sx,
                sy - 35.0,
                slate,
                "University of California",
            );
            cv.text_left(FONT_HEL_I, 7.8, sx, sy - 47.0, muted, "2016 - 2020");

            sy -= 78.0;
            cv.eyebrow(FONT_HEL_B, 7.3, sx, sy, navy, "LANGUAGES");
            cv.hline(sx, sx + sw, sy - 6.0, 0.9, navy);
            cv.text_left(FONT_HEL, 8.2, sx, sy - 21.0, slate, "English  •  Native");
            cv.text_left(
                FONT_HEL,
                8.2,
                sx,
                sy - 35.0,
                slate,
                "Spanish  •  Professional",
            );

            // Main right column
            cv.text_left(FONT_HEL_B, 24.0, main_x, 774.0, ink, "ALEX RIVERA");
            cv.text_left(
                FONT_HEL,
                11.2,
                main_x,
                756.0,
                navy,
                "Senior Systems & Full-Stack Software Engineer",
            );
            cv.hline(main_x, main_r, 742.0, 1.0, rule);

            let mut my = 716.0;
            cv.eyebrow(FONT_HEL_B, 7.5, main_x, my, navy, "PROFILE");
            my -= 16.0;
            for line in cv.wrap_text(
                FONT_HEL,
                9.2,
                "Pragmatic engineer focused on fast, reliable, offline-capable software. Experienced leading small product teams from architecture through shipping cross-platform desktop and backend services.",
                main_w,
            ) {
                cv.text_left(FONT_HEL, 9.2, main_x, my, slate, &line);
                my -= 13.5;
            }

            my -= 18.0;
            cv.eyebrow(FONT_HEL_B, 7.5, main_x, my, navy, "EXPERIENCE");
            cv.hline(main_x, main_r, my - 6.0, 0.9, navy);
            my -= 24.0;

            let roles: &[(&str, &str, &str, &[&str])] = &[
                (
                    "Senior Systems Engineer",
                    "Acme Cloud Systems  •  San Francisco",
                    "2023 - Present",
                    &[
                        "Architected low-latency Rust ingestion pipelines processing 55k requests/sec with zero downtime migrations.",
                        "Cut median service memory usage by 64% and reduced CI release cycle times from 28 to 6 minutes.",
                        "Mentored 5 engineers across backend API design, profiling, and security hardening reviews.",
                    ],
                ),
                (
                    "Software Engineer II",
                    "Harbor Digital Tools  •  Remote",
                    "2020 - 2023",
                    &[
                        "Built a local-first document workspace adopted by 40k+ monthly active desktop users.",
                        "Designed SQLite sync and conflict-resolution logic with full automated regression coverage.",
                        "Partnered with design to ship accessible keyboard-first workflows and dark mode support.",
                    ],
                ),
            ];
            for (role, org, dates, bullets) in roles {
                cv.text_left(FONT_HEL_B, 10.6, main_x, my, ink, role);
                cv.text_right(FONT_HEL_I, 8.6, main_r, my, muted, dates);
                my -= 14.0;
                cv.text_left(FONT_HEL, 8.8, main_x, my, navy, org);
                my -= 15.0;
                for b in *bullets {
                    let wrapped = cv.wrap_text(FONT_HEL, 8.9, b, main_w - 14.0);
                    for (li, line) in wrapped.iter().enumerate() {
                        if li == 0 {
                            cv.text_left(FONT_HEL_B, 9.0, main_x + 2.0, my, navy, "•");
                        }
                        cv.text_left(FONT_HEL, 8.9, main_x + 12.0, my, slate, line);
                        my -= 12.8;
                    }
                    my -= 2.5;
                }
                my -= 12.0;
            }

            my -= 4.0;
            cv.eyebrow(FONT_HEL_B, 7.5, main_x, my, navy, "SELECTED PROJECTS");
            cv.hline(main_x, main_r, my - 6.0, 0.9, navy);
            my -= 22.0;
            cv.text_left(FONT_HEL_B, 9.6, main_x, my, ink, "OpenMetrics CLI");
            cv.text_right(
                FONT_COU,
                7.8,
                main_r,
                my,
                muted,
                "github.com/alexrivera/openmetrics",
            );
            my -= 13.0;
            cv.text_left(FONT_HEL, 8.8, main_x, my, slate, "Single-binary telemetry inspector in Rust with zero external runtime dependencies.");
        }

        TemplateKind::MeetingNotes => {
            title = "Meeting Notes";
            let teal = (0.059, 0.463, 0.431);
            let teal_tint = (0.941, 0.992, 0.980);
            let mx = 48.0_f32;
            let cw = page_w - mx * 2.0;

            cv.fill_rect(0.0, page_h - 4.0, page_w, 4.0, teal);
            cv.eyebrow(FONT_HEL_B, 7.5, mx, 780.0, teal, "TEAM MEETING NOTES");
            cv.text_left(
                FONT_HEL_B,
                21.0,
                mx,
                754.0,
                ink,
                "Q1 Product & Release Sync",
            );
            cv.rounded_rect(
                page_w - mx - 118.0,
                752.0,
                118.0,
                22.0,
                11.0,
                Some(teal_tint),
                Some((teal, 0.7)),
            );
            cv.text_center(
                FONT_HEL_B,
                8.2,
                page_w - mx - 59.0,
                759.5,
                teal,
                "DEC 24, 2026  •  10:00",
            );

            // 4-cell metadata strip
            let cell_w = (cw - 18.0) / 4.0;
            let meta = [
                ("FACILITATOR", "Maya Chen"),
                ("ATTENDEES", "Product, Eng, Design"),
                ("LOCATION", "Room 4B / Remote"),
                ("PROJECT", "Paperbat v1.2"),
            ];
            for (i, (lbl, val)) in meta.iter().enumerate() {
                let cx = mx + (i as f32) * (cell_w + 6.0);
                cv.rounded_rect(
                    cx,
                    690.0,
                    cell_w,
                    42.0,
                    4.0,
                    Some(surface),
                    Some((rule, 0.6)),
                );
                cv.eyebrow(FONT_HEL_B, 6.7, cx + 10.0, 717.0, muted, lbl);
                cv.text_left(FONT_HEL_B, 8.7, cx + 10.0, 701.0, ink, val);
            }

            // Key Decisions callout
            cv.rounded_rect(
                mx,
                588.0,
                cw,
                82.0,
                5.0,
                Some(teal_tint),
                Some(((0.76, 0.91, 0.89), 0.7)),
            );
            cv.fill_rect(mx, 588.0, 3.5, 82.0, teal);
            cv.eyebrow(FONT_HEL_B, 7.3, mx + 16.0, 652.0, teal, "KEY DECISIONS");
            cv.text_left(
                FONT_HEL,
                9.2,
                mx + 16.0,
                634.0,
                ink,
                "•  Ship full offline Word-style text editing and system font embedding in v1.1.4.",
            );
            cv.text_left(FONT_HEL, 9.2, mx + 16.0, 617.0, ink, "•  Keep Windows installer footprint near 5 MB by using pure-Rust helpers and SVG art.");
            cv.text_left(FONT_HEL, 9.2, mx + 16.0, 600.0, ink, "•  Build releases locally and verify checksums before publishing to GitHub Releases.");

            // Agenda & Discussion
            let mut ay = 556.0;
            cv.eyebrow(FONT_HEL_B, 7.5, mx, ay, muted, "AGENDA & DISCUSSION");
            cv.hline(mx, page_w - mx, ay - 6.0, 0.8, rule);
            let topics = [
                (
                    "01",
                    "Editor Alignment & Font Preservation",
                    "Reviewed centered thesis titles and confirmed alignment anchors should stay centered during in-place edits.",
                ),
                (
                    "02",
                    "Continuous Multi-Page Scrolling",
                    "Agreed to preload page dimensions upfront and render pages in background priority order for instant jumps.",
                ),
                (
                    "03",
                    "Default PDF App Integration",
                    "Verified Windows Default Apps registration via per-user HKCU Capabilities and browser external-open guide.",
                ),
            ];
            for (num, heading, body) in topics {
                ay -= 28.0;
                cv.rounded_rect(mx, ay - 3.0, 20.0, 16.0, 3.0, Some(teal), None);
                cv.text_center(FONT_COU_B, 8.0, mx + 10.0, ay + 2.0, (1.0, 1.0, 1.0), num);
                cv.text_left(FONT_HEL_B, 10.0, mx + 28.0, ay + 1.5, ink, heading);
                ay -= 15.0;
                for line in cv.wrap_text(FONT_HEL, 8.9, body, cw - 28.0) {
                    cv.text_left(FONT_HEL, 8.9, mx + 28.0, ay, slate, &line);
                    ay -= 12.5;
                }
                ay -= 6.0;
                cv.hline(mx + 28.0, page_w - mx, ay + 2.0, 0.4, rule);
            }

            // Action items table
            let mut ty = ay - 26.0;
            cv.eyebrow(FONT_HEL_B, 7.5, mx, ty, muted, "ACTION ITEMS");
            ty -= 22.0;
            cv.fill_rect(mx, ty, cw, 20.0, surface);
            cv.hline(mx, mx + cw, ty, 0.7, rule);
            cv.eyebrow(FONT_HEL_B, 7.0, mx + 28.0, ty + 7.0, slate, "TASK");
            cv.eyebrow(FONT_HEL_B, 7.0, mx + cw - 150.0, ty + 7.0, slate, "OWNER");
            cv.text_right(FONT_HEL_B, 7.0, mx + cw - 10.0, ty + 7.0, slate, "DUE");

            let actions = [
                (
                    true,
                    "Update Windows installer hook for Default Apps",
                    "Platform",
                    "Dec 24",
                ),
                (
                    false,
                    "Verify 18-language translation coverage",
                    "Localization",
                    "Dec 26",
                ),
                (
                    false,
                    "Run full smoke test across Windows & Linux builds",
                    "QA Lead",
                    "Dec 28",
                ),
                (
                    false,
                    "Draft concise release notes for GitHub v1.1.4",
                    "Docs",
                    "Dec 29",
                ),
            ];
            for (done, task, owner, due) in actions {
                ty -= 30.0;
                cv.checkbox(mx + 8.0, ty + 9.0, 10.0, done, teal);
                cv.text_left(
                    FONT_HEL,
                    9.0,
                    mx + 28.0,
                    ty + 11.0,
                    if done { muted } else { ink },
                    task,
                );
                cv.rounded_rect(
                    mx + cw - 156.0,
                    ty + 7.0,
                    68.0,
                    15.0,
                    7.5,
                    Some(teal_tint),
                    None,
                );
                cv.text_center(FONT_HEL_B, 7.2, mx + cw - 122.0, ty + 11.8, teal, owner);
                cv.text_right(FONT_COU, 8.2, mx + cw - 10.0, ty + 11.0, slate, due);
                cv.hline(mx, mx + cw, ty, 0.5, rule);
            }

            // Next meeting footer strip
            cv.rounded_rect(mx, 54.0, cw, 38.0, 5.0, Some(surface), Some((rule, 0.6)));
            cv.text_left(FONT_HEL_B, 8.8, mx + 14.0, 69.0, teal, "NEXT MEETING:");
            cv.text_left(
                FONT_HEL,
                8.8,
                mx + 92.0,
                69.0,
                ink,
                "January 7, 2027 at 10:00 AM  •  v1.2 Kickoff & Feedback Review",
            );
        }

        TemplateKind::Flyer => {
            title = "Event Flyer - Tech Summit";
            let violet = (0.298, 0.114, 0.584);
            let violet_light = (0.424, 0.157, 0.851);
            let amber = (0.961, 0.620, 0.043);
            let mx = 48.0_f32;
            let cw = page_w - mx * 2.0;

            // Hero geometric banner
            cv.fill_rect(0.0, 548.0, page_w, 294.0, violet);
            cv.polygon(
                &[
                    (0.0, 548.0),
                    (page_w, 548.0),
                    (page_w, 646.0),
                    (240.0, 548.0),
                ],
                violet_light,
            );
            cv.polygon(
                &[(page_w - 170.0, 842.0), (page_w, 842.0), (page_w, 698.0)],
                (0.357, 0.129, 0.714),
            );
            cv.fill_rect(mx, 782.0, 148.0, 22.0, amber);
            cv.text_center(
                FONT_HEL_B,
                8.0,
                mx + 74.0,
                789.5,
                (0.12, 0.08, 0.02),
                "ANNUAL COMMUNITY EVENT",
            );

            cv.text_left(FONT_HEL_B, 38.0, mx, 720.0, (1.0, 1.0, 1.0), "COMMUNITY");
            cv.text_left(FONT_HEL_B, 38.0, mx, 678.0, (1.0, 1.0, 1.0), "TECH SUMMIT");
            cv.text_left(FONT_HEL_B, 38.0, mx + 294.0, 678.0, amber, "2026");
            cv.hline(mx, mx + 92.0, 658.0, 3.0, amber);
            cv.text_left(
                FONT_HEL,
                12.0,
                mx,
                628.0,
                (0.92, 0.89, 1.0),
                "Open-Source Systems, Pure Rust & Local-First Software",
            );
            cv.text_left(
                FONT_HEL,
                10.0,
                mx,
                608.0,
                (0.82, 0.76, 0.96),
                "Workshops, live demos, lightning talks, and community networking.",
            );

            // 3-column info cards
            let cw3 = (cw - 24.0) / 3.0;
            let info = [
                ("DATE", "Saturday, Dec 26", "Doors open 9:30 AM"),
                ("TIME", "10:00 AM - 5:00 PM", "Includes lunch break"),
                ("VENUE", "Main Auditorium", "In-person & Livestream"),
            ];
            for (i, (lbl, big, sub)) in info.iter().enumerate() {
                let cx = mx + (i as f32) * (cw3 + 12.0);
                cv.rounded_rect(
                    cx,
                    456.0,
                    cw3,
                    66.0,
                    6.0,
                    Some(surface),
                    Some((violet, 0.8)),
                );
                cv.eyebrow(FONT_HEL_B, 7.2, cx + 14.0, 504.0, violet, lbl);
                cv.text_left(FONT_HEL_B, 11.2, cx + 14.0, 485.0, ink, big);
                cv.text_left(FONT_HEL, 8.2, cx + 14.0, 469.0, muted, sub);
            }

            // 2-column schedule & highlights
            let col_w = (cw - 28.0) * 0.5;
            let right_x = mx + col_w + 28.0;
            cv.eyebrow(FONT_HEL_B, 7.8, mx, 420.0, violet, "SCHEDULE");
            cv.hline(mx, mx + col_w, 412.0, 1.0, violet);
            let sched = [
                ("10:00", "Opening Keynote: Fast Local-First Apps"),
                ("11:15", "Workshop: Pure-Rust PDFs & WebAssembly"),
                ("13:00", "Lunch & Open-Source Maintainer Booths"),
                ("14:30", "Panel: Shipping Tiny Cross-Platform Tools"),
                ("16:00", "Community Lightning Talks & Closing"),
            ];
            let mut sy = 388.0;
            for (tm, talk) in sched {
                cv.text_left(FONT_COU_B, 9.2, mx, sy, violet, tm);
                for (li, line) in cv
                    .wrap_text(FONT_HEL, 9.0, talk, col_w - 48.0)
                    .iter()
                    .enumerate()
                {
                    cv.text_left(FONT_HEL, 9.0, mx + 46.0, sy - (li as f32) * 12.0, ink, line);
                }
                sy -= 34.0;
                cv.hline(mx, mx + col_w, sy + 14.0, 0.4, rule);
            }

            cv.eyebrow(FONT_HEL_B, 7.8, right_x, 420.0, violet, "WHY ATTEND");
            cv.hline(right_x, right_x + col_w, 412.0, 1.0, violet);
            let perks = [
                (
                    "Hands-On Labs",
                    "Bring your laptop and build working desktop tools from scratch.",
                ),
                (
                    "Meet Maintainers",
                    "Talk directly with authors of open-source Rust and web projects.",
                ),
                (
                    "Free Resources",
                    "Get sample code, slide decks, and workshop templates to keep.",
                ),
            ];
            let mut py = 386.0;
            for (h, d) in perks {
                cv.rounded_rect(
                    right_x,
                    py - 24.0,
                    col_w,
                    44.0,
                    5.0,
                    Some((0.97, 0.95, 1.0)),
                    Some(((0.85, 0.80, 0.98), 0.6)),
                );
                cv.text_left(FONT_HEL_B, 9.6, right_x + 12.0, py + 4.0, violet, h);
                for (li, line) in cv
                    .wrap_text(FONT_HEL, 8.2, d, col_w - 24.0)
                    .iter()
                    .enumerate()
                {
                    cv.text_left(
                        FONT_HEL,
                        8.2,
                        right_x + 12.0,
                        py - 9.0 - (li as f32) * 10.5,
                        slate,
                        line,
                    );
                }
                py -= 58.0;
            }

            // Bottom CTA band
            cv.rounded_rect(mx, 58.0, cw, 94.0, 8.0, Some(violet), None);
            cv.rounded_rect(mx + 22.0, 108.0, 110.0, 20.0, 10.0, Some(amber), None);
            cv.text_center(
                FONT_HEL_B,
                7.8,
                mx + 77.0,
                115.0,
                (0.12, 0.08, 0.02),
                "FREE ADMISSION",
            );
            cv.text_left(
                FONT_HEL_B,
                17.0,
                mx + 22.0,
                82.0,
                (1.0, 1.0, 1.0),
                "Reserve your seat today",
            );
            cv.text_right(
                FONT_COU_B,
                10.0,
                mx + cw - 22.0,
                102.0,
                amber,
                "summit.example.org/rsvp",
            );
            cv.text_right(
                FONT_HEL,
                8.8,
                mx + cw - 22.0,
                84.0,
                (0.90, 0.86, 1.0),
                "Edit every detail directly in Paperbat",
            );
        }

        TemplateKind::CoverLetter => {
            title = "Cover Letter";
            let accent = (0.145, 0.388, 0.922);
            let mx = 66.0_f32;
            let cw = page_w - mx * 2.0;

            cv.text_left(FONT_HEL_B, 22.0, mx, 768.0, ink, "ALEX RIVERA");
            cv.text_left(
                FONT_HEL,
                10.0,
                mx,
                750.0,
                accent,
                "Senior Systems & Software Engineer",
            );
            cv.text_right(
                FONT_HEL,
                8.5,
                page_w - mx,
                768.0,
                slate,
                "alex.rivera@example.com",
            );
            cv.text_right(
                FONT_HEL,
                8.5,
                page_w - mx,
                755.0,
                slate,
                "+1 (415) 555-0194  •  San Francisco, CA",
            );
            cv.hline(mx, page_w - mx, 735.0, 1.8, accent);
            cv.hline(mx, page_w - mx, 731.0, 0.5, rule);

            cv.text_right(
                FONT_TIM,
                10.0,
                page_w - mx,
                696.0,
                muted,
                "December 24, 2026",
            );

            cv.text_left(FONT_HEL_B, 10.0, mx, 668.0, ink, "Hiring Manager");
            cv.text_left(
                FONT_TIM,
                10.2,
                mx,
                653.0,
                slate,
                "Core Platform Engineering",
            );
            cv.text_left(FONT_TIM, 10.2, mx, 639.0, slate, "Meridian Software Inc.");
            cv.text_left(
                FONT_TIM,
                10.2,
                mx,
                625.0,
                slate,
                "100 Harbor Way, Suite 900, San Francisco, CA",
            );

            cv.rounded_rect(mx, 584.0, cw, 24.0, 4.0, Some(surface), None);
            cv.fill_rect(mx, 584.0, 3.0, 24.0, accent);
            cv.text_left(
                FONT_HEL_B,
                9.2,
                mx + 12.0,
                593.0,
                ink,
                "RE: Application for Senior Rust Engineer",
            );

            let mut cy = 548.0;
            cv.text_left(FONT_TIM_B, 10.8, mx, cy, ink, "Dear Hiring Manager,");
            cy -= 24.0;

            let paras = [
                "I am writing to express my strong interest in the Senior Rust Engineer position at Meridian Software. Over the past six years, I have designed fast, resilient systems and desktop tools with an emphasis on small binary footprints, predictable performance, and thoughtful user experience.",
                "At Acme Cloud Systems, I led the migration of our core ingestion service to Rust, improving reliability while substantially lowering infrastructure cost. Beyond backend systems, I maintain local-first desktop software built in pure Rust and WebAssembly, giving me a full-stack view from low-level file formats up to polished interfaces.",
            ];
            for p in paras {
                for line in cv.wrap_text(FONT_TIM, 10.5, p, cw) {
                    cv.text_left(FONT_TIM, 10.5, mx, cy, ink, &line);
                    cy -= 15.8;
                }
                cy -= 10.0;
            }

            // Highlight callout box
            cv.rounded_rect(
                mx,
                cy - 68.0,
                cw,
                74.0,
                4.0,
                Some((0.949, 0.969, 1.0)),
                None,
            );
            cv.fill_rect(mx, cy - 68.0, 3.0, 74.0, accent);
            cv.text_left(
                FONT_HEL_B,
                8.2,
                mx + 14.0,
                cy - 10.0,
                accent,
                "HIGHLIGHTS I WOULD BRING TO MERIDIAN",
            );
            cv.text_left(
                FONT_TIM,
                9.8,
                mx + 14.0,
                cy - 28.0,
                ink,
                "•  Reduced production memory footprint by 64% across core API services.",
            );
            cv.text_left(
                FONT_TIM,
                9.8,
                mx + 14.0,
                cy - 44.0,
                ink,
                "•  Shipped cross-platform desktop releases with automated test coverage.",
            );
            cv.text_left(
                FONT_TIM,
                9.8,
                mx + 14.0,
                cy - 60.0,
                ink,
                "•  Mentored engineers on profiling, security hygiene, and clear code review.",
            );
            cy -= 96.0;

            let closing_para = "I would welcome the opportunity to discuss how my background aligns with Meridian's upcoming roadmap. Thank you for your time and consideration.";
            for line in cv.wrap_text(FONT_TIM, 10.5, closing_para, cw) {
                cv.text_left(FONT_TIM, 10.5, mx, cy, ink, &line);
                cy -= 15.8;
            }

            cy -= 26.0;
            cv.text_left(FONT_TIM, 10.5, mx, cy, ink, "Sincerely,");
            cy -= 46.0;
            cv.hline(mx, mx + 180.0, cy + 6.0, 0.6, muted);
            cv.text_left(FONT_HEL_B, 11.0, mx, cy - 10.0, ink, "Alex Rivera");
            cv.text_left(
                FONT_HEL,
                8.8,
                mx,
                cy - 24.0,
                muted,
                "alex.rivera@example.com  •  github.com/alexrivera",
            );
        }

        TemplateKind::Proposal => {
            title = "Project Proposal";
            let indigo = (0.192, 0.180, 0.506);
            let cyan = (0.008, 0.518, 0.780);
            let mx = 46.0_f32;
            let cw = page_w - mx * 2.0;

            // Executive header card
            cv.rounded_rect(mx, 676.0, cw, 120.0, 8.0, Some(indigo), None);
            cv.fill_rect(mx, 676.0, cw, 5.0, cyan);
            cv.eyebrow(
                FONT_HEL_B,
                7.6,
                mx + 24.0,
                766.0,
                (0.56, 0.85, 0.98),
                "PROJECT PROPOSAL",
            );
            cv.text_left(
                FONT_HEL_B,
                22.0,
                mx + 24.0,
                738.0,
                (1.0, 1.0, 1.0),
                "Offline Document Workflow Upgrade",
            );
            cv.text_left(
                FONT_HEL,
                9.2,
                mx + 24.0,
                712.0,
                (0.82, 0.84, 0.96),
                "Prepared for: Meridian Operations Team   •   Prepared by: Northstar Studio",
            );
            cv.text_left(
                FONT_COU,
                8.2,
                mx + 24.0,
                694.0,
                (0.65, 0.87, 0.98),
                "REF PROP-2026-14   |   VALID UNTIL JANUARY 31, 2027",
            );

            // Executive Summary
            cv.rounded_rect(mx, 586.0, cw, 72.0, 5.0, Some(surface), Some((rule, 0.6)));
            cv.fill_rect(mx, 586.0, 3.5, 72.0, cyan);
            cv.eyebrow(
                FONT_HEL_B,
                7.2,
                mx + 16.0,
                641.0,
                indigo,
                "EXECUTIVE SUMMARY",
            );
            let mut sy = 623.0;
            for line in cv.wrap_text(
                FONT_HEL,
                9.2,
                "This proposal outlines a 6-week engagement to modernize Meridian's internal PDF review, signing, and archival process using a fast local-first desktop toolset. Goals include removing cloud subscription dependencies, standardizing templates, and cutting document turnaround time.",
                cw - 32.0,
            ) {
                cv.text_left(FONT_HEL, 9.2, mx + 16.0, sy, slate, &line);
                sy -= 13.0;
            }

            // 2x2 Scope grid
            cv.eyebrow(FONT_HEL_B, 7.4, mx, 558.0, indigo, "SCOPE & DELIVERABLES");
            let gw = (cw - 14.0) * 0.5;
            let gh = 68.0;
            let deliverables = [
                (
                    "01",
                    "Workflow Discovery",
                    "Audit current PDF creation, editing, and sign-off steps across teams.",
                ),
                (
                    "02",
                    "Template Library",
                    "Build 8 reusable vector templates aligned with company branding.",
                ),
                (
                    "03",
                    "Editor & Signing Rollout",
                    "Deploy offline desktop app, default handler rules, and quick guides.",
                ),
                (
                    "04",
                    "Training & Handoff",
                    "Run live onboarding session with admin runbooks and verification tests.",
                ),
            ];
            for (i, (num, heading, desc)) in deliverables.iter().enumerate() {
                let col = i % 2;
                let row = i / 2;
                let dx = mx + (col as f32) * (gw + 14.0);
                let dy = 478.0 - (row as f32) * (gh + 12.0);
                cv.rounded_rect(
                    dx,
                    dy,
                    gw,
                    gh,
                    5.0,
                    Some((1.0, 1.0, 1.0)),
                    Some((rule, 0.7)),
                );
                cv.circle(dx + 22.0, dy + gh - 22.0, 11.0, Some(cyan), None);
                cv.text_center(
                    FONT_COU_B,
                    8.0,
                    dx + 22.0,
                    dy + gh - 25.0,
                    (1.0, 1.0, 1.0),
                    num,
                );
                cv.text_left(FONT_HEL_B, 9.8, dx + 40.0, dy + gh - 25.0, ink, heading);
                for (li, line) in cv
                    .wrap_text(FONT_HEL, 8.2, desc, gw - 28.0)
                    .iter()
                    .enumerate()
                {
                    cv.text_left(
                        FONT_HEL,
                        8.2,
                        dx + 14.0,
                        dy + 24.0 - (li as f32) * 11.0,
                        slate,
                        line,
                    );
                }
            }

            // Visual Timeline
            cv.eyebrow(FONT_HEL_B, 7.4, mx, 370.0, indigo, "TIMELINE (6 WEEKS)");
            let tl_y = 336.0;
            cv.hline(mx + 30.0, page_w - mx - 30.0, tl_y, 2.0, (0.80, 0.84, 0.90));
            let phases = [
                ("Week 1", "Discovery"),
                ("Weeks 2-3", "Build"),
                ("Weeks 4-5", "Rollout"),
                ("Week 6", "Training"),
            ];
            for (i, (wk, label)) in phases.iter().enumerate() {
                let px = mx + 52.0 + (i as f32) * ((cw - 104.0) / 3.0);
                cv.circle(
                    px,
                    tl_y,
                    7.0,
                    Some(if i % 2 == 0 { indigo } else { cyan }),
                    Some(((1.0, 1.0, 1.0), 1.5)),
                );
                cv.text_center(FONT_HEL_B, 8.0, px, tl_y + 14.0, indigo, wk);
                cv.text_center(FONT_HEL, 8.0, px, tl_y - 18.0, slate, label);
            }

            // Investment Table
            cv.eyebrow(FONT_HEL_B, 7.4, mx, 286.0, indigo, "INVESTMENT SUMMARY");
            let mut iy = 258.0;
            cv.fill_rect(mx, iy, cw, 20.0, indigo);
            cv.eyebrow(
                FONT_HEL_B,
                7.0,
                mx + 12.0,
                iy + 7.0,
                (1.0, 1.0, 1.0),
                "PHASE",
            );
            cv.text_right(
                FONT_HEL_B,
                7.0,
                page_w - mx - 12.0,
                iy + 7.0,
                (1.0, 1.0, 1.0),
                "ESTIMATE",
            );
            for (phase, price) in [
                ("01  Discovery & Process Mapping", "$1,200.00"),
                ("02  Brand Templates & Desktop Setup", "$2,800.00"),
                ("03  Training, QA & Handover Pack", "$950.00"),
            ] {
                iy -= 26.0;
                cv.text_left(FONT_HEL, 9.0, mx + 12.0, iy + 8.0, ink, phase);
                cv.text_right(FONT_HEL, 9.0, page_w - mx - 12.0, iy + 8.0, slate, price);
                cv.hline(mx, mx + cw, iy, 0.5, rule);
            }
            iy -= 30.0;
            cv.rounded_rect(
                mx,
                iy,
                cw,
                26.0,
                4.0,
                Some((0.937, 0.949, 0.996)),
                Some((indigo, 0.7)),
            );
            cv.text_left(
                FONT_HEL_B,
                9.6,
                mx + 12.0,
                iy + 9.0,
                indigo,
                "TOTAL PROJECT INVESTMENT",
            );
            cv.text_right(
                FONT_HEL_B,
                11.0,
                page_w - mx - 12.0,
                iy + 8.5,
                indigo,
                "$4,950.00",
            );

            // Dual sign-off
            let sig_w = (cw - 48.0) * 0.5;
            cv.eyebrow(FONT_HEL_B, 7.0, mx, 108.0, muted, "ACCEPTED BY (CLIENT)");
            cv.hline(mx, mx + sig_w, 72.0, 0.6, slate);
            cv.text_left(FONT_HEL, 8.0, mx, 58.0, muted, "Name, Title & Date");

            let rx = mx + sig_w + 48.0;
            cv.eyebrow(FONT_HEL_B, 7.0, rx, 108.0, muted, "APPROVED BY (PROVIDER)");
            cv.hline(rx, rx + sig_w, 72.0, 0.6, slate);
            cv.text_left(FONT_HEL, 8.0, rx, 58.0, muted, "Name, Title & Date");
        }

        TemplateKind::Contract => {
            title = "Mutual Non-Disclosure Agreement";
            let mx = 68.0_f32;
            let cw = page_w - mx * 2.0;

            cv.hline(mx, page_w - mx, 782.0, 1.8, ink);
            cv.hline(mx, page_w - mx, 777.0, 0.5, slate);
            cv.text_center_tracked(
                FONT_TIM_B,
                14.5,
                page_w * 0.5,
                750.0,
                ink,
                "MUTUAL NON-DISCLOSURE AGREEMENT",
                1.1,
            );
            cv.text_center(
                FONT_TIM_I,
                9.6,
                page_w * 0.5,
                732.0,
                muted,
                "Effective Date: December 24, 2026",
            );
            cv.hline(mx, page_w - mx, 720.0, 0.5, slate);

            let mut ly = 694.0;
            let intro = "This Mutual Non-Disclosure Agreement (the \"Agreement\") is entered into by and between the parties identified below for the purpose of evaluating a potential business or technical collaboration (the \"Purpose\").";
            for line in cv.wrap_text(FONT_TIM, 9.8, intro, cw) {
                cv.text_left(FONT_TIM, 9.8, mx, ly, ink, &line);
                ly -= 14.2;
            }

            // Parties box
            ly -= 10.0;
            let pw = (cw - 16.0) * 0.5;
            cv.rounded_rect(
                mx,
                ly - 52.0,
                pw,
                56.0,
                3.0,
                Some(surface),
                Some((rule, 0.7)),
            );
            cv.text_left(FONT_HEL_B, 7.2, mx + 12.0, ly - 10.0, slate, "PARTY A");
            cv.text_left(
                FONT_TIM_B,
                9.8,
                mx + 12.0,
                ly - 26.0,
                ink,
                "[Company A Legal Name]",
            );
            cv.text_left(
                FONT_TIM,
                8.8,
                mx + 12.0,
                ly - 40.0,
                muted,
                "[Street Address, City, Country]",
            );

            let pbx = mx + pw + 16.0;
            cv.rounded_rect(
                pbx,
                ly - 52.0,
                pw,
                56.0,
                3.0,
                Some(surface),
                Some((rule, 0.7)),
            );
            cv.text_left(FONT_HEL_B, 7.2, pbx + 12.0, ly - 10.0, slate, "PARTY B");
            cv.text_left(
                FONT_TIM_B,
                9.8,
                pbx + 12.0,
                ly - 26.0,
                ink,
                "[Company B Legal Name]",
            );
            cv.text_left(
                FONT_TIM,
                8.8,
                pbx + 12.0,
                ly - 40.0,
                muted,
                "[Street Address, City, Country]",
            );
            ly -= 76.0;

            type Clause<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);
            let clauses: &[Clause<'_>] = &[
                (
                    "1. Confidential Information",
                    "\"Confidential Information\" means any non-public business, technical, financial, or customer information disclosed by one party (\"Disclosing Party\") to the other (\"Receiving Party\"), whether orally or in writing, that is marked confidential or would reasonably be understood to be confidential.",
                    &[],
                ),
                (
                    "2. Obligations of Confidentiality",
                    "The Receiving Party agrees to:",
                    &[
                        (
                            "(a)",
                            "use Confidential Information solely to evaluate or carry out the Purpose;",
                        ),
                        (
                            "(b)",
                            "protect such information using at least reasonable care and limit access to personnel with a need to know who are bound by confidentiality duties.",
                        ),
                    ],
                ),
                (
                    "3. Exclusions",
                    "Obligations under Section 2 do not apply to information that becomes publicly available without breach, was rightfully known prior to disclosure, is independently developed without use of Confidential Information, or is required to be disclosed by law.",
                    &[],
                ),
                (
                    "4. Term & Return of Materials",
                    "This Agreement remains in effect for two (2) years from the Effective Date, and confidentiality obligations survive for three (3) years after termination. Upon written request, the Receiving Party shall promptly return or destroy all Confidential Information.",
                    &[],
                ),
                (
                    "5. Governing Law",
                    "This Agreement shall be governed by and construed in accordance with the laws of [Jurisdiction], without regard to its conflict-of-laws principles.",
                    &[],
                ),
            ];
            for (heading, body, subs) in clauses {
                cv.text_left(FONT_TIM_B, 10.2, mx, ly, ink, heading);
                ly -= 14.5;
                for line in cv.wrap_text(FONT_TIM, 9.6, body, cw) {
                    cv.text_left(FONT_TIM, 9.6, mx, ly, ink, &line);
                    ly -= 13.6;
                }
                for (label, text) in *subs {
                    for (li, line) in cv
                        .wrap_text(FONT_TIM, 9.5, text, cw - 28.0)
                        .iter()
                        .enumerate()
                    {
                        if li == 0 {
                            cv.text_left(FONT_TIM_B, 9.5, mx + 8.0, ly, slate, label);
                        }
                        cv.text_left(FONT_TIM, 9.5, mx + 28.0, ly, ink, line);
                        ly -= 13.4;
                    }
                }
                ly -= 10.0;
            }

            // Formal dual signature block
            cv.hline(mx, page_w - mx, 198.0, 0.5, rule);
            cv.text_left(FONT_TIM_I, 9.2, mx, 182.0, slate, "IN WITNESS WHEREOF, the parties have executed this Agreement as of the Effective Date.");

            for (col_idx, label) in ["PARTY A", "PARTY B"].iter().enumerate() {
                let sx = mx + (col_idx as f32) * (pw + 16.0);
                cv.text_left(FONT_HEL_B, 7.3, sx, 160.0, slate, label);
                cv.hline(sx, sx + pw - 8.0, 128.0, 0.6, ink);
                cv.text_left(FONT_TIM, 8.2, sx, 117.0, muted, "Signature");
                cv.hline(sx, sx + pw - 8.0, 96.0, 0.5, slate);
                cv.text_left(FONT_TIM, 8.2, sx, 85.0, muted, "Printed Name & Title");
                cv.hline(sx, sx + pw - 8.0, 66.0, 0.5, slate);
                cv.text_left(FONT_TIM, 8.2, sx, 55.0, muted, "Date");
            }

            cv.hline(mx, page_w - mx, 38.0, 0.5, rule);
            cv.text_left(
                FONT_TIM,
                7.8,
                mx,
                26.0,
                muted,
                "Confidential Template  •  Review with legal counsel before signing",
            );
            cv.text_right(FONT_TIM, 7.8, page_w - mx, 26.0, muted, "Page 1 of 1");
        }

        TemplateKind::Certificate => {
            title = "Certificate of Achievement";
            let navy = (0.059, 0.161, 0.259);
            let gold = (0.706, 0.533, 0.180);
            let gold_soft = (0.855, 0.745, 0.490);
            let ivory = (0.992, 0.984, 0.969);
            let cx = page_w * 0.5;

            cv.fill_rect(0.0, 0.0, page_w, page_h, ivory);
            // Outer navy border & inner gold border
            cv.stroke_rect(26.0, 26.0, page_w - 52.0, page_h - 52.0, 3.0, navy);
            cv.stroke_rect(35.0, 35.0, page_w - 70.0, page_h - 70.0, 0.9, gold);

            // Corner L-brackets
            let c_len = 26.0;
            for (bx, by, dx, dy) in [
                (44.0_f32, 44.0_f32, 1.0_f32, 1.0_f32),
                (page_w - 44.0, 44.0, -1.0, 1.0),
                (44.0, page_h - 44.0, 1.0, -1.0),
                (page_w - 44.0, page_h - 44.0, -1.0, -1.0),
            ] {
                cv.hline(bx, bx + dx * c_len, by, 1.8, navy);
                cv.vline(bx, by, by + dy * c_len, 1.8, navy);
            }

            cv.text_center_tracked(
                FONT_HEL_B,
                10.5,
                cx,
                496.0,
                gold,
                "CERTIFICATE OF ACHIEVEMENT",
                2.6,
            );
            cv.text_center(FONT_TIM_B, 34.0, cx, 444.0, navy, "Honor & Excellence");
            // Ornamental gold divider with diamond
            cv.hline(cx - 170.0, cx - 18.0, 424.0, 0.8, gold);
            cv.hline(cx + 18.0, cx + 170.0, 424.0, 0.8, gold);
            cv.polygon(
                &[
                    (cx, 431.0),
                    (cx + 7.0, 424.0),
                    (cx, 417.0),
                    (cx - 7.0, 424.0),
                ],
                gold,
            );

            cv.text_center_tracked(FONT_HEL, 9.5, cx, 384.0, slate, "PROUDLY PRESENTED TO", 1.8);
            cv.text_center(FONT_TIM_I, 36.0, cx, 330.0, ink, "Alex Rivera");
            cv.hline(cx - 210.0, cx + 210.0, 316.0, 0.9, gold);

            let citation = "In recognition of outstanding dedication, technical craftsmanship, and meaningful contribution to the Open Systems Engineering Program completed with distinction in December 2026.";
            let mut cy = 278.0;
            for line in cv.wrap_text(FONT_TIM, 12.2, citation, 540.0) {
                cv.text_center(FONT_TIM, 12.2, cx, cy, slate, &line);
                cy -= 19.0;
            }

            // Bottom 3-column footer: left sig, center medallion, right date/id
            cv.hline(104.0, 294.0, 118.0, 0.8, navy);
            cv.text_center(FONT_TIM_B, 10.5, 199.0, 100.0, ink, "Jordan Ellis");
            cv.text_center(FONT_HEL, 8.0, 199.0, 86.0, muted, "PROGRAM DIRECTOR");

            cv.seal_rosette(cx, 126.0, 42.0, 35.0, 18, gold);
            cv.circle(cx, 126.0, 29.0, Some(navy), Some((gold_soft, 1.2)));
            cv.circle(cx, 126.0, 24.0, None, Some((gold, 0.6)));
            cv.text_center_tracked(FONT_HEL_B, 7.0, cx, 134.0, gold_soft, "OFFICIAL", 0.9);
            cv.text_center(FONT_TIM_B, 13.0, cx, 118.0, (1.0, 1.0, 1.0), "2026");

            cv.hline(page_w - 294.0, page_w - 104.0, 118.0, 0.8, navy);
            cv.text_center(
                FONT_TIM_B,
                10.5,
                page_w - 199.0,
                100.0,
                ink,
                "December 24, 2026",
            );
            cv.text_center(
                FONT_COU,
                7.8,
                page_w - 199.0,
                86.0,
                muted,
                "ID: PB-2026-0042",
            );
        }
    }

    let content_id = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: cv.ops }.encode()?,
    ));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), page_w.into(), page_h.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => 1,
            "Kids" => vec![Object::Reference(page_id)],
        }),
    );
    let info_id = doc.add_object(dictionary! {
        "Title" => lopdf::text_string(title),
        "Creator" => Object::string_literal("Paperbat Template Studio"),
    });
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}
