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
    #[serde(default)]
    pub color: RgbColor,
    #[serde(default)]
    pub font_key: String,
    #[serde(default)]
    pub can_reuse_font: bool,
    #[serde(default)]
    pub angle_deg: f32,
    #[serde(default)]
    pub detected_align: String,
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
    font_matrix_y_scale: f32,
    can_reuse_winansi: bool,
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
            font_matrix_y_scale: 1.0,
            can_reuse_winansi: false,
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

        let mut raw_base_name = String::new();
        if let Ok(bf_obj) = font_dict.get(b"BaseFont")
            && let Some(Ok(bf)) = resolve_obj(doc, bf_obj).map(Object::as_name)
        {
            raw_base_name = String::from_utf8_lossy(bf).into_owned();
            metrics.base_name = clean_base_font_name(&raw_base_name);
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
            {
                if let Some(sx) = arr.first().and_then(num_from_obj)
                    && sx.abs() > 1e-6
                {
                    metrics.width_scale = sx.abs() * 1000.0;
                }
                if let Some(sy) = arr.get(3).and_then(num_from_obj)
                    && sy.abs() > 1e-6
                {
                    metrics.font_matrix_y_scale = sy.abs() * 1000.0;
                }
            }

            let is_subset = raw_base_name.len() > 7
                && raw_base_name.as_bytes()[6] == b'+'
                && raw_base_name.as_bytes()[..6]
                    .iter()
                    .all(|b| b.is_ascii_uppercase());
            let enc_ok = match font_dict
                .get(b"Encoding")
                .ok()
                .and_then(|o| resolve_obj(doc, o))
            {
                None => true,
                Some(Object::Name(n)) => n == b"WinAnsiEncoding",
                _ => false,
            };
            metrics.can_reuse_winansi =
                matches!(subtype, b"Type1" | b"TrueType") && enc_ok && !is_subset;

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
    font_key: String,
    can_reuse_font: bool,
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
    angle_deg: f32,
    font_key: String,
    can_reuse_font: bool,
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
    translation_layout: bool,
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
            "sc" | "scn" => {
                let nums: Vec<f32> = op.operands.iter().filter_map(num_from_obj).collect();
                match nums.len() {
                    1 => {
                        gs.fill_color = RgbColor {
                            r: nums[0],
                            g: nums[0],
                            b: nums[0],
                        }
                        .clamp();
                    }
                    3 => {
                        gs.fill_color = RgbColor {
                            r: nums[0],
                            g: nums[1],
                            b: nums[2],
                        }
                        .clamp();
                    }
                    4 => {
                        gs.fill_color = RgbColor {
                            r: (1.0 - nums[0]) * (1.0 - nums[3]),
                            g: (1.0 - nums[1]) * (1.0 - nums[3]),
                            b: (1.0 - nums[2]) * (1.0 - nums[3]),
                        }
                        .clamp();
                    }
                    _ => {}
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
                if let Some(sz) = op.operands.get(1).and_then(num_from_obj)
                    && sz.abs() > 1e-6
                {
                    gs.font_size = sz.abs();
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
                    let scale_y = combined[1].hypot(combined[3]).max(1e-4);
                    let eff_size =
                        (gs.font_size * scale_y * metrics.font_matrix_y_scale).clamp(3.0, 144.0);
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
                        font_key: String::from_utf8_lossy(&gs.font_key).into_owned(),
                        can_reuse_font: metrics.can_reuse_winansi,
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
                // indents (gap <= 2.2 em, single space), AND spaced TOC dot leaders (gap <= 4.5 em),
                // while keeping distant columns separate.
                let is_dot_leader = |s: &str| {
                    let t = s.trim();
                    !t.is_empty()
                        && t.chars()
                            .all(|c| matches!(c, '.' | ' ' | '\u{2026}' | '\u{2024}' | '\u{00B7}'))
                };
                let max_gap_em = if translation_layout {
                    // Nearby table cells and comparison columns must remain independent.
                    0.8
                } else if is_dot_leader(&run.text)
                    || is_dot_leader(&cur.text)
                    || cur.text.trim_end().ends_with("..")
                {
                    4.5
                } else {
                    2.2
                };
                if size_ratio <= 1.45 && gap <= ref_size * max_gap_em {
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
                        cur.angle_deg = run.angle_deg;
                        cur.font_key = run.font_key;
                        cur.can_reuse_font = run.can_reuse_font;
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
                angle_deg: run.angle_deg,
                font_key: run.font_key,
                can_reuse_font: run.can_reuse_font,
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

    // Clamp vertical overlaps between adjacent stacked lines so bounding boxes do not collide.
    merged_lines.sort_by(|a, b| {
        b.y_baseline
            .total_cmp(&a.y_baseline)
            .then_with(|| a.x0.total_cmp(&b.x0))
    });
    for i in 0..merged_lines.len() {
        for j in (i + 1)..merged_lines.len() {
            let gap_y = merged_lines[i].y_baseline - merged_lines[j].y_baseline;
            if gap_y > 60.0 {
                break;
            }
            if merged_lines[i].x0 >= merged_lines[j].x1 || merged_lines[j].x0 >= merged_lines[i].x1
            {
                continue;
            }
            let a_bottom = merged_lines[i].y_baseline - merged_lines[i].descent;
            let b_top = merged_lines[j].y_baseline + merged_lines[j].ascent;
            if a_bottom < b_top {
                let mid = (a_bottom + b_top) * 0.5;
                let max_desc = (merged_lines[i].y_baseline - mid).max(0.5);
                let max_asc = (mid - merged_lines[j].y_baseline).max(0.5);
                merged_lines[i].descent = merged_lines[i].descent.min(max_desc);
                merged_lines[j].ascent = merged_lines[j].ascent.min(max_asc);
            }
        }
    }

    let (col_x0, col_x1) = compute_page_content_x_bounds(&merged_lines, None, vb);
    let text_blocks: Vec<EditableTextBlock> = merged_lines
        .iter()
        .map(|lb| {
            let min_y = lb.y_baseline - lb.descent;
            let max_y = lb.y_baseline + lb.ascent;
            let (nx, ny, nw, nh) = pdf_rect_to_norm(lb.x0, min_y, lb.x1, max_y, vb, rotation);
            let detected_align =
                detect_line_alignment(lb.x0, lb.x1, lb.angle_deg, vb, col_x0, col_x1).to_string();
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
                color: lb.color,
                font_key: lb.font_key.clone(),
                can_reuse_font: lb.can_reuse_font,
                angle_deg: lb.angle_deg,
                detected_align,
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

/// Estimate the page's horizontal content column bounds `(col_x0, col_x1)` from outer margins
/// of existing horizontal lines, supporting asymmetric binding margins (e.g. 4 cm left / 3 cm right).
fn compute_page_content_x_bounds(
    lines: &[MergedLineBlock],
    exclude_op: Option<usize>,
    vb: [f32; 4],
) -> (f32, f32) {
    let page_w = (vb[2] - vb[0]).max(1.0);
    let default_m = (page_w * 0.09).clamp(36.0, 72.0);
    let mut left_edge: Option<f32> = None;
    let mut right_edge: Option<f32> = None;

    for lb in lines {
        if lb.angle_deg.abs() > 0.5 {
            continue;
        }
        if let Some(ex) = exclude_op
            && lb.op_indices.contains(&ex)
        {
            continue;
        }
        if lb.x0 >= vb[0] + 18.0 && lb.x0 <= vb[0] + page_w * 0.28 {
            left_edge = Some(left_edge.map_or(lb.x0, |cur| cur.min(lb.x0)));
        }
        if lb.x1 <= vb[2] - 18.0 && lb.x1 >= vb[2] - page_w * 0.28 {
            right_edge = Some(right_edge.map_or(lb.x1, |cur| cur.max(lb.x1)));
        }
    }

    match (left_edge, right_edge) {
        (Some(l), Some(r)) if r - l >= page_w * 0.45 => (l, r),
        (Some(l), _) => (
            l,
            (vb[2] - (l - vb[0]))
                .max(l + page_w * 0.45)
                .min(vb[2] - 12.0),
        ),
        (_, Some(r)) => (
            (vb[0] + (vb[2] - r))
                .min(r - page_w * 0.45)
                .max(vb[0] + 12.0),
            r,
        ),
        _ => (vb[0] + default_m, vb[2] - default_m),
    }
}

fn detect_line_alignment(
    x0: f32,
    x1: f32,
    angle_deg: f32,
    vb: [f32; 4],
    col_x0: f32,
    col_x1: f32,
) -> &'static str {
    if angle_deg.abs() > 0.5 {
        return "left";
    }
    let page_w = (vb[2] - vb[0]).max(1.0);
    let left_m = x0 - vb[0];
    let right_m = vb[2] - x1;
    let line_w = (x1 - x0).max(0.0);
    let mid = (x0 + x1) * 0.5;
    let page_mid = (vb[0] + vb[2]) * 0.5;
    let col_mid = (col_x0 + col_x1) * 0.5;
    let center_tol = (page_w * 0.045).max(24.0);
    if left_m > 24.0
        && right_m > 24.0
        && line_w < page_w * 0.90
        && ((mid - page_mid).abs() <= center_tol || (mid - col_mid).abs() <= 14.0)
    {
        "center"
    } else if (12.0..=115.0).contains(&right_m) && left_m > page_w * 0.42 {
        "right"
    } else {
        "left"
    }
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

    let (content, _) = inspect_page_internal(&doc, page_id, page_1based, false)?;
    Ok(content)
}

/// Extract text using a tighter horizontal join so neighboring table cells and
/// comparison columns can be translated independently.
pub fn inspect_page_translation_blocks(
    path: &Path,
    page_1based: u32,
) -> Result<PageEditableContent> {
    let doc = Document::load(path)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange { page: page_1based, total });
    };
    let (content, _) = inspect_page_internal(&doc, page_id, page_1based, true)?;
    Ok(content)
}

pub(crate) fn estimate_text_width(text: &str, size: f32, family: &str, is_bold: bool) -> f32 {
    text.chars()
        .map(|ch| fallback_char_width_em(ch, family, is_bold) / 1000.0 * size)
        .sum()
}

pub(crate) fn ensure_edit_standard_font(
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

/// Return the WinAnsi byte for a Unicode scalar when losslessly representable.
fn winansi_char_byte(ch: char) -> Option<u8> {
    let b = match ch {
        '\u{0020}'..='\u{007E}' | '\u{00A0}'..='\u{00FF}' => ch as u8,
        '\u{20AC}' => 0x80,
        '\u{2026}' => 0x85,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2022}' | '\u{25CF}' | '\u{25AA}' | '\u{25E6}' | '\u{F0B7}' | '\u{2023}'
        | '\u{2219}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{2122}' => 0x99,
        '\u{2024}' => b'.',
        '\t' => b' ',
        _ => return None,
    };
    Some(b)
}

/// Encode UTF-8 text cleanly into WinAnsi (Windows-1252) bytes for Standard-14 Type1 fonts.
pub(crate) fn encode_winansi_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        out.push(winansi_char_byte(ch).unwrap_or(b'?'));
    }
    out
}

/// Strictly encode multiline UTF-8 text into WinAnsi bytes; returns `None` if any character
/// cannot be represented without lossy `'?'` substitution.
fn encode_winansi_lines_strict(text: &str) -> Option<Vec<Vec<u8>>> {
    let mut lines_out = Vec::new();
    for raw_line in text.split('\n') {
        let clean = raw_line.trim_end_matches('\r');
        let mut buf = Vec::with_capacity(clean.len());
        for ch in clean.chars() {
            buf.push(winansi_char_byte(ch)?);
        }
        lines_out.push(buf);
    }
    Some(lines_out)
}

/// Encode multiline text using an existing PDF page font dictionary, accepting the result only
/// when decoding the encoded bytes back with the same encoding round-trips verbatim.
fn encode_pdf_font_lines(
    doc: &Document,
    page_id: ObjectId,
    font_key: &str,
    text: &str,
) -> Option<(Vec<Vec<u8>>, bool)> {
    if font_key.is_empty() {
        return None;
    }
    let fonts_map = doc.get_page_fonts(page_id).ok()?;
    let font_dict = fonts_map.get(font_key.as_bytes())?;
    let enc = font_dict.get_font_encoding(doc).ok()?;
    let is_hex = font_dict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        == Some(b"Type0")
        || matches!(enc, lopdf::Encoding::UnicodeMapEncoding(_));
    let mut encoded_lines = Vec::new();
    for raw_line in text.split('\n') {
        let clean = raw_line.trim_end_matches('\r');
        if clean.is_empty() {
            encoded_lines.push(Vec::new());
            continue;
        }
        let mut encoded = Vec::new();
        enc.write_to_bytes(clean, &mut encoded);
        if encoded.is_empty() {
            return None;
        }
        let mut roundtrip = String::new();
        enc.write_to_string(&encoded, &mut roundtrip).ok()?;
        if roundtrip != clean {
            return None;
        }
        encoded_lines.push(encoded);
    }
    Some((encoded_lines, is_hex))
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextEditStyle {
    pub font_size: Option<f32>,
    /// None or "original" reuses the original font when compatible; "sans" | "serif" | "mono" use Standard-14;
    /// any other string looks up an installed OS TrueType font family.
    pub font_family: Option<String>,
    pub color: Option<RgbColor>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    pub new_x_norm: Option<f32>,
    pub new_y_norm: Option<f32>,
    /// None or "auto" uses detected line alignment; otherwise "left" | "center" | "right" | "justify".
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub highlight_color: Option<RgbColor>,
    /// "normal" | "sub" | "sup"
    #[serde(default)]
    pub script: Option<String>,
    /// PDF character spacing (`Tc`) in points.
    #[serde(default)]
    pub letter_spacing: f32,
    /// Line-height multiplier (defaults to 1.2 when <= 0.05).
    #[serde(default)]
    pub line_height: f32,
}

pub(crate) struct ReplacementRenderParams<'a> {
    pub font_key: &'a str,
    pub font_family: &'a str,
    pub bold: bool,
    pub embedded_widths: Option<&'a [u16; 256]>,
    pub size: f32,
    pub px: f32,
    pub py: f32,
    pub anchor_x1: f32,
    pub page_bounds_x: (f32, f32),
    pub align: &'a str,
    pub angle_deg: f32,
    pub color: RgbColor,
    pub highlight_color: Option<RgbColor>,
    pub underline: bool,
    pub strikethrough: bool,
    pub script: &'a str,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub new_text: &'a str,
}

pub(crate) fn measure_line_width(
    text: &str,
    eff_size: f32,
    font_family: &str,
    bold: bool,
    embedded_widths: Option<&[u16; 256]>,
    letter_spacing: f32,
) -> f32 {
    let base: f32 = if let Some(widths) = embedded_widths {
        encode_winansi_bytes(text)
            .into_iter()
            .map(|b| widths[b as usize] as f32 / 1000.0 * eff_size)
            .sum()
    } else {
        estimate_text_width(text, eff_size, font_family, bold)
    };
    let count = text.chars().count();
    if count > 1 && letter_spacing.abs() > 0.001 {
        (base + letter_spacing * (count - 1) as f32).max(0.0)
    } else {
        base
    }
}

pub(crate) fn append_replacement_text_ops(
    ops: &mut Vec<Operation>,
    params: &ReplacementRenderParams<'_>,
) {
    append_replacement_text_ops_encoded(ops, params, None);
}

fn append_replacement_text_ops_encoded(
    ops: &mut Vec<Operation>,
    params: &ReplacementRenderParams<'_>,
    preencoded: Option<(&[Vec<u8>], bool)>,
) {
    let lines: Vec<&str> = params.new_text.split('\n').collect();
    let (eff_size, script_dy) = match params.script {
        "sub" => ((params.size * 0.62).max(2.5), -params.size * 0.22),
        "sup" => ((params.size * 0.62).max(2.5), params.size * 0.40),
        _ => (params.size, 0.0),
    };
    let line_mult = if params.line_height > 0.05 {
        params.line_height.clamp(0.8, 3.0)
    } else {
        1.2
    };
    let line_leading = params.size * line_mult;
    let tc = params.letter_spacing.clamp(-2.0, 12.0);
    let rad = params.angle_deg.to_radians();
    let (sin_a, cos_a) = (rad.sin(), rad.cos());
    let rotated = params.angle_deg.abs() > 0.5;
    let stroke_w = (eff_size * 0.065).clamp(0.5, 4.0);
    let (vb_x0, vb_x1) = params.page_bounds_x;
    let margin_x = 8.0_f32;
    let target_w = (params.anchor_x1 - params.px).max(0.0);

    // Precompute per-line positions and widths so highlight, text, and underline/strike stay locked together.
    let line_layouts: Vec<(String, f32, f32, f32, f32)> = lines
        .iter()
        .enumerate()
        .map(|(idx, raw_line)| {
            let clean = raw_line.trim_end_matches('\r').to_string();
            let raw_w = measure_line_width(
                &clean,
                eff_size,
                params.font_family,
                params.bold,
                params.embedded_widths,
                tc,
            );
            let (line_x, tw, drawn_w) = if rotated {
                (params.px, 0.0, raw_w)
            } else {
                match params.align {
                    "center" => {
                        let cx = (params.px + params.anchor_x1) * 0.5;
                        let max_x = (vb_x1 - raw_w - margin_x).max(vb_x0 + margin_x);
                        let lx = (cx - raw_w * 0.5).clamp(vb_x0 + margin_x, max_x);
                        (lx, 0.0, raw_w)
                    }
                    "right" => {
                        let lx = (params.anchor_x1 - raw_w).max(vb_x0 + margin_x);
                        (lx, 0.0, raw_w)
                    }
                    "justify" => {
                        let spaces = clean.chars().filter(|&c| c == ' ').count();
                        let apply_tw = spaces > 0
                            && target_w > raw_w + 1.0
                            && (idx + 1 < lines.len() || lines.len() == 1);
                        if apply_tw {
                            let tw_val =
                                ((target_w - raw_w) / spaces as f32).clamp(0.0, eff_size * 1.4);
                            (params.px, tw_val, raw_w + tw_val * spaces as f32)
                        } else {
                            (params.px, 0.0, raw_w)
                        }
                    }
                    _ => (params.px, 0.0, raw_w),
                }
            };
            let line_y = params.py - (idx as f32) * line_leading + script_dy;
            (clean, line_x, line_y, tw, drawn_w)
        })
        .collect();

    ops.push(Operation::new("q", vec![]));

    // Draw background highlight rectangles behind text when requested.
    if let Some(hc) = params.highlight_color {
        let h = hc.clamp();
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new(
            "rg",
            vec![h.r.into(), h.g.into(), h.b.into()],
        ));
        for (clean, lx, ly, _, drawn_w) in &line_layouts {
            if clean.is_empty() || *drawn_w <= 0.5 {
                continue;
            }
            if rotated {
                let dx_off = sin_a * -(*ly - params.py);
                let dy_off = cos_a * (*ly - params.py);
                ops.push(Operation::new(
                    "cm",
                    vec![
                        cos_a.into(),
                        sin_a.into(),
                        (-sin_a).into(),
                        cos_a.into(),
                        (params.px + dx_off).into(),
                        (params.py + dy_off).into(),
                    ],
                ));
                ops.push(Operation::new(
                    "re",
                    vec![
                        (-1.5_f32).into(),
                        (-eff_size * 0.24).into(),
                        (*drawn_w + 3.0).into(),
                        (eff_size * 1.18).into(),
                    ],
                ));
                ops.push(Operation::new("f", vec![]));
            } else {
                ops.push(Operation::new(
                    "re",
                    vec![
                        (*lx - 1.5).into(),
                        (*ly - eff_size * 0.24).into(),
                        (*drawn_w + 3.0).into(),
                        (eff_size * 1.18).into(),
                    ],
                ));
                ops.push(Operation::new("f", vec![]));
            }
        }
        ops.push(Operation::new("Q", vec![]));
    }

    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "rg",
        vec![
            params.color.r.into(),
            params.color.g.into(),
            params.color.b.into(),
        ],
    ));
    ops.push(Operation::new(
        "Tf",
        vec![
            Object::Name(params.font_key.as_bytes().to_vec()),
            eff_size.into(),
        ],
    ));
    if tc.abs() > 0.001 {
        ops.push(Operation::new("Tc", vec![tc.into()]));
    }

    for (idx, (clean, lx, ly, tw, _)) in line_layouts.iter().enumerate() {
        let (encoded, fmt) = if let Some((lines_enc, is_hex)) = preencoded
            && let Some(bytes) = lines_enc.get(idx)
        {
            (
                bytes.clone(),
                if is_hex {
                    lopdf::StringFormat::Hexadecimal
                } else {
                    lopdf::StringFormat::Literal
                },
            )
        } else {
            (encode_winansi_bytes(clean), lopdf::StringFormat::Literal)
        };
        if rotated {
            let dy_line = -(idx as f32) * line_leading + script_dy;
            ops.push(Operation::new(
                "Tm",
                vec![
                    cos_a.into(),
                    sin_a.into(),
                    (-sin_a).into(),
                    cos_a.into(),
                    (params.px + sin_a * -dy_line).into(),
                    (params.py + cos_a * dy_line).into(),
                ],
            ));
        } else {
            ops.push(Operation::new(
                "Tm",
                vec![
                    1.0.into(),
                    0.0.into(),
                    0.0.into(),
                    1.0.into(),
                    (*lx).into(),
                    (*ly).into(),
                ],
            ));
        }
        if *tw > 0.001 {
            ops.push(Operation::new("Tw", vec![(*tw).into()]));
        }
        ops.push(Operation::new("Tj", vec![Object::String(encoded, fmt)]));
        if *tw > 0.001 {
            ops.push(Operation::new("Tw", vec![0.0.into()]));
        }
    }

    if tc.abs() > 0.001 {
        ops.push(Operation::new("Tc", vec![0.0.into()]));
    }
    ops.push(Operation::new("ET", vec![]));

    if params.underline || params.strikethrough {
        ops.push(Operation::new(
            "RG",
            vec![
                params.color.r.into(),
                params.color.g.into(),
                params.color.b.into(),
            ],
        ));
        ops.push(Operation::new("w", vec![stroke_w.into()]));
        for (idx, (clean, lx, ly, _, drawn_w)) in line_layouts.iter().enumerate() {
            if clean.is_empty() || *drawn_w <= 0.5 {
                continue;
            }
            let dy_line = -(idx as f32) * line_leading + script_dy;
            let draw_line = |ops: &mut Vec<Operation>, y_off: f32| {
                let (x0, y0) = if rotated {
                    (
                        params.px + sin_a * -(dy_line + y_off),
                        params.py + cos_a * (dy_line + y_off),
                    )
                } else {
                    (*lx, *ly + y_off)
                };
                let (x1, y1) = if rotated {
                    (x0 + cos_a * *drawn_w, y0 + sin_a * *drawn_w)
                } else {
                    (x0 + *drawn_w, y0)
                };
                ops.push(Operation::new("m", vec![x0.into(), y0.into()]));
                ops.push(Operation::new("l", vec![x1.into(), y1.into()]));
                ops.push(Operation::new("S", vec![]));
            };
            if params.underline {
                draw_line(ops, -eff_size * 0.14);
            }
            if params.strikethrough {
                draw_line(ops, eff_size * 0.30);
            }
        }
    }
    ops.push(Operation::new("Q", vec![]));
}

