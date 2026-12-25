use crate::page::{begin_overlay, displayed_size, winansi};
use crate::{NormalizedRect, PdfError, Result};
use lopdf::{Document, Object, ObjectId, content::Operation, dictionary};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RgbColor {
    /// Red channel 0.0..=1.0
    pub r: f32,
    /// Green channel 0.0..=1.0
    pub g: f32,
    /// Blue channel 0.0..=1.0
    pub b: f32,
}

impl Default for RgbColor {
    fn default() -> Self {
        Self {
            r: 0.08,
            g: 0.08,
            b: 0.10,
        }
    }
}

impl RgbColor {
    pub fn clamp(self) -> Self {
        Self {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
        }
    }
}

#[allow(dead_code)]
fn ensure_helvetica_font(doc: &mut Document, page_id: ObjectId, bold: bool) -> Result<String> {
    let base_font = if bold { "Helvetica-Bold" } else { "Helvetica" };
    let font_key = if bold { "PBHelvB" } else { "PBHelv" };

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => base_font, "Encoding" => "WinAnsiEncoding",
    });

    ensure_resource_entry(doc, page_id, b"Font", font_key.as_bytes(), font_id)?;
    Ok(font_key.to_string())
}

fn ensure_alpha_extgstate(doc: &mut Document, page_id: ObjectId, alpha: f32) -> Result<String> {
    let gs_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => alpha.clamp(0.05, 1.0),
        "CA" => alpha.clamp(0.05, 1.0),
    });
    let gs_key = format!("PBGS{}", gs_id.0);
    ensure_resource_entry(doc, page_id, b"ExtGState", gs_key.as_bytes(), gs_id)?;
    Ok(gs_key)
}

