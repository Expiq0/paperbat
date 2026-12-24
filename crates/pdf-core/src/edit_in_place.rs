use crate::{PdfError, Result, RgbColor};
use image::{ColorType, codecs::jpeg::JpegEncoder};
use lopdf::{
    Document, Object, ObjectId, Stream,
    content::{Content, Operation},
    dictionary,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditableTextBlock {
    /// Primary operation index (first `Tj` / `TJ` / `'` / `"` in this merged line block)
    pub op_index: usize,
    /// All content-stream operation indices belonging to this merged line block
    #[serde(default)]
    pub op_indices: Vec<usize>,
    /// Decoded human-readable text currently in the PDF
    pub text: String,
    /// Normalized top-left coordinates (0.0..=1.0) for direct overlay on rendered page
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Raw PDF points (bottom-left origin) for exact in-place rewriting
    pub pdf_x: f32,
    pub pdf_y: f32,
    pub font_name: String,
    pub font_size: f32,
    /// Detected font family ("serif", "sans", "mono") for accurate overlay & in-place rewriting
    #[serde(default)]
    pub font_family: String,
    #[serde(default)]
    pub is_bold: bool,
    #[serde(default)]
    pub is_italic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditableImageBlock {
    /// Operation index of the `Do` operator in the page content stream
    pub op_index: usize,
    pub xobject_name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageEditableContent {
    pub page_number: u32,
    pub page_width_pt: f32,
    pub page_height_pt: f32,
    pub text_blocks: Vec<EditableTextBlock>,
    pub image_blocks: Vec<EditableImageBlock>,
}

pub(crate) fn num_from_obj(o: &Object) -> Option<f32> {
    match o {
        Object::Real(f) => Some(*f as f32),
        Object::Integer(i) => Some(*i as f32),
        _ => None,
    }
}

pub(crate) fn resolve_obj<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Object> {
    match obj {
        Object::Reference(r) => doc.get_object(*r).ok(),
        other => Some(other),
    }
}

fn read_inherited_box(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let mut current = Some(page_id);
    for _ in 0..16 {
        let id = current?;
        let Ok(Object::Dictionary(dict)) = doc.get_object(id) else {
            break;
        };
        if let Ok(entry) = dict.get(key)
            && let Some(Object::Array(arr)) = resolve_obj(doc, entry)
            && arr.len() == 4
        {
            let nums: Vec<f32> = arr.iter().filter_map(num_from_obj).collect();
            if nums.len() == 4 {
                let x0 = nums[0].min(nums[2]);
                let y0 = nums[1].min(nums[3]);
                let x1 = nums[0].max(nums[2]);
                let y1 = nums[1].max(nums[3]);
                return Some([x0, y0, x1, y1]);
            }
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    None
}

pub(crate) fn page_visible_box(doc: &Document, page_id: ObjectId) -> [f32; 4] {
    let media = read_inherited_box(doc, page_id, b"MediaBox").unwrap_or([0.0, 0.0, 595.0, 842.0]);
    if let Some(crop) = read_inherited_box(doc, page_id, b"CropBox") {
        let x0 = media[0].max(crop[0]);
        let y0 = media[1].max(crop[1]);
        let x1 = media[2].min(crop[2]);
        let y1 = media[3].min(crop[3]);
        if x1 > x0 + 1.0 && y1 > y0 + 1.0 {
            return [x0, y0, x1, y1];
        }
    }
    media
}

pub(crate) fn page_rotation(doc: &Document, page_id: ObjectId) -> i32 {
    let mut current = Some(page_id);
    for _ in 0..16 {
        let Some(id) = current else { break };
        let Ok(Object::Dictionary(dict)) = doc.get_object(id) else {
            break;
        };
        if let Ok(rot_obj) = dict.get(b"Rotate")
            && let Some(r) = resolve_obj(doc, rot_obj).and_then(num_from_obj)
        {
            return ((r.round() as i32) % 360 + 360) % 360;
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    0
}

fn pdf_rect_to_norm(
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    vb: [f32; 4],
    rotation: i32,
) -> (f32, f32, f32, f32) {
    let w = (vb[2] - vb[0]).abs().max(1.0);
    let h = (vb[3] - vb[1]).abs().max(1.0);
    let u0 = ((min_x - vb[0]) / w).clamp(0.0, 1.0);
    let u1 = ((max_x - vb[0]) / w).clamp(0.0, 1.0);
    let v0 = ((min_y - vb[1]) / h).clamp(0.0, 1.0);
    let v1 = ((max_y - vb[1]) / h).clamp(0.0, 1.0);

    let (nx0, ny0, nx1, ny1) = match rotation {
        90 => (v0, u0, v1, u1),
        180 => (1.0 - u1, v0, 1.0 - u0, v1),
        270 => (1.0 - v1, 1.0 - u1, 1.0 - v0, 1.0 - u0),
        _ => (u0, 1.0 - v1, u1, 1.0 - v0),
    };

    let nx = nx0.min(nx1).clamp(0.0, 0.995);
    let ny = ny0.min(ny1).clamp(0.0, 0.995);
    let nw = (nx1 - nx0).abs().clamp(0.002, 1.0 - nx);
    let nh = (ny1 - ny0).abs().clamp(0.004, 1.0 - ny);
    (nx, ny, nw, nh)
}

/// Inverse of [`pdf_rect_to_norm`]: normalized rectangle on the displayed page to user space.
pub(crate) fn norm_rect_to_pdf(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    vb: [f32; 4],
    rotation: i32,
) -> [f32; 4] {
    let (x1, y1) = (x + width, y + height);
    let (u0, v0, u1, v1) = match rotation {
        90 => (y, x, y1, x1),
        180 => (1.0 - x1, y, 1.0 - x, y1),
        270 => (1.0 - y1, 1.0 - x1, 1.0 - y, 1.0 - x),
        _ => (x, 1.0 - y1, x1, 1.0 - y),
    };
    let (w, h) = (vb[2] - vb[0], vb[3] - vb[1]);
    [
        vb[0] + u0 * w,
        vb[1] + v0 * h,
        vb[0] + u1 * w,
        vb[1] + v1 * h,
    ]
}

/// Copy of the resources in effect for a page: the nearest `/Resources`, own or inherited.
pub(crate) fn page_resources(doc: &Document, page_id: ObjectId) -> lopdf::Dictionary {
    let mut current = Some(page_id);
    for _ in 0..64 {
        let Some(Ok(dict)) = current.map(|id| doc.get_dictionary(id)) else {
            break;
        };
        if let Ok(entry) = dict.get(b"Resources")
            && let Some(Ok(resources)) = resolve_obj(doc, entry).map(Object::as_dict)
        {
            return resources.clone();
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    lopdf::Dictionary::new()
}

/// 2D affine matrix `[a, b, c, d, e, f]` matching PDF CTM / Text Matrix conventions.
pub(crate) fn mat_mul(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
    [
        m1[0] * m2[0] + m1[2] * m2[1],
        m1[1] * m2[0] + m1[3] * m2[1],
        m1[0] * m2[2] + m1[2] * m2[3],
        m1[1] * m2[2] + m1[3] * m2[3],
        m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
        m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
    ]
}

pub(crate) fn mat_point(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Strip a 6-uppercase-letter PDF font subset prefix like `ABCDEE+TimesNewRomanPSMT`.
fn clean_base_font_name(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if bytes.len() > 7 && bytes[6] == b'+' && bytes[..6].iter().all(|b| b.is_ascii_uppercase()) {
        raw[7..].to_string()
    } else {
        raw.to_string()
    }
}

fn classify_font_style(name: &str) -> (&'static str, bool, bool) {
    let lower = name.to_ascii_lowercase();
    let is_bold = lower.contains("bold")
        || lower.contains("black")
        || lower.contains("heavy")
        || lower.contains("demi")
        || lower.contains("semibold")
        || lower.contains("medi")
        || lower.ends_with("-b")
        || lower.ends_with(",bold");
    let is_italic = lower.contains("italic")
        || lower.contains("oblique")
        || lower.contains("slant")
        || lower.ends_with("-i");
    let family = if lower.contains("courier")
        || lower.contains("mono")
        || lower.contains("consolas")
        || lower.contains("menlo")
        || lower.contains("code")
    {
        "mono"
    } else if lower.contains("times")
        || lower.contains("serif")
        || lower.contains("georgia")
        || lower.contains("cambria")
        || lower.contains("garamond")
        || lower.contains("palatino")
        || lower.contains("minion")
        || lower.contains("baskerville")
        || lower.contains("century")
        || lower.contains("book")
        || lower.contains("cmr")
    {
        "serif"
    } else {
        "sans"
    };
    (family, is_bold, is_italic)
}

/// Realistic proportional character widths (in 1/1000 em) used only when a PDF font omits
/// both `/Widths` and Type0 `/W` (e.g. unembedded Standard-14 fonts).
fn fallback_char_width_em(ch: char, family: &str, is_bold: bool) -> f32 {
    if family == "mono" {
        return 600.0;
    }
    let serif = family == "serif";
    let base = match ch {
        ' ' => {
            if serif {
                250.0
            } else {
                278.0
            }
        }
        '!' | '.' | ',' | ':' | ';' | '|' | '\'' | '`' => 278.0,
        'i' | 'l' | 'I' => {
            if serif {
                278.0
            } else {
                222.0
            }
        }
        'j' | 'f' | 't' | '(' | ')' | '[' | ']' | '/' | '\\' => 333.0,
        'r' | '-' | '"' => 350.0,
        's' | 'z' | 'c' | 'a' | 'e' | 'x' | 'v' | 'k' => {
            if serif {
                456.0
            } else {
                520.0
            }
        }
        'b' | 'd' | 'g' | 'h' | 'n' | 'o' | 'p' | 'q' | 'u' | 'y' => {
            if serif {
                500.0
            } else {
                556.0
            }
        }
        '0'..='9' => {
            if serif {
                500.0
            } else {
                556.0
            }
        }
        'w' => 722.0,
        'm' => {
            if serif {
                778.0
            } else {
                833.0
            }
        }
        'J' => {
            if serif {
                389.0
            } else {
                500.0
            }
        }
        'F' | 'L' | 'P' | 'S' | 'T' | 'E' | 'Z' => {
            if serif {
                611.0
            } else {
                667.0
            }
        }
        'A' | 'B' | 'C' | 'D' | 'G' | 'H' | 'K' | 'N' | 'O' | 'Q' | 'R' | 'U' | 'V' | 'X' | 'Y' => {
            if serif {
                722.0
            } else {
                700.0
            }
        }
        'M' => {
            if serif {
                889.0
            } else {
                833.0
            }
        }
        'W' => 944.0,
        '—' => 1000.0,
        '–' => 500.0,
        _ if ch.is_ascii_uppercase() => 680.0,
        _ if ch.is_ascii_lowercase() => {
            if serif {
                480.0
            } else {
                530.0
            }
        }
        _ if ch.is_whitespace() => 260.0,
        _ => 560.0,
    };
    if is_bold { base * 1.04 } else { base }
}

#[derive(Debug, Clone)]
pub(crate) struct FontMetrics {
    base_name: String,
    family: String,
    is_bold: bool,
    is_italic: bool,
    is_composite_2byte: bool,
    first_char: u16,
    simple_widths: Vec<f32>,
    cid_widths: HashMap<u16, f32>,
    cid_ranges: Vec<(u16, u16, f32)>,
    default_width: Option<f32>,
    width_scale: f32,
    pub(crate) ascent_em: f32,
    pub(crate) descent_em: f32,
    /// Vertical writing mode (`Identity-V` and similar CMaps)
    pub(crate) is_vertical: bool,
}

impl Default for FontMetrics {
    fn default() -> Self {
        Self {
            base_name: "Helvetica".to_string(),
            family: "sans".to_string(),
            is_bold: false,
            is_italic: false,
            is_composite_2byte: false,
            first_char: 0,
            simple_widths: Vec::new(),
            cid_widths: HashMap::new(),
            cid_ranges: Vec::new(),
            default_width: None,
            width_scale: 1.0,
            ascent_em: 0.88,
            descent_em: 0.22,
            is_vertical: false,
        }
    }
}

impl FontMetrics {
    pub(crate) fn from_dict(
        doc: &Document,
        font_dict: &lopdf::Dictionary,
        fallback_key: &str,
    ) -> Self {
        let mut metrics = Self {
            base_name: fallback_key.to_string(),
            ..Default::default()
        };

        let subtype = font_dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| resolve_obj(doc, o))
            .and_then(|o| o.as_name().ok())
            .unwrap_or(b"");

        if let Ok(bf_obj) = font_dict.get(b"BaseFont")
            && let Some(Ok(bf)) = resolve_obj(doc, bf_obj).map(Object::as_name)
        {
            metrics.base_name = clean_base_font_name(&String::from_utf8_lossy(bf));
        }

        // Read optional FontDescriptor on the top-level font dictionary
        metrics.apply_descriptor(doc, font_dict);

        if subtype == b"Type0" {
            let enc_name = font_dict
                .get(b"Encoding")
                .ok()
                .and_then(|o| resolve_obj(doc, o))
                .and_then(|o| o.as_name().ok());
            metrics.is_vertical = enc_name.is_some_and(|n| n.ends_with(b"-V"));
            // Most Type0 fonts (Word, LibreOffice, Google Docs, Chrome) use 2-byte Identity-H CIDs
            metrics.is_composite_2byte =
                !matches!(enc_name, Some(b"WinAnsiEncoding" | b"MacRomanEncoding"));

            if let Ok(desc_entry) = font_dict.get(b"DescendantFonts")
                && let Some(Object::Array(desc_arr)) = resolve_obj(doc, desc_entry)
                && let Some(first_desc) = desc_arr.first()
                && let Some(Object::Dictionary(cid_dict)) = resolve_obj(doc, first_desc)
            {
                if let Ok(bf_obj) = cid_dict.get(b"BaseFont")
                    && let Some(Ok(bf)) = resolve_obj(doc, bf_obj).map(Object::as_name)
                {
                    let cleaned = clean_base_font_name(&String::from_utf8_lossy(bf));
                    if !cleaned.is_empty() {
                        metrics.base_name = cleaned;
                    }
                }
                metrics.apply_descriptor(doc, cid_dict);

                if let Ok(dw_obj) = cid_dict.get(b"DW")
                    && let Some(dw) = resolve_obj(doc, dw_obj).and_then(num_from_obj)
                    && dw > 0.0
                {
                    metrics.default_width = Some(dw);
                }

                if let Ok(w_entry) = cid_dict.get(b"W")
                    && let Some(Object::Array(w_arr)) = resolve_obj(doc, w_entry)
                {
                    let mut i = 0usize;
                    while i + 1 < w_arr.len() {
                        let Some(c1_f) = resolve_obj(doc, &w_arr[i]).and_then(num_from_obj) else {
                            i += 1;
                            continue;
                        };
                        let c1 = c1_f.clamp(0.0, 65535.0) as u16;
                        match resolve_obj(doc, &w_arr[i + 1]) {
                            Some(Object::Array(widths_arr)) => {
                                for (off, w_obj) in widths_arr.iter().enumerate() {
                                    if let Some(w) = resolve_obj(doc, w_obj).and_then(num_from_obj)
                                        && let Some(cid) = c1.checked_add(off as u16)
                                    {
                                        metrics.cid_widths.insert(cid, w);
                                    }
                                }
                                i += 2;
                            }
                            Some(other) => {
                                if i + 2 < w_arr.len()
                                    && let Some(c2_f) = num_from_obj(other)
                                    && let Some(w) =
                                        resolve_obj(doc, &w_arr[i + 2]).and_then(num_from_obj)
                                {
                                    let c2 = c2_f.clamp(0.0, 65535.0) as u16;
                                    metrics.cid_ranges.push((c1.min(c2), c1.max(c2), w));
                                }
                                i += 3;
                            }
                            None => {
                                i += 2;
                            }
                        }
                    }
                }
            }
        } else {
            if subtype == b"Type3"
                && let Ok(fm_entry) = font_dict.get(b"FontMatrix")
                && let Some(Object::Array(arr)) = resolve_obj(doc, fm_entry)
                && let Some(sx) = arr.first().and_then(num_from_obj)
                && sx.abs() > 1e-6
            {
                metrics.width_scale = sx.abs() * 1000.0;
            }

            if let Ok(fc_obj) = font_dict.get(b"FirstChar")
                && let Some(fc) = resolve_obj(doc, fc_obj).and_then(num_from_obj)
            {
                metrics.first_char = fc.clamp(0.0, 255.0) as u16;
            }
            if let Ok(w_entry) = font_dict.get(b"Widths")
                && let Some(Object::Array(w_arr)) = resolve_obj(doc, w_entry)
            {
                metrics.simple_widths = w_arr
                    .iter()
                    .map(|o| resolve_obj(doc, o).and_then(num_from_obj).unwrap_or(500.0))
                    .collect();
            }
        }

        let (family, is_bold, is_italic) = classify_font_style(&metrics.base_name);
        metrics.family = family.to_string();
        metrics.is_bold = is_bold;
        metrics.is_italic = is_italic;
        metrics
    }

    fn apply_descriptor(&mut self, doc: &Document, dict: &lopdf::Dictionary) {
        let Ok(fd_entry) = dict.get(b"FontDescriptor") else {
            return;
        };
        let Some(Object::Dictionary(fd)) = resolve_obj(doc, fd_entry) else {
            return;
        };
        if let Ok(fn_obj) = fd.get(b"FontName")
            && let Some(Ok(name)) = resolve_obj(doc, fn_obj).map(Object::as_name)
        {
            let cleaned = clean_base_font_name(&String::from_utf8_lossy(name));
            if !cleaned.is_empty() && self.base_name.len() <= 4 {
                self.base_name = cleaned;
            }
        }
        if let Ok(asc_obj) = fd.get(b"Ascent")
            && let Some(asc) = resolve_obj(doc, asc_obj).and_then(num_from_obj)
            && asc > 100.0
        {
            self.ascent_em = (asc / 1000.0).clamp(0.72, 1.05);
        }
        if let Ok(desc_obj) = fd.get(b"Descent")
            && let Some(desc) = resolve_obj(doc, desc_obj).and_then(num_from_obj)
            && desc.abs() > 20.0
        {
            self.descent_em = (desc.abs() / 1000.0).clamp(0.14, 0.35);
        }
        if let Ok(mw_obj) = fd.get(b"MissingWidth")
            && let Some(mw) = resolve_obj(doc, mw_obj).and_then(num_from_obj)
            && mw > 0.0
            && self.default_width.is_none()
        {
            self.default_width = Some(mw);
        }
    }

    fn lookup_cid_width(&self, cid: u16, decoded_ch: char) -> Option<f32> {
        if let Some(&w) = self.cid_widths.get(&cid) {
            return Some(w);
        }
        for &(start, end, w) in &self.cid_ranges {
            if cid >= start && cid <= end {
                return Some(w);
            }
        }
        // Only fall back to /DW if it is realistic for this character (avoid applying CJK 1000-em /DW to ASCII)
        self.default_width
            .filter(|&dw| !decoded_ch.is_ascii() || dw < 950.0)
    }

    fn lookup_simple_width(&self, byte: u8) -> Option<f32> {
        let code = byte as u16;
        if code >= self.first_char {
            let idx = (code - self.first_char) as usize;
            if let Some(&w) = self.simple_widths.get(idx) {
                return Some(w);
            }
        }
        self.default_width
    }

    /// Measure the exact text-space horizontal advance of a PDF string operand.
    fn measure_bytes_advance(
        &self,
        bytes: &[u8],
        decoded: &str,
        font_size: f32,
        tc: f32,
        tw: f32,
        tz_factor: f32,
    ) -> f32 {
        if bytes.is_empty() {
            return 0.0;
        }
        let mut advance = 0.0_f32;
        if self.is_composite_2byte
            && bytes.len() >= 2
            && bytes.len().is_multiple_of(2)
            && (!self.cid_widths.is_empty() || !self.cid_ranges.is_empty())
        {
            let mut decoded_chars = decoded.chars();
            for pair in bytes.as_chunks::<2>().0 {
                let cid = u16::from_be_bytes([pair[0], pair[1]]);
                let ch = decoded_chars.next().unwrap_or('a');
                let w = self
                    .lookup_cid_width(cid, ch)
                    .unwrap_or_else(|| fallback_char_width_em(ch, &self.family, self.is_bold));
                advance += ((w * self.width_scale / 1000.0) * font_size + tc) * tz_factor;
            }
            return advance;
        }

        if !self.is_composite_2byte && !self.simple_widths.is_empty() {
            let mut decoded_chars = decoded.chars();
            for &b in bytes {
                let ch = decoded_chars.next().unwrap_or(b as char);
                let w = self
                    .lookup_simple_width(b)
                    .unwrap_or_else(|| fallback_char_width_em(ch, &self.family, self.is_bold));
                let space_add = if b == b' ' { tw } else { 0.0 };
                advance +=
                    ((w * self.width_scale / 1000.0) * font_size + tc + space_add) * tz_factor;
            }
            return advance;
        }

        // Standard-14 / unembedded font fallback using realistic proportional per-character widths
        for ch in decoded.chars() {
            let w = fallback_char_width_em(ch, &self.family, self.is_bold);
            let space_add = if ch == ' ' { tw } else { 0.0 };
            advance += ((w / 1000.0) * font_size + tc + space_add) * tz_factor;
        }
        advance
    }
}

fn decode_bytes_with_enc(bytes: &[u8], encoding: Option<&lopdf::Encoding<'_>>) -> String {
    if let Some(enc) = encoding
        && let Ok(s) = Document::decode_text(enc, bytes)
    {
        return s;
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) struct MeasuredTextOp {
    /// Full decoded text (with internal spaces, outer whitespace trimmed)
    text: String,
    /// Whether the raw decoded PDF string began or ended with explicit whitespace
    has_leading_space: bool,
    has_trailing_space: bool,
    /// Horizontal advance in text space before the first visible non-whitespace glyph
    vis_start_adv: f32,
    /// Horizontal advance in text space right after the last visible non-whitespace glyph
    vis_end_adv: f32,
    /// Full horizontal advance in text space (to advance `tm` for any subsequent `Tj`/`TJ`)
    pub(crate) total_adv: f32,
}

pub(crate) fn measure_and_decode_text_op(
    op: &Operation,
    encoding: Option<&lopdf::Encoding<'_>>,
    metrics: &FontMetrics,
    font_size: f32,
    tc: f32,
    tw: f32,
    tz_factor: f32,
) -> MeasuredTextOp {
    struct MeasureAcc {
        out: String,
        cursor: f32,
        vis_start: Option<f32>,
        vis_end: f32,
    }

    let mut acc = MeasureAcc {
        out: String::new(),
        cursor: 0.0,
        vis_start: None,
        vis_end: 0.0,
    };

    let process_string = |acc: &mut MeasureAcc, bytes: &[u8]| {
        let decoded = decode_bytes_with_enc(bytes, encoding);
        let seg_adv = metrics.measure_bytes_advance(bytes, &decoded, font_size, tc, tw, tz_factor);
        let trimmed_start = decoded.trim_start();
        let trimmed_both = decoded.trim();
        if !trimmed_both.is_empty() {
            let lead_ws = &decoded[..decoded.len() - trimmed_start.len()];
            let trail_ws = &trimmed_start[trimmed_both.len()..];
            let lead_w = if lead_ws.is_empty() {
                0.0
            } else {
                let frac = lead_ws.chars().count() as f32 / decoded.chars().count().max(1) as f32;
                let est_lead = lead_ws
                    .chars()
                    .map(|c| {
                        (fallback_char_width_em(c, &metrics.family, metrics.is_bold) / 1000.0
                            * font_size
                            + tc
                            + if c == ' ' { tw } else { 0.0 })
                            * tz_factor
                    })
                    .sum::<f32>();
                est_lead.min(seg_adv * frac * 1.25)
            };
            let trail_w = if trail_ws.is_empty() {
                0.0
            } else {
                let frac = trail_ws.chars().count() as f32 / decoded.chars().count().max(1) as f32;
                let est_trail = trail_ws
                    .chars()
                    .map(|c| {
                        (fallback_char_width_em(c, &metrics.family, metrics.is_bold) / 1000.0
                            * font_size
                            + tc
                            + if c == ' ' { tw } else { 0.0 })
                            * tz_factor
                    })
                    .sum::<f32>();
                est_trail.min(seg_adv * frac * 1.25)
            };

            if acc.vis_start.is_none() {
                acc.vis_start = Some(acc.cursor + lead_w);
            }
            acc.vis_end = (acc.cursor + seg_adv - trail_w).max(acc.vis_start.unwrap_or(acc.cursor));
        }
        acc.out.push_str(&decoded);
        acc.cursor += seg_adv;
    };

    match op.operator.as_str() {
        "Tj" | "'" => {
            if let Some(Object::String(bytes, _)) = op.operands.first() {
                process_string(&mut acc, bytes);
            }
        }
        "\"" => {
            if let Some(Object::String(bytes, _)) = op.operands.get(2) {
                process_string(&mut acc, bytes);
            }
        }
        "TJ" => {
            if let Some(Object::Array(arr)) = op.operands.first() {
                for item in arr {
                    match item {
                        Object::String(bytes, _) => process_string(&mut acc, bytes),
                        Object::Integer(n) => {
                            let n_f = *n as f32;
                            if n_f < -160.0
                                && !acc.out.is_empty()
                                && !acc.out.ends_with(char::is_whitespace)
                            {
                                acc.out.push(' ');
                            }
                            acc.cursor += (-n_f / 1000.0) * font_size * tz_factor;
                        }
                        Object::Real(n) => {
                            let n_f = *n as f32;
                            if n_f < -160.0
                                && !acc.out.is_empty()
                                && !acc.out.ends_with(char::is_whitespace)
                            {
                                acc.out.push(' ');
                            }
                            acc.cursor += (-n_f / 1000.0) * font_size * tz_factor;
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }

    let has_leading_space = acc.out.starts_with(char::is_whitespace);
    let has_trailing_space = acc.out.ends_with(char::is_whitespace);
    let trimmed = acc.out.trim().to_string();
    let vs = acc.vis_start.unwrap_or(0.0);
    let ve = acc.vis_end.max(vs);
    MeasuredTextOp {
        text: trimmed,
        has_leading_space,
        has_trailing_space,
        vis_start_adv: vs,
        vis_end_adv: ve,
        total_adv: acc.cursor,
    }
}

#[derive(Debug, Clone)]
struct GraphicsState {
    ctm: [f32; 6],
    tc: f32,
    tw: f32,
    tz: f32,
    ts: f32,
    leading: f32,
    font_key: Vec<u8>,
    font_size: f32,
    fill_color: RgbColor,
}

impl Default for GraphicsState {
    fn default() -> Self {
        Self {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            tc: 0.0,
            tw: 0.0,
            tz: 100.0,
            ts: 0.0,
            leading: 14.0,
            font_key: Vec::new(),
            font_size: 12.0,
            fill_color: RgbColor {
                r: 0.08,
                g: 0.08,
                b: 0.10,
            },
        }
    }
}

#[derive(Debug, Clone)]
struct RawTextRun {
    op_index: usize,
    text: String,
    has_leading_space: bool,
    has_trailing_space: bool,
    x0: f32,
    x1: f32,
    y_baseline: f32,
    ascent: f32,
    descent: f32,
    eff_size: f32,
    angle_deg: f32,
    font_name: String,
    font_family: String,
    is_bold: bool,
    is_italic: bool,
    color: RgbColor,
}

#[derive(Debug, Clone)]
struct MergedLineBlock {
    op_indices: Vec<usize>,
    text: String,
    has_trailing_space: bool,
    x0: f32,
    x1: f32,
    y_baseline: f32,
    ascent: f32,
    descent: f32,
    eff_size: f32,
    font_name: String,
    font_family: String,
    is_bold: bool,
    is_italic: bool,
    color: RgbColor,
    dominant_chars: usize,
}

fn inspect_page_internal(
    doc: &Document,
    page_id: ObjectId,
    page_1based: u32,
) -> Result<(PageEditableContent, Vec<MergedLineBlock>)> {
    let vb = page_visible_box(doc, page_id);
    let rotation = page_rotation(doc, page_id);
    let raw_w = (vb[2] - vb[0]).abs().max(1.0);
    let raw_h = (vb[3] - vb[1]).abs().max(1.0);
    let (page_w, page_h) = if rotation == 90 || rotation == 270 {
        (raw_h, raw_w)
    } else {
        (raw_w, raw_h)
    };

    // Collect page font encodings and exact glyph width tables
    let fonts_map = doc.get_page_fonts(page_id).unwrap_or_default();
    let mut encodings: BTreeMap<Vec<u8>, lopdf::Encoding<'_>> = BTreeMap::new();
    let mut font_metrics_map: BTreeMap<Vec<u8>, FontMetrics> = BTreeMap::new();
    for (name, font_dict) in &fonts_map {
        if let Ok(enc) = font_dict.get_font_encoding(doc) {
            encodings.insert(name.clone(), enc);
        }
        let key_str = String::from_utf8_lossy(name);
        font_metrics_map.insert(
            name.clone(),
            FontMetrics::from_dict(doc, font_dict, &key_str),
        );
    }

    // Collect image XObject names on this page so we distinguish images from Form XObjects
    let mut image_xobjects = std::collections::HashSet::<String>::new();
    if let Ok((res_opt, res_ids)) = doc.get_page_resources(page_id) {
        let mut res_dicts: Vec<&lopdf::Dictionary> = Vec::new();
        if let Some(d) = res_opt {
            res_dicts.push(d);
        }
        for rid in res_ids {
            if let Ok(d) = doc.get_object(rid).and_then(Object::as_dict) {
                res_dicts.push(d);
            }
        }
        for res_dict in res_dicts {
            if let Ok(xobj_entry) = res_dict.get(b"XObject") {
                let resolved_xobj = match xobj_entry {
                    Object::Reference(r) => doc.get_object(*r).ok().and_then(|o| o.as_dict().ok()),
                    Object::Dictionary(d) => Some(d),
                    _ => None,
                };
                if let Some(xdict) = resolved_xobj {
                    for (k, v) in xdict.iter() {
                        let is_img = v
                            .as_reference()
                            .ok()
                            .and_then(|id| doc.get_object(id).ok())
                            .and_then(|o| o.as_stream().ok())
                            .and_then(|s| s.dict.get(b"Subtype").ok())
                            .and_then(|o| o.as_name().ok())
                            .is_some_and(|n| n == b"Image");
                        if is_img {
                            image_xobjects.insert(String::from_utf8_lossy(k).to_string());
                        }
                    }
                }
            }
        }
    }

    let content_bytes = doc.get_page_content(page_id);
    let content = Content::decode(&content_bytes)?;

    let mut gs = GraphicsState::default();
    let mut gs_stack: Vec<GraphicsState> = Vec::new();
    let mut tm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let default_metrics = FontMetrics::default();

    let mut raw_runs: Vec<RawTextRun> = Vec::new();
    let mut image_blocks: Vec<EditableImageBlock> = Vec::new();

    for (idx, op) in content.operations.iter().enumerate() {
        match op.operator.as_str() {
            "q" => gs_stack.push(gs.clone()),
            "Q" => {
                if let Some(prev) = gs_stack.pop() {
                    gs = prev;
                }
            }
            "cm" => {
                if op.operands.len() == 6 {
                    let vals: Vec<f32> = op.operands.iter().filter_map(num_from_obj).collect();
                    if vals.len() == 6 {
                        gs.ctm = mat_mul(
                            gs.ctm,
                            [vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]],
                        );
                    }
                }
            }
            "rg" => {
                if op.operands.len() == 3
                    && let (Some(r), Some(g), Some(b)) = (
                        op.operands.first().and_then(num_from_obj),
                        op.operands.get(1).and_then(num_from_obj),
                        op.operands.get(2).and_then(num_from_obj),
                    )
                {
                    gs.fill_color = RgbColor { r, g, b }.clamp();
                }
            }
            "g" => {
                if let Some(gray) = op.operands.first().and_then(num_from_obj) {
                    gs.fill_color = RgbColor {
                        r: gray,
                        g: gray,
                        b: gray,
                    }
                    .clamp();
                }
            }
            "k" => {
                if op.operands.len() == 4
                    && let (Some(c), Some(m), Some(y), Some(k)) = (
                        op.operands.first().and_then(num_from_obj),
                        op.operands.get(1).and_then(num_from_obj),
                        op.operands.get(2).and_then(num_from_obj),
                        op.operands.get(3).and_then(num_from_obj),
                    )
                {
                    gs.fill_color = RgbColor {
                        r: (1.0 - c) * (1.0 - k),
                        g: (1.0 - m) * (1.0 - k),
                        b: (1.0 - y) * (1.0 - k),
                    }
                    .clamp();
                }
            }
            "BT" => {
                tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                tlm = tm;
            }
            "Tf" => {
                if let Some(Ok(name)) = op.operands.first().map(Object::as_name) {
                    gs.font_key = name.to_vec();
                }
                if let Some(sz) = op.operands.get(1).and_then(num_from_obj) {
                    gs.font_size = sz.abs().max(1.0);
                }
            }
            "Tc" => {
                if let Some(v) = op.operands.first().and_then(num_from_obj) {
                    gs.tc = v;
                }
            }
            "Tw" => {
                if let Some(v) = op.operands.first().and_then(num_from_obj) {
                    gs.tw = v;
                }
            }
            "Tz" => {
                if let Some(v) = op.operands.first().and_then(num_from_obj) {
                    gs.tz = v.clamp(10.0, 500.0);
                }
            }
            "Ts" => {
                if let Some(v) = op.operands.first().and_then(num_from_obj) {
                    gs.ts = v;
                }
            }
            "TL" => {
                if let Some(tl) = op.operands.first().and_then(num_from_obj) {
                    gs.leading = tl;
                }
            }
            "Tm" => {
                if op.operands.len() == 6 {
                    let vals: Vec<f32> = op.operands.iter().filter_map(num_from_obj).collect();
                    if vals.len() == 6 {
                        tm = [vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]];
                        tlm = tm;
                    }
                }
            }
            "Td" | "TD" => {
                if op.operands.len() == 2
                    && let (Some(tx), Some(ty)) = (
                        op.operands.first().and_then(num_from_obj),
                        op.operands.get(1).and_then(num_from_obj),
                    )
                {
                    if op.operator == "TD" {
                        gs.leading = -ty;
                    }
                    let trans = [1.0, 0.0, 0.0, 1.0, tx, ty];
                    tlm = mat_mul(tlm, trans);
                    tm = tlm;
                }
            }
            "T*" => {
                let trans = [1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading];
                tlm = mat_mul(tlm, trans);
                tm = tlm;
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if op.operator == "\"" {
                    if let Some(aw) = op.operands.first().and_then(num_from_obj) {
                        gs.tw = aw;
                    }
                    if let Some(ac) = op.operands.get(1).and_then(num_from_obj) {
                        gs.tc = ac;
                    }
                }
                if op.operator == "'" || op.operator == "\"" {
                    let trans = [1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading];
                    tlm = mat_mul(tlm, trans);
                    tm = tlm;
                }

                let metrics = font_metrics_map
                    .get(&gs.font_key)
                    .unwrap_or(&default_metrics);
                let tz_factor = gs.tz / 100.0;
                let measured = measure_and_decode_text_op(
                    op,
                    encodings.get(&gs.font_key),
                    metrics,
                    gs.font_size,
                    gs.tc,
                    gs.tw,
                    tz_factor,
                );

                let combined = mat_mul(gs.ctm, tm);
                if !measured.text.is_empty() {
                    let (px0, py0) = mat_point(combined, measured.vis_start_adv, gs.ts);
                    let (px1, py1) = mat_point(combined, measured.vis_end_adv, gs.ts);
                    let scale_y = combined[1].hypot(combined[3]).max(0.05);
                    let eff_size = (gs.font_size * scale_y).clamp(4.0, 144.0);
                    let angle_deg = combined[1].atan2(combined[0]).to_degrees();

                    let run_w = (px1 - px0).hypot(py1 - py0);
                    let min_w = (eff_size * 0.28).max(2.0);
                    let x0 = px0.min(px1);
                    let x1 = (px0.max(px1)).max(x0 + run_w.max(min_w));

                    raw_runs.push(RawTextRun {
                        op_index: idx,
                        text: measured.text,
                        has_leading_space: measured.has_leading_space,
                        has_trailing_space: measured.has_trailing_space,
                        x0,
                        x1,
                        y_baseline: py0,
                        ascent: eff_size * metrics.ascent_em,
                        descent: eff_size * metrics.descent_em,
                        eff_size,
                        angle_deg,
                        font_name: metrics.base_name.clone(),
                        font_family: metrics.family.clone(),
                        is_bold: metrics.is_bold,
                        is_italic: metrics.is_italic,
                        color: gs.fill_color,
                    });
                }

                // Always advance Text Matrix (`tm`) by the full glyph advance so consecutive
                // `Tj` / `TJ` operations without `Td` / `Tm` never stack on top of each other.
                if measured.total_adv.abs() > 1e-5 {
                    tm = mat_mul(tm, [1.0, 0.0, 0.0, 1.0, measured.total_adv, 0.0]);
                }
            }
            "Do" => {
                if let Some(Ok(name_bytes)) = op.operands.first().map(Object::as_name) {
                    let xname = String::from_utf8_lossy(name_bytes).to_string();
                    if image_xobjects.contains(&xname) {
                        let (x0, y0) = mat_point(gs.ctm, 0.0, 0.0);
                        let (x1, y1) = mat_point(gs.ctm, 1.0, 1.0);
                        let (nx, ny, nw, nh) = pdf_rect_to_norm(
                            x0.min(x1),
                            y0.min(y1),
                            x0.max(x1),
                            y0.max(y1),
                            vb,
                            rotation,
                        );
                        image_blocks.push(EditableImageBlock {
                            op_index: idx,
                            xobject_name: xname,
                            x: nx,
                            y: ny,
                            width: nw,
                            height: nh,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    // 1. Cluster raw text runs into visual baselines (top-to-bottom in PDF space = descending Y)
    raw_runs.sort_by(|a, b| {
        b.y_baseline
            .total_cmp(&a.y_baseline)
            .then_with(|| a.x0.total_cmp(&b.x0))
            .then_with(|| a.op_index.cmp(&b.op_index))
    });

    struct BaselineCluster {
        y_baseline: f32,
        eff_size: f32,
        angle_deg: f32,
        runs: Vec<RawTextRun>,
    }

    let mut clusters: Vec<BaselineCluster> = Vec::new();
    for run in raw_runs {
        let matched = clusters.iter_mut().find(|c| {
            let tol = c.eff_size.max(run.eff_size) * 0.35;
            (c.y_baseline - run.y_baseline).abs() <= tol
                && (c.angle_deg - run.angle_deg).abs() < 2.0
        });
        if let Some(cluster) = matched {
            cluster.eff_size = cluster.eff_size.max(run.eff_size);
            cluster.runs.push(run);
        } else {
            clusters.push(BaselineCluster {
                y_baseline: run.y_baseline,
                eff_size: run.eff_size,
                angle_deg: run.angle_deg,
                runs: vec![run],
            });
        }
    }

    // 2. Within each baseline cluster, deduplicate faux-bold overlaps and merge adjacent
    //    kerning / word / tab-indented fragments into smooth, non-overlapping line blocks.
    let mut merged_lines: Vec<MergedLineBlock> = Vec::new();
    for mut cluster in clusters {
        cluster.runs.sort_by(|a, b| {
            a.x0.total_cmp(&b.x0)
                .then_with(|| a.op_index.cmp(&b.op_index))
        });

        // Deduplicate synthetic faux-bold draws (identical text drawn twice within ~0.18 em)
        let mut deduped: Vec<(RawTextRun, Vec<usize>)> = Vec::with_capacity(cluster.runs.len());
        for run in cluster.runs {
            if let Some((prev, prev_ops)) = deduped.last_mut()
                && prev.text == run.text
                && (run.x0 - prev.x0).abs() <= prev.eff_size * 0.18
                && (run.y_baseline - prev.y_baseline).abs() <= prev.eff_size * 0.18
            {
                prev_ops.push(run.op_index);
                prev.is_bold = true;
                prev.x1 = prev.x1.max(run.x1);
                continue;
            }
            let op_idx = run.op_index;
            deduped.push((run, vec![op_idx]));
        }

        let mut line_blocks_in_row: Vec<MergedLineBlock> = Vec::new();
        for (run, run_ops) in deduped {
            let run_chars = run.text.chars().count();
            if let Some(cur) = line_blocks_in_row.last_mut() {
                let ref_size = cur.eff_size.max(run.eff_size);
                let size_ratio = ref_size / cur.eff_size.min(run.eff_size).max(1.0);
                let gap = run.x0 - cur.x1;

                // Merge kerning pairs (gap <= 0.16 em, no space) AND words / section-number
                // indents (gap <= 2.2 em, single space), while keeping distant columns
                // (e.g. TOC right-aligned page numbers across dotted leaders) separate.
                if size_ratio <= 1.45 && gap <= ref_size * 2.2 {
                    let needs_space =
                        (cur.has_trailing_space || run.has_leading_space || gap > ref_size * 0.16)
                            && !cur.text.ends_with(char::is_whitespace)
                            && !run.text.starts_with(char::is_whitespace);
                    if needs_space {
                        cur.text.push(' ');
                    }
                    cur.text.push_str(&run.text);
                    cur.has_trailing_space = run.has_trailing_space;
                    cur.op_indices.extend(run_ops);
                    cur.x1 = cur.x1.max(run.x1);
                    cur.ascent = cur.ascent.max(run.ascent);
                    cur.descent = cur.descent.max(run.descent);
                    if run_chars > cur.dominant_chars {
                        cur.dominant_chars = run_chars;
                        cur.eff_size = run.eff_size;
                        cur.font_name = run.font_name;
                        cur.font_family = run.font_family;
                        cur.is_bold = run.is_bold;
                        cur.is_italic = run.is_italic;
                        cur.color = run.color;
                    }
                    continue;
                }
            }

            line_blocks_in_row.push(MergedLineBlock {
                op_indices: run_ops,
                text: run.text,
                has_trailing_space: run.has_trailing_space,
                x0: run.x0,
                x1: run.x1,
                y_baseline: run.y_baseline,
                ascent: run.ascent,
                descent: run.descent,
                eff_size: run.eff_size,
                font_name: run.font_name,
                font_family: run.font_family,
                is_bold: run.is_bold,
                is_italic: run.is_italic,
                color: run.color,
                dominant_chars: run_chars,
            });
        }

        // Guarantee zero horizontal overlap between distinct blocks remaining on the same baseline
        for i in 1..line_blocks_in_row.len() {
            let next_x0 = line_blocks_in_row[i].x0;
            if line_blocks_in_row[i - 1].x1 > next_x0 {
                let min_x1 = line_blocks_in_row[i - 1].x0 + 2.0;
                line_blocks_in_row[i - 1].x1 = next_x0.max(min_x1);
            }
        }

        merged_lines.extend(line_blocks_in_row);
    }

    let text_blocks: Vec<EditableTextBlock> = merged_lines
        .iter()
        .map(|lb| {
            let min_y = lb.y_baseline - lb.descent;
            let max_y = lb.y_baseline + lb.ascent;
            let (nx, ny, nw, nh) = pdf_rect_to_norm(lb.x0, min_y, lb.x1, max_y, vb, rotation);
            EditableTextBlock {
                op_index: lb.op_indices[0],
                op_indices: lb.op_indices.clone(),
                text: lb.text.clone(),
                x: nx,
                y: ny,
                width: nw,
                height: nh,
                pdf_x: lb.x0,
                pdf_y: lb.y_baseline,
                font_name: lb.font_name.clone(),
                font_size: lb.eff_size,
                font_family: lb.font_family.clone(),
                is_bold: lb.is_bold,
                is_italic: lb.is_italic,
            }
        })
        .collect();

    Ok((
        PageEditableContent {
            page_number: page_1based,
            page_width_pt: page_w,
            page_height_pt: page_h,
            text_blocks,
            image_blocks,
        },
        merged_lines,
    ))
}

/// Inspect a PDF page's actual content stream and extract unified, non-overlapping editable text
/// lines and embedded images with exact glyph-metric bounding boxes.
pub fn inspect_page_elements(path: &Path, page_1based: u32) -> Result<PageEditableContent> {
    let doc = Document::load(path)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total,
        });
    };

    let (content, _) = inspect_page_internal(&doc, page_id, page_1based)?;
    Ok(content)
}

fn ensure_edit_standard_font(
    doc: &mut Document,
    page_id: ObjectId,
    family: &str,
    bold: bool,
    italic: bool,
) -> Result<String> {
    let (key, base_font) = match (family, bold, italic) {
        ("serif", true, true) => ("PBEditTimesBI", "Times-BoldItalic"),
        ("serif", true, false) => ("PBEditTimesB", "Times-Bold"),
        ("serif", false, true) => ("PBEditTimesI", "Times-Italic"),
        ("serif", false, false) => ("PBEditTimes", "Times-Roman"),
        ("mono", true, true) => ("PBEditCourBI", "Courier-BoldOblique"),
        ("mono", true, false) => ("PBEditCourB", "Courier-Bold"),
        ("mono", false, true) => ("PBEditCourI", "Courier-Oblique"),
        ("mono", false, false) => ("PBEditCour", "Courier"),
        (_, true, true) => ("PBEditHelvBI", "Helvetica-BoldOblique"),
        (_, true, false) => ("PBEditHelvB", "Helvetica-Bold"),
        (_, false, true) => ("PBEditHelvI", "Helvetica-Oblique"),
        (_, false, false) => ("PBEditHelv", "Helvetica"),
    };

    let mut resources = page_resources(doc, page_id);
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

    if fonts.get(key.as_bytes()).is_err() {
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => base_font,
            "Encoding" => "WinAnsiEncoding",
        });
        fonts.set(key.as_bytes(), Object::Reference(font_id));
        resources.set("Font", Object::Dictionary(fonts));
        if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
            pd.set("Resources", Object::Dictionary(resources));
        }
    }
    Ok(key.to_string())
}

/// Encode UTF-8 text cleanly into WinAnsi (Windows-1252) bytes for Standard-14 Type1 fonts.
pub(crate) fn encode_winansi_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let b = match ch {
            '\u{0020}'..='\u{007E}' | '\u{00A0}'..='\u{00FF}' => ch as u8,
            '\u{20AC}' => 0x80, // €
            '\u{2018}' => 0x91, // ‘
            '\u{2019}' => 0x92, // ’
            '\u{201C}' => 0x93, // “
            '\u{201D}' => 0x94, // ”
            '\u{2022}' => 0x95, // •
            '\u{2013}' => 0x96, // –
            '\u{2014}' => 0x97, // —
            '\u{2122}' => 0x99, // ™
            '\t' => b' ',
            _ => b'?',
        };
        out.push(b);
    }
    out
}

fn blank_text_operations(ops: &mut [Operation], op_indices: &[usize]) -> Result<()> {
    for &idx in op_indices {
        if idx >= ops.len() {
            return Err(PdfError::InvalidInput(
                "Operation index out of bounds".into(),
            ));
        }
        let op_name = ops[idx].operator.as_str();
        match op_name {
            "Tj" | "TJ" => {
                ops[idx] = Operation::new("Tj", vec![Object::string_literal("")]);
            }
            "'" | "\"" => {
                // Preserve the vertical line advance (`-leading`) for subsequent lines
                ops[idx] = Operation::new("T*", vec![]);
            }
            other => {
                return Err(PdfError::InvalidInput(format!(
                    "Operation {idx} is '{other}', not a text drawing operation"
                )));
            }
        }
    }
    Ok(())
}

fn append_replacement_text_ops(
    ops: &mut Vec<Operation>,
    font_key: &str,
    size: f32,
    px: f32,
    py: f32,
    color: RgbColor,
    new_text: &str,
) {
    let lines: Vec<&str> = new_text.split('\n').collect();
    let line_leading = size * 1.2;

    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "rg",
        vec![color.r.into(), color.g.into(), color.b.into()],
    ));
    ops.push(Operation::new(
        "Tf",
        vec![Object::Name(font_key.as_bytes().to_vec()), size.into()],
    ));
    ops.push(Operation::new("TL", vec![line_leading.into()]));
    ops.push(Operation::new("Td", vec![px.into(), py.into()]));

    for (line_idx, line) in lines.iter().enumerate() {
        if line_idx > 0 {
            ops.push(Operation::new("T*", vec![]));
        }
        let encoded = encode_winansi_bytes(line.trim_end_matches('\r'));
        ops.push(Operation::new(
            "Tj",
            vec![Object::String(encoded, lopdf::StringFormat::Literal)],
        ));
    }
    ops.push(Operation::new("ET", vec![]));
    ops.push(Operation::new("Q", vec![]));
}

/// Edit or delete an EXISTING (merged) text line directly inside the PDF page content stream.
/// - Blanks ALL constituent `Tj` / `TJ` / `'` / `"` operators belonging to the merged line so
///   no leftover kerning fragments remain behind!
/// - If `new_text` is empty, the entire line is cleanly removed from the PDF.
/// - Otherwise, the line is rewritten in-place at the exact original (or moved) coordinates
///   using a Standard-14 font matching the original font family (Times / Helvetica / Courier).
#[allow(clippy::too_many_arguments)]
pub fn edit_text_block_in_place(
    input: &Path,
    page_1based: u32,
    op_index: usize,
    new_text: &str,
    new_font_size: Option<f32>,
    new_x_norm: Option<f32>,
    new_y_norm: Option<f32>,
    new_color: Option<RgbColor>,
    bold: bool,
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

    let vb = page_visible_box(&doc, page_id);
    let page_w = (vb[2] - vb[0]).abs().max(1.0);
    let page_h = (vb[3] - vb[1]).abs().max(1.0);

    let (_, merged_lines) = inspect_page_internal(&doc, page_id, page_1based)?;
    let target_block = merged_lines
        .into_iter()
        .find(|b| b.op_indices.contains(&op_index))
        .ok_or_else(|| {
            PdfError::InvalidInput(format!("Text block at operation {op_index} not found"))
        })?;

    let mut content = doc.get_and_decode_page_content(page_id)?;
    blank_text_operations(&mut content.operations, &target_block.op_indices)?;

    if !new_text.trim().is_empty() {
        let font_key = ensure_edit_standard_font(
            &mut doc,
            page_id,
            &target_block.font_family,
            bold,
            target_block.is_italic,
        )?;
        let size = new_font_size
            .unwrap_or(target_block.eff_size)
            .clamp(4.0, 144.0);
        let px = match new_x_norm {
            Some(nx) => vb[0] + nx.clamp(0.0, 0.98) * page_w,
            None => target_block.x0,
        };
        let py = match new_y_norm {
            Some(ny) => vb[1] + (page_h - ny.clamp(0.0, 0.98) * page_h - size * 0.88).max(4.0),
            None => target_block.y_baseline,
        };
        let color = new_color.map(RgbColor::clamp).unwrap_or(target_block.color);

        append_replacement_text_ops(
            &mut content.operations,
            &font_key,
            size,
            px,
            py,
            color,
            new_text,
        );
    }

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Find and replace existing text directly inside a PDF across one or all pages.
/// Handles BOTH simple fonts (exact in-place glyph substitution) AND real-world subsetted
/// TrueType / Type0 CID fonts or kerning-split words (`A` + `sesmen`) via merged line rewriting,
/// without ever corrupting text with `"?"` fallback characters.
pub fn find_and_replace_text(
    input: &Path,
    find: &str,
    replace: &str,
    page_1based: Option<u32>,
    output: &Path,
) -> Result<usize> {
    if find.is_empty() {
        return Err(PdfError::InvalidInput("Search text cannot be empty".into()));
    }
    let mut doc = Document::load(input)?;
    let pages_map = doc.get_pages();
    let total = pages_map.len() as u32;
    let targets: Vec<u32> = match page_1based {
        Some(p) => {
            if p == 0 || p > total {
                return Err(PdfError::PageOutOfRange { page: p, total });
            }
            vec![p]
        }
        None => (1..=total).collect(),
    };

    let mut replaced = 0usize;
    for p in targets {
        let Some(&page_id) = pages_map.get(&p) else {
            continue;
        };

        let before_occ: usize = inspect_page_internal(&doc, page_id, p)
            .map(|(_, lines)| lines.iter().map(|lb| lb.text.matches(find).count()).sum())
            .unwrap_or(0);

        // First try strict native replacement (None fallback -> never writes corrupted '?' glyphs).
        let native_hits = doc
            .replace_partial_text(p, find, replace, None)
            .unwrap_or(0);
        if native_hits > 0 {
            replaced += native_hits;
            if native_hits >= before_occ || replace.contains(find) {
                continue;
            }
        }

        // Fallback (or remainder pass): rewrite any merged logical text lines still containing `find`
        // cleanly in-place. Handles kerning-split runs (`A` + `sesmen`) and subsetted CID fonts.
        let Ok((_, merged_lines)) = inspect_page_internal(&doc, page_id, p) else {
            continue;
        };
        let matching: Vec<MergedLineBlock> = merged_lines
            .into_iter()
            .filter(|lb| lb.text.contains(find))
            .collect();
        if matching.is_empty() {
            continue;
        }

        let mut content = doc.get_and_decode_page_content(page_id)?;
        let mut page_hits = 0usize;
        for lb in matching {
            let occ = lb.text.matches(find).count();
            if occ == 0 {
                continue;
            }
            let updated = lb.text.replace(find, replace);
            if blank_text_operations(&mut content.operations, &lb.op_indices).is_err() {
                continue;
            }
            if !updated.trim().is_empty() {
                let font_key = ensure_edit_standard_font(
                    &mut doc,
                    page_id,
                    &lb.font_family,
                    lb.is_bold,
                    lb.is_italic,
                )?;
                append_replacement_text_ops(
                    &mut content.operations,
                    &font_key,
                    lb.eff_size.clamp(4.0, 144.0),
                    lb.x0,
                    lb.y_baseline,
                    lb.color,
                    &updated,
                );
            }
            page_hits += occ;
        }

        if page_hits > 0 {
            doc.change_page_content(page_id, content.encode()?)?;
            replaced += page_hits;
        }
    }

    if replaced == 0 {
        return Err(PdfError::InvalidInput(format!(
            "No occurrences of '{find}' found on the selected page(s)."
        )));
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(replaced)
}

/// Replace an existing embedded image XObject inside a PDF page with a new image file (PNG/JPG/WebP).
pub fn replace_pdf_image(
    input: &Path,
    page_1based: u32,
    xobject_name: &str,
    new_image_path: &Path,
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

    let img = image::open(new_image_path)?.to_rgb8();
    let (w, h) = (img.width(), img.height());
    let mut jpeg = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut jpeg, 88);
    enc.encode(&img, w, h, ColorType::Rgb8.into())?;

    let target_obj_id = {
        let (res_opt, _) = doc.get_page_resources(page_id)?;
        let res_dict =
            res_opt.ok_or_else(|| PdfError::InvalidInput("Page has no Resources".into()))?;
        let xobj_entry = res_dict
            .get(b"XObject")
            .map_err(|_| PdfError::InvalidInput("Page has no XObjects".into()))?;
        let xdict = match xobj_entry {
            Object::Reference(r) => doc.get_object(*r)?.as_dict()?,
            Object::Dictionary(d) => d,
            _ => return Err(PdfError::InvalidInput("Invalid XObject table".into())),
        };
        xdict
            .get(xobject_name.as_bytes())
            .and_then(Object::as_reference)
            .map_err(|_| PdfError::InvalidInput(format!("Image '{xobject_name}' not found")))?
    };

    let new_dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => w as i64,
        "Height" => h as i64,
        "ColorSpace" => "DeviceRGB",
        "BitsPerComponent" => 8,
        "Filter" => "DCTDecode",
    };
    doc.objects
        .insert(target_obj_id, Object::Stream(Stream::new(new_dict, jpeg)));

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Delete an existing image drawing operation (`Do`) directly from a PDF page.
pub fn delete_pdf_image(
    input: &Path,
    page_1based: u32,
    op_index: usize,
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

    let mut content = doc.get_and_decode_page_content(page_id)?;
    if op_index >= content.operations.len() || content.operations[op_index].operator != "Do" {
        return Err(PdfError::InvalidInput(format!(
            "Operation {op_index} is not an image drawing operator"
        )));
    }
    let removed = content.operations.remove(op_index);
    let image_id = removed
        .operands
        .first()
        .and_then(|o| o.as_name().ok())
        .and_then(|name| {
            let resources = page_resources(&doc, page_id);
            let xobjects = resolve_obj(&doc, resources.get(b"XObject").ok()?)?;
            xobjects.as_dict().ok()?.get(name).ok()?.as_reference().ok()
        });
    doc.change_page_content(page_id, content.encode()?)?;
    // Best effort: the drawing is already gone, this only drops the leftover image data.
    let _ = crate::redact::delete_undrawn_xobjects(&mut doc, &image_id.into_iter().collect());
    doc.prune_objects();

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}