/// Emit positioned Type0 Identity-H glyph ops in logical order with exact visual `x` placement
/// so RTL Arabic scripts connect visually while extracting in natural logical reading order.
fn append_unicode_fallback_ops(
    ops: &mut Vec<Operation>,
    params: &ReplacementRenderParams<'_>,
    fallback: &crate::fonts::UnicodeFontFallback,
) {
    let (eff_size, script_dy) = match params.script {
        "sub" => ((params.size * 0.62).max(2.5), -params.size * 0.22),
        "sup" => ((params.size * 0.62).max(2.5), params.size * 0.40),
        _ => (params.size, 0.0),
    };
    let line_mult = if params.line_height > 0.05 {
        params.line_height.clamp(0.8, 3.0)
    } else {
        1.2
    };
    let line_leading = params.size * line_mult;
    let tc = params.letter_spacing.clamp(-2.0, 12.0);
    let rad = params.angle_deg.to_radians();
    let (sin_a, cos_a) = (rad.sin(), rad.cos());
    let rotated = params.angle_deg.abs() > 0.5;
    let stroke_w = (eff_size * 0.065).clamp(0.5, 4.0);
    let (vb_x0, vb_x1) = params.page_bounds_x;
    let margin_x = 8.0_f32;

    let line_layouts: Vec<(f32, f32, f32)> = fallback
        .line_widths_1000
        .iter()
        .enumerate()
        .map(|(idx, w1000)| {
            let base_w = *w1000 / 1000.0 * eff_size;
            let n_adv = fallback
                .lines
                .get(idx)
                .map(|g| g.iter().filter(|sg| !sg.is_mark).count())
                .unwrap_or(0);
            let drawn_w = if n_adv > 1 && tc.abs() > 0.001 {
                (base_w + tc * (n_adv - 1) as f32).max(0.0)
            } else {
                base_w
            };
            let line_x = if rotated {
                params.px
            } else {
                match params.align {
                    "center" => {
                        let cx = (params.px + params.anchor_x1) * 0.5;
                        let max_x = (vb_x1 - drawn_w - margin_x).max(vb_x0 + margin_x);
                        (cx - drawn_w * 0.5).clamp(vb_x0 + margin_x, max_x)
                    }
                    "right" => (params.anchor_x1 - drawn_w).max(vb_x0 + margin_x),
                    _ => params.px,
                }
            };
            let line_y = params.py - (idx as f32) * line_leading + script_dy;
            (line_x, line_y, drawn_w)
        })
        .collect();

    ops.push(Operation::new("q", vec![]));

    if let Some(hc) = params.highlight_color {
        let h = hc.clamp();
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new(
            "rg",
            vec![h.r.into(), h.g.into(), h.b.into()],
        ));
        for (lx, ly, drawn_w) in &line_layouts {
            if *drawn_w <= 0.5 {
                continue;
            }
            if rotated {
                let dx_off = sin_a * -(*ly - params.py);
                let dy_off = cos_a * (*ly - params.py);
                ops.push(Operation::new(
                    "cm",
                    vec![
                        cos_a.into(),
                        sin_a.into(),
                        (-sin_a).into(),
                        cos_a.into(),
                        (params.px + dx_off).into(),
                        (params.py + dy_off).into(),
                    ],
                ));
                ops.push(Operation::new(
                    "re",
                    vec![
                        (-1.5_f32).into(),
                        (-eff_size * 0.24).into(),
                        (*drawn_w + 3.0).into(),
                        (eff_size * 1.18).into(),
                    ],
                ));
                ops.push(Operation::new("f", vec![]));
            } else {
                ops.push(Operation::new(
                    "re",
                    vec![
                        (*lx - 1.5).into(),
                        (*ly - eff_size * 0.24).into(),
                        (*drawn_w + 3.0).into(),
                        (eff_size * 1.18).into(),
                    ],
                ));
                ops.push(Operation::new("f", vec![]));
            }
        }
        ops.push(Operation::new("Q", vec![]));
    }

    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "rg",
        vec![
            params.color.r.into(),
            params.color.g.into(),
            params.color.b.into(),
        ],
    ));
    ops.push(Operation::new(
        "Tf",
        vec![
            Object::Name(fallback.font_key.as_bytes().to_vec()),
            eff_size.into(),
        ],
    ));

    for (idx, glyphs) in fallback.lines.iter().enumerate() {
        let (lx, ly, _) = line_layouts[idx];
        let dy_line = -(idx as f32) * line_leading + script_dy;
        for sg in glyphs {
            let local_x = sg.x_offset_1000 / 1000.0 * eff_size;
            if rotated {
                let gx = params.px + cos_a * local_x + sin_a * -dy_line;
                let gy = params.py + sin_a * local_x + cos_a * dy_line;
                ops.push(Operation::new(
                    "Tm",
                    vec![
                        cos_a.into(),
                        sin_a.into(),
                        (-sin_a).into(),
                        cos_a.into(),
                        gx.into(),
                        gy.into(),
                    ],
                ));
            } else {
                ops.push(Operation::new(
                    "Tm",
                    vec![
                        1.0.into(),
                        0.0.into(),
                        0.0.into(),
                        1.0.into(),
                        (lx + local_x).into(),
                        ly.into(),
                    ],
                ));
            }
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(
                    sg.cid.to_be_bytes().to_vec(),
                    lopdf::StringFormat::Hexadecimal,
                )],
            ));
        }
    }

    ops.push(Operation::new("ET", vec![]));

    if params.underline || params.strikethrough {
        ops.push(Operation::new(
            "RG",
            vec![
                params.color.r.into(),
                params.color.g.into(),
                params.color.b.into(),
            ],
        ));
        ops.push(Operation::new("w", vec![stroke_w.into()]));
        for (idx, (lx, ly, drawn_w)) in line_layouts.iter().enumerate() {
            if *drawn_w <= 0.5 {
                continue;
            }
            let dy_line = -(idx as f32) * line_leading + script_dy;
            let draw_line = |ops: &mut Vec<Operation>, y_off: f32| {
                let (x0, y0) = if rotated {
                    (
                        params.px + sin_a * -(dy_line + y_off),
                        params.py + cos_a * (dy_line + y_off),
                    )
                } else {
                    (*lx, *ly + y_off)
                };
                let (x1, y1) = if rotated {
                    (x0 + cos_a * *drawn_w, y0 + sin_a * *drawn_w)
                } else {
                    (x0 + *drawn_w, y0)
                };
                ops.push(Operation::new("m", vec![x0.into(), y0.into()]));
                ops.push(Operation::new("l", vec![x1.into(), y1.into()]));
                ops.push(Operation::new("S", vec![]));
            };
            if params.underline {
                draw_line(ops, -eff_size * 0.14);
            }
            if params.strikethrough {
                draw_line(ops, eff_size * 0.30);
            }
        }
    }
    ops.push(Operation::new("Q", vec![]));
}