fn ensure_resource_entry(
    doc: &mut Document,
    page_id: ObjectId,
    category: &[u8],
    name: &[u8],
    target_id: ObjectId,
) -> Result<()> {
    // Own copy, including inherited entries, so shared dictionaries are never mutated
    let mut resources = crate::edit_in_place::page_resources(doc, page_id);
    let mut subdict = match resources.get(category).ok() {
        Some(Object::Reference(r)) => doc
            .get_object(*r)
            .ok()
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default(),
        Some(Object::Dictionary(d)) => d.clone(),
        _ => lopdf::Dictionary::new(),
    };

    subdict.set(name, Object::Reference(target_id));
    resources.set(category, Object::Dictionary(subdict));

    if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(|o| o.as_dict_mut()) {
        page_dict.set("Resources", Object::Dictionary(resources));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddTextOptions {
    pub align: Option<String>,
    pub highlight_color: Option<RgbColor>,
    pub script: Option<String>,
    pub letter_spacing: f32,
    pub line_height: f32,
}

/// Add free-form styled text onto a PDF page with full Word-grade options (system TTF fonts,
/// alignment, highlight background, sub/superscript, letter spacing, line height).
#[allow(clippy::too_many_arguments)]
pub fn add_text_annotation_rich(
    input: &Path,
    page_1based: u32,
    text: &str,
    x_norm: f32,
    y_norm: f32,
    font_size: f32,
    font_family: &str,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    color: RgbColor,
    options: &AddTextOptions,
    output: &Path,
) -> Result<()> {
    if text.trim().is_empty() {
        return Err(PdfError::InvalidInput("Text cannot be empty".into()));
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

    let mut embedded_widths: Option<[u16; 256]> = None;
    let (font_name, fam) = if matches!(font_family, "sans" | "serif" | "mono")
        || font_family.is_empty()
    {
        let f = match font_family {
            "serif" => "serif",
            "mono" => "mono",
            _ => "sans",
        };
        let fk =
            crate::edit_in_place::ensure_edit_standard_font(&mut doc, page_id, f, bold, italic)?;
        (fk, f.to_string())
    } else if let Some(emb) =
        crate::fonts::ensure_system_ttf_font(&mut doc, page_id, font_family, bold, italic)?
    {
        embedded_widths = Some(emb.widths_1000);
        (
            emb.font_key,
            crate::fonts::classify_fallback_family(font_family).to_string(),
        )
    } else {
        let fallback_fam = crate::fonts::classify_fallback_family(font_family);
        let fk = crate::edit_in_place::ensure_edit_standard_font(
            &mut doc,
            page_id,
            fallback_fam,
            bold,
            italic,
        )?;
        (fk, fallback_fam.to_string())
    };

    let (page_w, page_h) = displayed_size(&doc, page_id);
    let size = font_size.clamp(4.0, 144.0);
    let eff_size = if matches!(options.script.as_deref(), Some("sub" | "sup")) {
        size * 0.62
    } else {
        size
    };
    let x_pt = x_norm.clamp(0.0, 0.98) * page_w;
    let y_pt = (page_h - (y_norm.clamp(0.0, 0.98) * page_h) - eff_size * 0.90).max(8.0);
    let align = options.align.as_deref().unwrap_or("left");
    let (px, anchor_x1) = match align {
        "center" => (x_pt, x_pt),
        "right" => (0.0, x_pt),
        "justify" => (x_pt, (page_w - 24.0).max(x_pt + 120.0)),
        _ => (x_pt, page_w),
    };

    let mut content = begin_overlay(&doc, page_id)?;
    crate::edit_in_place::append_replacement_text_ops(
        &mut content.operations,
        &crate::edit_in_place::ReplacementRenderParams {
            font_key: &font_name,
            font_family: &fam,
            bold,
            embedded_widths: embedded_widths.as_ref(),
            size,
            px,
            py: y_pt,
            anchor_x1,
            page_bounds_x: (0.0, page_w),
            align,
            angle_deg: 0.0,
            color: color.clamp(),
            highlight_color: options.highlight_color,
            underline,
            strikethrough,
            script: options.script.as_deref().unwrap_or("normal"),
            letter_spacing: options.letter_spacing,
            line_height: if options.line_height > 0.05 {
                options.line_height
            } else {
                1.28
            },
            new_text: text,
        },
    );
    content.operations.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Add free-form styled text onto a PDF page at normalized top-left coordinates (0.0..=1.0).
#[allow(clippy::too_many_arguments)]
pub fn add_text_annotation_styled(
    input: &Path,
    page_1based: u32,
    text: &str,
    x_norm: f32,
    y_norm: f32,
    font_size: f32,
    font_family: &str,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    color: RgbColor,
    output: &Path,
) -> Result<()> {
    add_text_annotation_rich(
        input,
        page_1based,
        text,
        x_norm,
        y_norm,
        font_size,
        font_family,
        bold,
        italic,
        underline,
        strikethrough,
        color,
        &AddTextOptions::default(),
        output,
    )
}

/// Add free-form text directly onto a PDF page at normalized top-left coordinates (0.0..=1.0).
#[allow(clippy::too_many_arguments)]
pub fn add_text_annotation(
    input: &Path,
    page_1based: u32,
    text: &str,
    x_norm: f32,
    y_norm: f32,
    font_size: f32,
    color: RgbColor,
    output: &Path,
) -> Result<()> {
    add_text_annotation_styled(
        input,
        page_1based,
        text,
        x_norm,
        y_norm,
        font_size,
        "sans",
        false,
        false,
        false,
        false,
        color,
        output,
    )
}

/// Add a translucent highlight rectangle over a PDF region (preserves text visibility underneath).
pub fn add_highlight_rect(
    input: &Path,
    page_1based: u32,
    rect: NormalizedRect,
    color: RgbColor,
    output: &Path,
) -> Result<()> {
    let mut doc = Document::load(input)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total,
        });
    };

    let gs_name = ensure_alpha_extgstate(&mut doc, page_id, 0.35)?;
    let (page_w, page_h) = displayed_size(&doc, page_id);
    let w_pt = rect.width.clamp(0.005, 1.0) * page_w;
    let h_pt = rect.height.clamp(0.005, 1.0) * page_h;
    let x_pt = rect.x.clamp(0.0, 1.0) * page_w;
    let y_pt = (page_h - (rect.y.clamp(0.0, 1.0) * page_h) - h_pt).max(0.0);
    let c = color.clamp();

    let mut content = begin_overlay(&doc, page_id)?;
    content.operations.push(Operation::new(
        "gs",
        vec![Object::Name(gs_name.into_bytes())],
    ));
    content.operations.push(Operation::new(
        "rg",
        vec![c.r.into(), c.g.into(), c.b.into()],
    ));
    content.operations.push(Operation::new(
        "re",
        vec![x_pt.into(), y_pt.into(), w_pt.into(), h_pt.into()],
    ));
    content.operations.push(Operation::new("f", vec![]));
    content.operations.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Append a rounded-rectangle vector path centered at `(0, 0)` with half-sizes `(hw, hh)` and corner radius `r`.
fn push_rounded_rect_ops(ops: &mut Vec<Operation>, hw: f32, hh: f32, radius: f32) {
    let r = radius.min(hw * 0.45).min(hh * 0.45).max(0.5);
    let k = r * 0.552_284_7; // Bezier circle approximation constant
    let (x0, x1) = (-hw, hw);
    let (y0, y1) = (-hh, hh);

    ops.push(Operation::new("m", vec![(x0 + r).into(), y0.into()]));
    ops.push(Operation::new("l", vec![(x1 - r).into(), y0.into()]));
    ops.push(Operation::new(
        "c",
        vec![
            (x1 - r + k).into(),
            y0.into(),
            x1.into(),
            (y0 + r - k).into(),
            x1.into(),
            (y0 + r).into(),
        ],
    ));
    ops.push(Operation::new("l", vec![x1.into(), (y1 - r).into()]));
    ops.push(Operation::new(
        "c",
        vec![
            x1.into(),
            (y1 - r + k).into(),
            (x1 - r + k).into(),
            y1.into(),
            (x1 - r).into(),
            y1.into(),
        ],
    ));
    ops.push(Operation::new("l", vec![(x0 + r).into(), y1.into()]));
    ops.push(Operation::new(
        "c",
        vec![
            (x0 + r - k).into(),
            y1.into(),
            x0.into(),
            (y1 - r + k).into(),
            x0.into(),
            (y1 - r).into(),
        ],
    ));
    ops.push(Operation::new("l", vec![x0.into(), (y0 + r).into()]));
    ops.push(Operation::new(
        "c",
        vec![
            x0.into(),
            (y0 + r - k).into(),
            (x0 + r - k).into(),
            y0.into(),
            (x0 + r).into(),
            y0.into(),
        ],
    ));
    ops.push(Operation::new("h", vec![]));
}

/// Append a filled 5-point vector star centered at `(cx, cy)` with outer radius `outer_r`.
fn push_star_ops(ops: &mut Vec<Operation>, cx: f32, cy: f32, outer_r: f32) {
    let inner_r = outer_r * 0.42;
    for i in 0..10 {
        let angle = std::f32::consts::FRAC_PI_2 + (i as f32) * (std::f32::consts::PI / 5.0);
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        let px = cx + r * angle.cos();
        let py = cy + r * angle.sin();
        if i == 0 {
            ops.push(Operation::new("m", vec![px.into(), py.into()]));
        } else {
            ops.push(Operation::new("l", vec![px.into(), py.into()]));
        }
    }
    ops.push(Operation::new("h", vec![]));
    ops.push(Operation::new("f", vec![]));
}

/// Stamp a realistic, hand-tilted double-bordered rubber ink stamp with rounded corners,
/// flanking stars, dynamic footer band, translucent tint, and subtle distressed ink grain.
pub fn add_stamp(
    input: &Path,
    page_1based: u32,
    label: &str,
    rect: NormalizedRect,
    color: RgbColor,
    output: &Path,
) -> Result<()> {
    let clean = label.trim().to_uppercase();
    if clean.is_empty() {
        return Err(PdfError::InvalidInput("Stamp label cannot be empty".into()));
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

    let font_bold = ensure_helvetica_font(&mut doc, page_id, true)?;
    let font_reg = ensure_helvetica_font(&mut doc, page_id, false)?;
    let gs_ink = ensure_alpha_extgstate(&mut doc, page_id, 0.86)?;
    let gs_wash = ensure_alpha_extgstate(&mut doc, page_id, 0.08)?;
    let gs_grain = ensure_alpha_extgstate(&mut doc, page_id, 0.42)?;

    let (page_w, page_h) = displayed_size(&doc, page_id);
    let w_pt = (rect.width.clamp(0.02, 0.95) * page_w).max(24.0);
    let h_pt = (rect.height.clamp(0.012, 0.5) * page_h).max(12.0);
    let x_pt = rect.x.clamp(0.0, 1.0) * page_w;
    let y_pt = (page_h - (rect.y.clamp(0.0, 1.0) * page_h) - h_pt).max(0.0);
    let cx = x_pt + w_pt * 0.5;
    let cy = y_pt + h_pt * 0.5;
    let hw = w_pt * 0.5;
    let hh = h_pt * 0.5;
    let c = color.clamp();

    // Realistic hand-stamped slight counter-clockwise tilt (-6.5 degrees)
    let angle = (-6.5_f32).to_radians();
    let cos_a = angle.cos();
    let sin_a = angle.sin();

    let show_band = h_pt >= 30.0;
    let outer_w = (h_pt * 0.055).clamp(0.9, 3.0);
    let inner_w = (h_pt * 0.018).clamp(0.45, 0.95);
    let outer_r = (h_pt * 0.14).clamp(1.8, 7.5);
    let inner_r = (outer_r * 0.6).clamp(1.0, 4.5);
    let inset = (h_pt * 0.10).clamp(1.8, 5.0);

    // Auto-fit main label inside the inner frame with generous horizontal breathing room
    let inner_hw = (hw - inset).max(6.0);
    let inner_hh = (hh - inset).max(4.0);
    let max_text_w = inner_hw * 1.58;
    let char_count = clean.chars().count().max(1) as f32;
    let max_font_by_w = max_text_w / (char_count * 0.68);
    let font_size = (h_pt * 0.44).min(max_font_by_w).clamp(5.0, 36.0);
    let est_text_w = char_count * font_size * 0.64;
    let text_x = -est_text_w * 0.5;
    let text_y = if show_band {
        -font_size * 0.14
    } else {
        -font_size * 0.34
    };

    let sub_text = "OFFICIAL STAMP  -  PAPERBAT";
    let sub_size = (h_pt * 0.145).clamp(5.5, 8.5);
    let est_sub_w = sub_text.len() as f32 * sub_size * 0.56;
    let sub_x = -est_sub_w * 0.5;
    let sub_y = -inner_hh + sub_size * 0.72;
    let rule_y = sub_y + sub_size * 1.15;
    let top_rule_y = inner_hh - sub_size * 0.95;

    let mut content = begin_overlay(&doc, page_id)?;
    let ops = &mut content.operations;

    // Transform into stamp local coordinates (origin at center, rotated -6.5 deg)
    ops.push(Operation::new(
        "cm",
        vec![
            cos_a.into(),
            sin_a.into(),
            (-sin_a).into(),
            cos_a.into(),
            cx.into(),
            cy.into(),
        ],
    ));

    // 1. Subtle tinted rubber-ink wash fill
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "gs",
        vec![Object::Name(gs_wash.into_bytes())],
    ));
    ops.push(Operation::new(
        "rg",
        vec![c.r.into(), c.g.into(), c.b.into()],
    ));
    push_rounded_rect_ops(ops, hw, hh, outer_r);
    ops.push(Operation::new("f", vec![]));
    ops.push(Operation::new("Q", vec![]));

    // 2. Main translucent rubber ink layer
    ops.push(Operation::new(
        "gs",
        vec![Object::Name(gs_ink.into_bytes())],
    ));
    ops.push(Operation::new(
        "RG",
        vec![c.r.into(), c.g.into(), c.b.into()],
    ));
    ops.push(Operation::new(
        "rg",
        vec![c.r.into(), c.g.into(), c.b.into()],
    ));

    // Outer heavy rounded border (scaled with stamp height)
    ops.push(Operation::new("w", vec![outer_w.into()]));
    push_rounded_rect_ops(ops, hw, hh, outer_r);
    ops.push(Operation::new("S", vec![]));

    // Inner crisp pinstripe rounded border (scaled with stamp height)
    ops.push(Operation::new("w", vec![inner_w.into()]));
    push_rounded_rect_ops(ops, inner_hw, inner_hh, inner_r);
    ops.push(Operation::new("S", vec![]));

    if show_band {
        // Top & bottom thin divider rules inside the stamp
        ops.push(Operation::new("w", vec![0.65.into()]));
        let rule_hw = (inner_hw - 6.0).max(10.0);
        ops.push(Operation::new("m", vec![(-rule_hw).into(), rule_y.into()]));
        ops.push(Operation::new("l", vec![rule_hw.into(), rule_y.into()]));
        ops.push(Operation::new(
            "m",
            vec![(-rule_hw).into(), top_rule_y.into()],
        ));
        ops.push(Operation::new("l", vec![rule_hw.into(), top_rule_y.into()]));
        ops.push(Operation::new("S", vec![]));

        // Flanking 5-point stars on left & right if there is horizontal room
        let star_r = (font_size * 0.22).clamp(2.4, 4.8);
        let star_x = (est_text_w * 0.5 + star_r * 2.2).min(inner_hw - star_r * 2.0);
        if star_x > est_text_w * 0.5 + star_r * 1.2 {
            let star_y = text_y + font_size * 0.34;
            push_star_ops(ops, -star_x, star_y, star_r);
            push_star_ops(ops, star_x, star_y, star_r);
        }
    }

    // 3. Bold uppercase main stamp label
    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "Tf",
        vec![
            Object::Name(font_bold.as_bytes().to_vec()),
            font_size.into(),
        ],
    ));
    ops.push(Operation::new("Tc", vec![0.5.into()]));
    ops.push(Operation::new("Td", vec![text_x.into(), text_y.into()]));
    ops.push(Operation::new("Tj", vec![winansi(clean)]));
    ops.push(Operation::new("ET", vec![]));

    if show_band {
        // 4. Lower band subtitle
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new(
            "Tf",
            vec![Object::Name(font_reg.as_bytes().to_vec()), sub_size.into()],
        ));
        ops.push(Operation::new("Tc", vec![0.6.into()]));
        ops.push(Operation::new("Td", vec![sub_x.into(), sub_y.into()]));
        ops.push(Operation::new("Tj", vec![winansi(sub_text)]));
        ops.push(Operation::new("ET", vec![]));
    }

    // 5. Subtle organic rubber-ink distressed micro-flecks (deterministic LCG, zero external deps)
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "gs",
        vec![Object::Name(gs_grain.into_bytes())],
    ));
    ops.push(Operation::new(
        "rg",
        vec![1.0.into(), 1.0.into(), 1.0.into()],
    ));
    let mut seed: u32 = 0x5A17_9C3D;
    for _ in 0..42 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let fx = ((seed >> 16) as f32 / 65535.0) * 2.0 - 1.0;
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let fy = ((seed >> 16) as f32 / 65535.0) * 2.0 - 1.0;
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let fw = 0.7 + ((seed >> 24) as f32 / 255.0) * 1.9;
        let fh = 0.5 + ((seed & 0xFF) as f32 / 255.0) * 1.1;
        ops.push(Operation::new(
            "re",
            vec![(fx * hw).into(), (fy * hh).into(), fw.into(), fh.into()],
        ));
    }
    ops.push(Operation::new("f", vec![]));
    ops.push(Operation::new("Q", vec![]));

    ops.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Stamp a centered diagonal watermark across every page of a PDF.
