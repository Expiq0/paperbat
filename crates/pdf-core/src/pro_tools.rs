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

/// Generate clean, ready-to-edit pure-Rust PDF templates (Invoice, Resume, Meeting Notes, Flyer).
pub fn create_template_pdf(kind: TemplateKind, output: &Path) -> Result<()> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let f_reg = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let f_bold = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold" },
    );
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => f_reg, "F2" => f_bold },
    });

    type TemplateSpec = (
        &'static str,
        (f32, f32, f32),
        Vec<(&'static str, f32, bool)>,
    );
    let (title, accent, lines): TemplateSpec = match kind {
        TemplateKind::Invoice => (
            "INVOICE #INV-2026-001",
            (0.85, 0.14, 0.30),
            vec![
                (
                    "From: Your Company Name  |  billing@company.com",
                    700.0,
                    false,
                ),
                ("Bill To: Client Name  |  Due Date: 30 Days", 678.0, false),
                (
                    "DESCRIPTION                                         QTY      AMOUNT",
                    630.0,
                    true,
                ),
                (
                    "1. Software Consulting & Architecture               1        $1,500.00",
                    602.0,
                    false,
                ),
                (
                    "2. UI/UX Design & Prototyping                       1          $850.00",
                    580.0,
                    false,
                ),
                ("TOTAL DUE: $2,350.00", 525.0, true),
                (
                    "Payment Notes: Bank Transfer / QRIS. Thank you for your business!",
                    480.0,
                    false,
                ),
            ],
        ),
        TemplateKind::Resume => (
            "ALEX RIVERA — SOFTWARE ENGINEER",
            (0.11, 0.36, 0.78),
            vec![
                (
                    "email@example.com  |  github.com/username  |  Jakarta, Indonesia",
                    700.0,
                    false,
                ),
                ("EXPERIENCE", 652.0, true),
                (
                    "Senior Systems Engineer — Acme Corp (2024 - Present)",
                    628.0,
                    true,
                ),
                (
                    "- Architected high-throughput Rust microservices handling 50k+ RPS.",
                    608.0,
                    false,
                ),
                (
                    "- Reduced cloud memory consumption by 68% across core APIs.",
                    590.0,
                    false,
                ),
                ("SKILLS", 542.0, true),
                (
                    "Rust, TypeScript, React, PostgreSQL, Docker, Linux, Distributed Systems",
                    518.0,
                    false,
                ),
            ],
        ),
        TemplateKind::MeetingNotes => (
            "PROJECT MEETING NOTES",
            (0.10, 0.55, 0.38),
            vec![
                (
                    "Date: December 2026   |   Attendees: Product, Engineering, Design",
                    700.0,
                    false,
                ),
                ("AGENDA & KEY DECISIONS", 652.0, true),
                (
                    "1. Confirmed v0.2 milestone scope and release schedule.",
                    628.0,
                    false,
                ),
                (
                    "2. Prioritized offline performance and zero-telemetry architecture.",
                    606.0,
                    false,
                ),
                ("ACTION ITEMS", 558.0, true),
                (
                    "[ ] Finalize automated integration tests (Owner: Engineering)",
                    534.0,
                    false,
                ),
                (
                    "[ ] Publish public GitHub release binaries (Owner: Release Lead)",
                    512.0,
                    false,
                ),
            ],
        ),
        TemplateKind::Flyer => (
            "COMMUNITY TECH SUMMIT 2026",
            (0.48, 0.20, 0.80),
            vec![
                (
                    "Open-Source Systems, Rust & Local-First Software",
                    695.0,
                    true,
                ),
                (
                    "Saturday, 10:00 AM - 5:00 PM  |  Main Auditorium & Online",
                    662.0,
                    false,
                ),
                ("HIGHLIGHTS", 614.0, true),
                (
                    "- Live Rust systems & desktop architecture workshops",
                    588.0,
                    false,
                ),
                (
                    "- Open-source maintainer lightning talks & Q&A",
                    564.0,
                    false,
                ),
                (
                    "Free Admission — Edit this flyer directly inside Paperbat!",
                    510.0,
                    true,
                ),
            ],
        ),
    };

    let mut ops = vec![
        Operation::new(
            "rg",
            vec![accent.0.into(), accent.1.into(), accent.2.into()],
        ),
        Operation::new("re", vec![0.into(), 748.into(), 595.into(), 94.into()]),
        Operation::new("f", vec![]),
        Operation::new("BT", vec![]),
        Operation::new("rg", vec![1.0.into(), 1.0.into(), 1.0.into()]),
        Operation::new("Tf", vec!["F2".into(), 22.into()]),
        Operation::new("Td", vec![44.into(), 785.into()]),
        Operation::new("Tj", vec![winansi(title)]),
        Operation::new("ET", vec![]),
    ];

    for (text, y, bold) in lines {
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new(
            "rg",
            vec![0.14.into(), 0.14.into(), 0.18.into()],
        ));
        ops.push(Operation::new(
            "Tf",
            vec![
                if bold { "F2" } else { "F1" }.into(),
                if bold { 13 } else { 11 }.into(),
            ],
        ));
        ops.push(Operation::new("Td", vec![44.into(), y.into()]));
        ops.push(Operation::new("Tj", vec![winansi(text)]));
        ops.push(Operation::new("ET", vec![]));
    }

    let content_id = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode()?,
    ));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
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