/// Edit or delete an existing merged text line inside the PDF page content stream while
/// preserving original font, size, color, and angle for any attribute not explicitly overridden.
pub fn edit_text_block_styled(
    input: &Path,
    page_1based: u32,
    op_index: usize,
    new_text: &str,
    style: &TextEditStyle,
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
    let rotation = page_rotation(&doc, page_id);

    let (_, merged_lines) = inspect_page_internal(&doc, page_id, page_1based, false)?;
    let (col_x0, col_x1) = compute_page_content_x_bounds(&merged_lines, Some(op_index), vb);
    let target_block = merged_lines
        .into_iter()
        .find(|b| b.op_indices.contains(&op_index))
        .ok_or_else(|| {
            PdfError::InvalidInput(format!("Text block at operation {op_index} not found"))
        })?;

    let mut content = doc.get_and_decode_page_content(page_id)?;
    blank_text_operations(&mut content.operations, &target_block.op_indices)?;
    content.operations = crate::page::isolate_user_space(content.operations);

    if !new_text.trim().is_empty() {
        let size = style
            .font_size
            .unwrap_or(target_block.eff_size)
            .clamp(3.0, 144.0);
        let bold = style.bold.unwrap_or(target_block.is_bold);
        let italic = style.italic.unwrap_or(target_block.is_italic);
        let req_family = style.font_family.as_deref().unwrap_or("original");
        let mut embedded_widths: Option<[u16; 256]> = None;
        let mut preencoded_lines: Option<(Vec<Vec<u8>>, bool)> = None;
        let mut unicode_fallback: Option<crate::fonts::UnicodeFontFallback> = None;
        let raw_lines: Vec<&str> = new_text
            .split('\n')
            .map(|s| s.trim_end_matches('\r'))
            .collect();
        let winansi_ok = encode_winansi_lines_strict(new_text).is_some();

        let (font_key, resolved_family) = if req_family == "original" || req_family.is_empty() {
            let can_try_orig = bold == target_block.is_bold
                && italic == target_block.is_italic
                && !target_block.font_key.is_empty();
            if can_try_orig
                && let Some(enc) =
                    encode_pdf_font_lines(&doc, page_id, &target_block.font_key, new_text)
            {
                let resources = page_resources(&doc, page_id);
                if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
                    pd.set("Resources", Object::Dictionary(resources));
                }
                preencoded_lines = Some(enc);
                (
                    target_block.font_key.clone(),
                    target_block.font_family.clone(),
                )
            } else if !winansi_ok {
                let pref = crate::fonts::match_pdf_font_name_to_system(&target_block.font_name);
                let fb = crate::fonts::embed_unicode_fallback_text(
                    &mut doc,
                    page_id,
                    &raw_lines,
                    pref.as_deref(),
                    bold,
                    italic,
                )?;
                let fk = fb.font_key.clone();
                let ff = fb.font_family.clone();
                unicode_fallback = Some(fb);
                (fk, ff)
            } else if let Some(sys_fam) =
                crate::fonts::match_pdf_font_name_to_system(&target_block.font_name)
                && let Some(emb) =
                    crate::fonts::ensure_system_ttf_font(&mut doc, page_id, &sys_fam, bold, italic)?
            {
                embedded_widths = Some(emb.widths_1000);
                (
                    emb.font_key,
                    crate::fonts::classify_fallback_family(&sys_fam).to_string(),
                )
            } else {
                let fk = ensure_edit_standard_font(
                    &mut doc,
                    page_id,
                    &target_block.font_family,
                    bold,
                    italic,
                )?;
                (fk, target_block.font_family.clone())
            }
        } else if !winansi_ok {
            let pref = if matches!(req_family, "sans" | "serif" | "mono") {
                crate::fonts::match_pdf_font_name_to_system(&target_block.font_name)
            } else {
                Some(req_family.to_string())
            };
            let fb = crate::fonts::embed_unicode_fallback_text(
                &mut doc,
                page_id,
                &raw_lines,
                pref.as_deref(),
                bold,
                italic,
            )?;
            let fk = fb.font_key.clone();
            let ff = fb.font_family.clone();
            unicode_fallback = Some(fb);
            (fk, ff)
        } else if matches!(req_family, "sans" | "serif" | "mono") {
            let fk = ensure_edit_standard_font(&mut doc, page_id, req_family, bold, italic)?;
            (fk, req_family.to_string())
        } else if let Some(emb) =
            crate::fonts::ensure_system_ttf_font(&mut doc, page_id, req_family, bold, italic)?
        {
            embedded_widths = Some(emb.widths_1000);
            (
                emb.font_key,
                crate::fonts::classify_fallback_family(req_family).to_string(),
            )
        } else {
            let fallback_fam = crate::fonts::classify_fallback_family(req_family);
            let fk = ensure_edit_standard_font(&mut doc, page_id, fallback_fam, bold, italic)?;
            (fk, fallback_fam.to_string())
        };

        let moved = style.new_x_norm.is_some() || style.new_y_norm.is_some();
        let (px, py, anchor_x1, angle_deg) = if moved {
            let nx = style.new_x_norm.unwrap_or_else(|| {
                let (nx, _, _, _) = pdf_rect_to_norm(
                    target_block.x0,
                    target_block.y_baseline - target_block.descent,
                    target_block.x1,
                    target_block.y_baseline + target_block.ascent,
                    vb,
                    rotation,
                );
                nx
            });
            let ny = style.new_y_norm.unwrap_or_else(|| {
                let (_, ny, _, _) = pdf_rect_to_norm(
                    target_block.x0,
                    target_block.y_baseline - target_block.descent,
                    target_block.x1,
                    target_block.y_baseline + target_block.ascent,
                    vb,
                    rotation,
                );
                ny
            });
            let orig_w = (target_block.x1 - target_block.x0).max(12.0);
            let rect = norm_rect_to_pdf(nx, ny, 0.01, 0.01, vb, rotation);
            match rotation {
                90 => (
                    rect[0] + size * 0.88,
                    rect[1],
                    rect[0] + size * 0.88 + orig_w,
                    90.0,
                ),
                180 => (rect[2], rect[1] + size * 0.88, rect[2] + orig_w, 180.0),
                270 => (
                    rect[2] - size * 0.88,
                    rect[3],
                    rect[2] - size * 0.88 + orig_w,
                    270.0,
                ),
                _ => (rect[0], rect[3] - size * 0.88, rect[0] + orig_w, 0.0),
            }
        } else {
            (
                target_block.x0,
                target_block.y_baseline,
                target_block.x1,
                target_block.angle_deg,
            )
        };

        let auto_align = detect_line_alignment(
            target_block.x0,
            target_block.x1,
            angle_deg,
            vb,
            col_x0,
            col_x1,
        );
        let explicit_align = match style.align.as_deref() {
            Some("left") => Some("left"),
            Some("center") => Some("center"),
            Some("right") => Some("right"),
            Some("justify") => Some("justify"),
            _ => None,
        };
        let resolved_align = explicit_align.unwrap_or(if moved { "left" } else { auto_align });
        let (eff_px, eff_anchor_x1) = if explicit_align.is_some() && angle_deg.abs() <= 0.5 {
            // Explicit Left/Center/Right/Justify always aligns across the page's content column.
            (col_x0, col_x1)
        } else if !moved && resolved_align == "center" && angle_deg.abs() <= 0.5 {
            let block_mid = (target_block.x0 + target_block.x1) * 0.5;
            let col_mid = (col_x0 + col_x1) * 0.5;
            if (block_mid - col_mid).abs() <= 14.0 {
                (col_x0, col_x1)
            } else {
                (px, anchor_x1)
            }
        } else {
            (px, anchor_x1)
        };
        let color = style
            .color
            .map(RgbColor::clamp)
            .unwrap_or(target_block.color);

        let render_params = ReplacementRenderParams {
            font_key: &font_key,
            font_family: &resolved_family,
            bold,
            embedded_widths: embedded_widths.as_ref(),
            size,
            px: eff_px,
            py,
            anchor_x1: eff_anchor_x1,
            page_bounds_x: (vb[0], vb[2]),
            align: resolved_align,
            angle_deg,
            color,
            highlight_color: style.highlight_color,
            underline: style.underline,
            strikethrough: style.strikethrough,
            script: style.script.as_deref().unwrap_or("normal"),
            letter_spacing: style.letter_spacing,
            line_height: style.line_height,
            new_text,
        };
        if let Some(fb) = unicode_fallback.as_ref() {
            append_unicode_fallback_ops(&mut content.operations, &render_params, fb);
        } else {
            let pre = preencoded_lines
                .as_ref()
                .map(|(lines, is_hex)| (lines.as_slice(), *is_hex));
            append_replacement_text_ops_encoded(&mut content.operations, &render_params, pre);
        }
    }

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Edit or delete an existing merged text line directly inside the PDF page content stream.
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
    edit_text_block_styled(
        input,
        page_1based,
        op_index,
        new_text,
        &TextEditStyle {
            font_size: new_font_size,
            font_family: None,
            color: new_color,
            bold: Some(bold),
            italic: None,
            underline: false,
            strikethrough: false,
            new_x_norm,
            new_y_norm,
            ..Default::default()
        },
        output,
    )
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

        let pre_lines: Vec<MergedLineBlock> = inspect_page_internal(&doc, page_id, p, false)
            .map(|(_, lines)| lines)
            .unwrap_or_default();
        let before_occ: usize = pre_lines
            .iter()
            .map(|lb| lb.text.matches(find).count())
            .sum();
        let replace_is_winansi = encode_winansi_lines_strict(replace).is_some();
        let skip_native = !replace_is_winansi
            || pre_lines.iter().any(|lb| {
                lb.text.contains(find)
                    && (!lb.can_reuse_font
                        || encode_winansi_lines_strict(&lb.text.replace(find, replace)).is_none())
            });

        // Try strict native replacement only when replacement text is WinAnsi-safe and matches
        // reusable simple fonts; otherwise route straight through the lossless line-rewrite pass.
        if !skip_native {
            let native_hits = doc
                .replace_partial_text(p, find, replace, None)
                .unwrap_or(0);
            if native_hits > 0 {
                replaced += native_hits;
                if native_hits >= before_occ || replace.contains(find) {
                    continue;
                }
            }
        }

        // Fallback (or remainder pass): rewrite any merged logical text lines still containing `find`
        // cleanly in-place, preserving original font encoding or embedding a Type0 Unicode fallback.
        let Ok((_, merged_lines)) = inspect_page_internal(&doc, page_id, p, false) else {
            continue;
        };
        let matching: Vec<MergedLineBlock> = merged_lines
            .into_iter()
            .filter(|lb| lb.text.contains(find))
            .collect();
        if matching.is_empty() {
            continue;
        }

        let vb = page_visible_box(&doc, page_id);
        let mut content = doc.get_and_decode_page_content(page_id)?;
        let mut pending_replacements: Vec<(MergedLineBlock, String)> = Vec::new();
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
                pending_replacements.push((lb, updated));
            }
            page_hits += occ;
        }

        if page_hits > 0 {
            content.operations = crate::page::isolate_user_space(content.operations);
            for (lb, updated) in pending_replacements {
                let raw_lines: Vec<&str> = updated
                    .split('\n')
                    .map(|s| s.trim_end_matches('\r'))
                    .collect();
                let mut preencoded_lines: Option<(Vec<Vec<u8>>, bool)> = None;
                let mut unicode_fallback: Option<crate::fonts::UnicodeFontFallback> = None;
                let font_key = if let Some(enc) =
                    encode_pdf_font_lines(&doc, page_id, &lb.font_key, &updated)
                {
                    let resources = page_resources(&doc, page_id);
                    if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
                        pd.set("Resources", Object::Dictionary(resources));
                    }
                    preencoded_lines = Some(enc);
                    lb.font_key.clone()
                } else if encode_winansi_lines_strict(&updated).is_some() {
                    ensure_edit_standard_font(
                        &mut doc,
                        page_id,
                        &lb.font_family,
                        lb.is_bold,
                        lb.is_italic,
                    )?
                } else {
                    let pref = crate::fonts::match_pdf_font_name_to_system(&lb.font_name);
                    let fb = crate::fonts::embed_unicode_fallback_text(
                        &mut doc,
                        page_id,
                        &raw_lines,
                        pref.as_deref(),
                        lb.is_bold,
                        lb.is_italic,
                    )?;
                    let fk = fb.font_key.clone();
                    unicode_fallback = Some(fb);
                    fk
                };
                let render_params = ReplacementRenderParams {
                    font_key: &font_key,
                    font_family: &lb.font_family,
                    bold: lb.is_bold,
                    embedded_widths: None,
                    size: lb.eff_size.clamp(3.0, 144.0),
                    px: lb.x0,
                    py: lb.y_baseline,
                    anchor_x1: lb.x1,
                    page_bounds_x: (vb[0], vb[2]),
                    align: "left",
                    angle_deg: lb.angle_deg,
                    color: lb.color,
                    highlight_color: None,
                    underline: false,
                    strikethrough: false,
                    script: "normal",
                    letter_spacing: 0.0,
                    line_height: 1.2,
                    new_text: &updated,
                };
                if let Some(fb) = unicode_fallback.as_ref() {
                    append_unicode_fallback_ops(&mut content.operations, &render_params, fb);
                } else {
                    let pre = preencoded_lines
                        .as_ref()
                        .map(|(lines, is_hex)| (lines.as_slice(), *is_hex));
                    append_replacement_text_ops_encoded(
                        &mut content.operations,
                        &render_params,
                        pre,
                    );
                }
            }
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

    let dyn_img = image::open(new_image_path)?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if w == 0 || h == 0 {
        return Err(PdfError::InvalidInput("Image has zero dimensions".into()));
    }
    let has_transparency = dyn_img.color().has_alpha() && rgba.pixels().any(|px| px[3] < 255);

    let target_obj_id = {
        let res_dict = page_resources(&doc, page_id);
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

    if has_transparency {
        use flate2::{Compression, write::ZlibEncoder};
        use std::io::Write;
        let mut rgb_raw = Vec::with_capacity((w * h * 3) as usize);
        let mut alpha_raw = Vec::with_capacity((w * h) as usize);
        for px in rgba.pixels() {
            rgb_raw.extend_from_slice(&[px[0], px[1], px[2]]);
            alpha_raw.push(px[3]);
        }
        let mut rgb_enc = ZlibEncoder::new(Vec::new(), Compression::default());
        rgb_enc.write_all(&rgb_raw)?;
        let rgb_compressed = rgb_enc.finish()?;
        let mut alpha_enc = ZlibEncoder::new(Vec::new(), Compression::default());
        alpha_enc.write_all(&alpha_raw)?;
        let alpha_compressed = alpha_enc.finish()?;

        let smask_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => w as i64,
                "Height" => h as i64,
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8,
                "Filter" => "FlateDecode",
            },
            alpha_compressed,
        ));
        let new_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w as i64,
            "Height" => h as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "FlateDecode",
            "SMask" => smask_id,
        };
        doc.objects.insert(
            target_obj_id,
            Object::Stream(Stream::new(new_dict, rgb_compressed)),
        );
    } else {
        let rgb = dyn_img.to_rgb8();
        let mut jpeg = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut jpeg, 88);
        enc.encode(&rgb, w, h, ColorType::Rgb8.into())?;

        // Rebuilding the stream dictionary drops any stale /SMask from an earlier PNG.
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
    }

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