pub fn add_watermark(
    input: &Path,
    text: &str,
    opacity: f32,
    font_size: f32,
    output: &Path,
) -> Result<u32> {
    let clean = text.trim();
    if clean.is_empty() {
        return Err(PdfError::InvalidInput(
            "Watermark text cannot be empty".into(),
        ));
    }
    let mut doc = Document::load(input)?;
    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let count = page_ids.len() as u32;
    let size = font_size.clamp(18.0, 120.0);
    let alpha = opacity.clamp(0.05, 0.8);

    // 45-degree rotation matrix components
    let cos45 = std::f32::consts::FRAC_1_SQRT_2;
    let sin45 = std::f32::consts::FRAC_1_SQRT_2;

    for page_id in page_ids {
        let font_name = ensure_helvetica_font(&mut doc, page_id, true)?;
        let gs_name = ensure_alpha_extgstate(&mut doc, page_id, alpha)?;
        let (page_w, page_h) = displayed_size(&doc, page_id);

        // Auto-fit long watermark text cleanly along the page diagonal without clipping.
        let diag = page_w.hypot(page_h).max(1.0);
        let char_count = clean.chars().count().max(1) as f32;
        let max_fit_size = (diag * 0.72) / (char_count * 0.56);
        let eff_size = size.min(max_fit_size).clamp(14.0, 120.0);

        let approx_w = char_count * eff_size * 0.55;
        let approx_cap_h = eff_size * 0.72;
        // Rotate both text width and half cap height so the watermark centers on both diagonal axes.
        let cx = page_w * 0.5 - (approx_w * cos45 - approx_cap_h * sin45) * 0.5;
        let cy = page_h * 0.5 - (approx_w * sin45 + approx_cap_h * cos45) * 0.5;

        let mut content = begin_overlay(&doc, page_id)?;
        content.operations.push(Operation::new(
            "gs",
            vec![Object::Name(gs_name.into_bytes())],
        ));
        content.operations.push(Operation::new("BT", vec![]));
        content.operations.push(Operation::new(
            "rg",
            vec![0.45.into(), 0.45.into(), 0.5.into()],
        ));
        content.operations.push(Operation::new(
            "Tf",
            vec![Object::Name(font_name.as_bytes().to_vec()), eff_size.into()],
        ));
        content.operations.push(Operation::new(
            "Tm",
            vec![
                cos45.into(),
                sin45.into(),
                (-sin45).into(),
                cos45.into(),
                cx.into(),
                cy.into(),
            ],
        ));
        content
            .operations
            .push(Operation::new("Tj", vec![winansi(clean)]));
        content.operations.push(Operation::new("ET", vec![]));
        content.operations.push(Operation::new("Q", vec![]));

        doc.change_page_content(page_id, content.encode()?)?;
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(count)
}
