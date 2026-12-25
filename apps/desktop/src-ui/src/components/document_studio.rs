use crate::components::organize_grid_view::OrganizeGridView;
use crate::components::signature_modal::SignatureModal;
use crate::i18n::use_i18n;
use crate::icons::*;
use crate::tauri_api::{
    self, BookmarkItem, CompareReport, CropMargins, EditableImageBlock, EditableTextBlock,
    FormFieldInfo, HeaderFooterConfig, NormPoint, NormalizedRect, PageEditableContent,
    PageTransform, PdfSummary, PreflightReport, RenderedPage, RgbColor, SearchHit, SignatureInfo,
    SystemFontFamily, format_bytes, hex_to_rgb, rgb_to_hex,
};
use crate::types::{OpenTab, OrganizeGridItem, StatusKind};
use leptos::prelude::*;
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioToolId {
    Summary,
    Export,
    Edit,
    AddText,
    InsertImage,
    Combine,
    Organize,
    Burst,
    Comment,
    Highlight,
    Draw,
    Sign,
    Forms,
    Compress,
    Crop,
    InsertBlank,
    InsertFromFile,
    ScanPage,
    Bates,
    Watermark,
    Stamp,
    Compare,
    Preflight,
    Bookmarks,
    Protect,
    Unlock,
    Redact,
    Sanitize,
    Text,
}

impl StudioToolId {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "summary" => Some(Self::Summary),
            "export" | "export_docx" | "export_md" | "export_html" | "export_images" => {
                Some(Self::Export)
            }
            "edit" => Some(Self::Edit),
            "add_text" => Some(Self::AddText),
            "insert_image" => Some(Self::InsertImage),
            "combine" => Some(Self::Combine),
            "organize" => Some(Self::Organize),
            "burst" | "split" => Some(Self::Burst),
            "comment" => Some(Self::Comment),
            "highlight" => Some(Self::Highlight),
            "draw" => Some(Self::Draw),
            "sign" => Some(Self::Sign),
            "forms" => Some(Self::Forms),
            "compress" => Some(Self::Compress),
            "crop" => Some(Self::Crop),
            "insert_blank" => Some(Self::InsertBlank),
            "insert_from_file" => Some(Self::InsertFromFile),
            "scan_page" => Some(Self::ScanPage),
            "bates" => Some(Self::Bates),
            "watermark" => Some(Self::Watermark),
            "stamp" => Some(Self::Stamp),
            "compare" => Some(Self::Compare),
            "preflight" => Some(Self::Preflight),
            "bookmarks" => Some(Self::Bookmarks),
            "protect" => Some(Self::Protect),
            "unlock" => Some(Self::Unlock),
            "redact" => Some(Self::Redact),
            "sanitize" => Some(Self::Sanitize),
            "text" => Some(Self::Text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuickMode {
    Select,
    Hand,
    EditContent,
    Comment,
    Highlight,
    Draw,
    Text,
    InsertImage,
    Sign,
    Stamp,
    Redact,
}

impl QuickMode {
    fn label(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Hand => "hand",
            Self::EditContent => "edit_content",
            Self::Comment => "comment",
            Self::Highlight => "highlight",
            Self::Draw => "draw",
            Self::Text => "text",
            Self::InsertImage => "insert_image",
            Self::Sign => "sign",
            Self::Stamp => "stamp",
            Self::Redact => "redact",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightDrawerTab {
    Thumbnails,
    Bookmarks,
    Forms,
    Signatures,
    Preflight,
    Metadata,
    Summary,
    Text,
    Search,
    TextEdit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditDock {
    Float,
    Left,
    Right,
}

const HIGHLIGHT_SWATCHES: &[&str] = &["#fef08a", "#bbf7d0", "#bae6fd", "#fbcfe8", "#fed7aa"];

const WORD_FONT_SIZES: &[f32] = &[
    6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0,
    36.0, 48.0, 72.0, 96.0, 120.0, 144.0,
];

fn step_font_size(cur: f32, up: bool) -> f32 {
    if up {
        WORD_FONT_SIZES
            .iter()
            .copied()
            .find(|&s| s > cur + 0.05)
            .unwrap_or((cur + 4.0).min(144.0))
    } else {
        WORD_FONT_SIZES
            .iter()
            .rev()
            .copied()
            .find(|&s| s < cur - 0.05)
            .unwrap_or((cur - 1.0).max(3.0))
    }
}

fn transform_case(text: &str, mode: &str) -> String {
    match mode {
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "title" => {
            let mut out = String::with_capacity(text.len());
            let mut cap = true;
            for ch in text.chars() {
                if ch.is_alphanumeric() {
                    if cap {
                        for uc in ch.to_uppercase() {
                            out.push(uc);
                        }
                        cap = false;
                    } else {
                        for lc in ch.to_lowercase() {
                            out.push(lc);
                        }
                    }
                } else {
                    out.push(ch);
                    cap = true;
                }
            }
            out
        }
        "sentence" => {
            let mut out = String::with_capacity(text.len());
            let mut cap = true;
            for ch in text.chars() {
                if ch.is_alphabetic() {
                    if cap {
                        for uc in ch.to_uppercase() {
                            out.push(uc);
                        }
                        cap = false;
                    } else {
                        for lc in ch.to_lowercase() {
                            out.push(lc);
                        }
                    }
                } else {
                    out.push(ch);
                    if matches!(ch, '.' | '!' | '?' | '\n') {
                        cap = true;
                    }
                }
            }
            out
        }
        "toggle" => text
            .chars()
            .flat_map(|c| {
                if c.is_uppercase() {
                    c.to_lowercase().collect::<Vec<_>>()
                } else {
                    c.to_uppercase().collect::<Vec<_>>()
                }
            })
            .collect(),
        _ => text.to_string(),
    }
}

fn toggle_bullet_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let all_bulleted = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with("• "));
    lines
        .into_iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else if all_bulleted {
                l.trim_start()
                    .strip_prefix("• ")
                    .unwrap_or(l)
                    .to_string()
            } else {
                format!("• {}", l.trim_start().trim_start_matches("• "))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn toggle_numbered_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    fn strip_num(s: &str) -> Option<&str> {
        let t = s.trim_start();
        let dot = t.find(". ")?;
        if dot > 0 && t[..dot].chars().all(|c| c.is_ascii_digit()) {
            Some(&t[dot + 2..])
        } else {
            None
        }
    }
    let all_num = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| strip_num(l).is_some());
    let mut n = 1usize;
    lines
        .into_iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else if all_num {
                strip_num(l).unwrap_or(l).to_string()
            } else {
                let body = strip_num(l).unwrap_or(l.trim_start());
                let out = format!("{n}. {body}");
                n += 1;
                out
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn active_stage_el(idx: usize) -> Option<web_sys::Element> {
    web_sys::window()?
        .document()?
        .get_element_by_id(&format!("pdf-page-stage-{idx}"))
}

fn format_font_size(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i32)
    } else {
        format!("{v:.1}")
    }
}

#[derive(Debug, Clone, Copy)]
struct StampPreset {
    key: &'static str,
    label: &'static str,
    color: RgbColor,
    css: &'static str,
}

const STAMP_PRESETS: &[StampPreset] = &[
    StampPreset {
        key: "stamp.approved",
        label: "APPROVED",
        color: RgbColor {
            r: 0.08,
            g: 0.58,
            b: 0.25,
        },
        css: "#15803d",
    },
    StampPreset {
        key: "stamp.confidential",
        label: "CONFIDENTIAL",
        color: RgbColor {
            r: 0.82,
            g: 0.12,
            b: 0.18,
        },
        css: "#dc2626",
    },
    StampPreset {
        key: "stamp.draft",
        label: "DRAFT",
        color: RgbColor {
            r: 0.15,
            g: 0.38,
            b: 0.85,
        },
        css: "#2563eb",
    },
    StampPreset {
        key: "stamp.paid",
        label: "PAID",
        color: RgbColor {
            r: 0.48,
            g: 0.22,
            b: 0.78,
        },
        css: "#7c3aed",
    },
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct ColorSwatch {
    css: &'static str,
    rgb: RgbColor,
}

const TEXT_COLORS: &[ColorSwatch] = &[
    ColorSwatch {
        css: "#111111",
        rgb: RgbColor {
            r: 0.07,
            g: 0.07,
            b: 0.08,
        },
    },
    ColorSwatch {
        css: "#1d4ed8",
        rgb: RgbColor {
            r: 0.11,
            g: 0.31,
            b: 0.85,
        },
    },
    ColorSwatch {
        css: "#dc2626",
        rgb: RgbColor {
            r: 0.86,
            g: 0.15,
            b: 0.15,
        },
    },
    ColorSwatch {
        css: "#15803d",
        rgb: RgbColor {
            r: 0.08,
            g: 0.50,
            b: 0.24,
        },
    },
    ColorSwatch {
        css: "#6b7280",
        rgb: RgbColor {
            r: 0.42,
            g: 0.45,
            b: 0.50,
        },
    },
    ColorSwatch {
        css: "#7c3aed",
        rgb: RgbColor {
            r: 0.49,
            g: 0.23,
            b: 0.93,
        },
    },
    ColorSwatch {
        css: "#ea580c",
        rgb: RgbColor {
            r: 0.92,
            g: 0.35,
            b: 0.05,
        },
    },
    ColorSwatch {
        css: "#ffffff",
        rgb: RgbColor {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        },
    },
];

fn parse_sig_pages(
    scope: &str,
    range_spec: &str,
    current_page: u32,
    total_pages: u32,
) -> Result<Vec<u32>, String> {
    match scope {
        "all" => Ok((1..=total_pages.max(1)).collect()),
        "range" => {
            let trimmed = range_spec.trim();
            if trimmed.eq_ignore_ascii_case("all") {
                return Ok((1..=total_pages.max(1)).collect());
            }
            let mut out = Vec::new();
            for part in trimmed.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                if let Some((a_s, b_s)) = p.split_once('-') {
                    let a = a_s
                        .trim()
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid page '{a_s}'"))?;
                    let b = b_s
                        .trim()
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid page '{b_s}'"))?;
                    let lo = a.min(b).max(1);
                    let hi = a.max(b).min(total_pages.max(1));
                    for n in lo..=hi {
                        if !out.contains(&n) {
                            out.push(n);
                        }
                    }
                } else {
                    let n = p
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid page '{p}'"))?;
                    if n == 0 || n > total_pages.max(1) {
                        return Err(format!("Page {n} out of range (1-{total_pages})"));
                    }
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
            if out.is_empty() {
                Err("Enter at least one page (e.g. 1,3-5)".to_string())
            } else {
                Ok(out)
            }
        }
        _ => Ok(vec![current_page]),
    }
}

fn family_to_css(family: &str, original_name: &str) -> String {
    match family {
        "serif" => "Georgia, 'Times New Roman', serif".to_string(),
        "mono" => "'Courier New', Consolas, monospace".to_string(),
        "sans" => "Helvetica, Arial, sans-serif".to_string(),
        "original" | "" => {
            let l = original_name.to_ascii_lowercase();
            if l.contains("times") || l.contains("serif") || l.contains("georgia") {
                "Georgia, 'Times New Roman', serif".to_string()
            } else if l.contains("courier") || l.contains("mono") || l.contains("consolas") {
                "'Courier New', Consolas, monospace".to_string()
            } else {
                "Helvetica, Arial, sans-serif".to_string()
            }
        }
        custom => {
            let esc = custom.replace('\'', "");
            format!("'{esc}', Helvetica, Arial, sans-serif")
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum DragKind {
    Move,
    ResizeNW,
    ResizeNE,
    ResizeSW,
    ResizeSE,
}

#[derive(Debug, Clone, Copy)]
struct DragInteraction {
    kind: DragKind,
    start_x: f32,
    start_y: f32,
    orig: NormalizedRect,
}

fn build_page_items(tab: &OpenTab) -> Vec<OrganizeGridItem> {
    let stamp = js_sys::Date::now() as u64;
    tab.meta
        .pages
        .iter()
        .map(|p| OrganizeGridItem {
            id: format!("pg-{}-{stamp}", p.page_number),
            source_page: p.page_number,
            rotate_delta: 0,
        })
        .collect()
}

fn strip_pdf_ext(name: &str) -> String {
    if name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(".pdf") {
        name[..name.len() - 4].to_string()
    } else {
        name.to_string()
    }
}

fn css_font_family(family: &str) -> &'static str {
    match family {
        "serif" => "'Times New Roman', Times, Georgia, serif",
        "mono" => "'Courier New', Courier, monospace",
        _ => "Helvetica, Arial, sans-serif",
    }
}

/// Measure the browser's natural width (in px at 100px font size) for a PDF text span using
/// a cached offscreen 2D canvas so `.pdf-text-span` can apply an exact `scaleX(...)` transform
/// that locks selection highlights 1:1 onto the rendered PDF glyphs at any zoom or DPI.
fn measure_text_width_at_100px(
    text: &str,
    family: &str,
    is_bold: bool,
    is_italic: bool,
) -> Option<f32> {
    thread_local! {
        static MEASURE_CTX: std::cell::RefCell<Option<web_sys::CanvasRenderingContext2d>> =
            const { std::cell::RefCell::new(None) };
    }
    MEASURE_CTX.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none()
            && let Some(doc) = web_sys::window().and_then(|w| w.document())
            && let Ok(el) = doc.create_element("canvas")
            && let Ok(canvas) = el.dyn_into::<web_sys::HtmlCanvasElement>()
            && let Ok(Some(ctx_obj)) = canvas.get_context("2d")
            && let Ok(ctx) = ctx_obj.dyn_into::<web_sys::CanvasRenderingContext2d>()
        {
            *guard = Some(ctx);
        }
        let ctx = guard.as_ref()?;
        let style = if is_italic { "italic " } else { "" };
        let weight = if is_bold { "700 " } else { "400 " };
        let font_spec = format!("{style}{weight}100px {}", css_font_family(family));
        ctx.set_font(&font_spec);
        ctx.measure_text(text).ok().map(|m| m.width() as f32)
    })
}

fn copy_to_clipboard(text: &str) -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let nav = win.navigator();
    if let Ok(clip) = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard"))
        && !clip.is_undefined()
        && !clip.is_null()
        && let Ok(write_fn) = js_sys::Reflect::get(&clip, &JsValue::from_str("writeText"))
        && let Ok(func) = write_fn.dyn_into::<js_sys::Function>()
    {
        let _ = func.call1(&clip, &JsValue::from_str(text));
        return true;
    }
    false
}

fn translation_language_for_locale(code: &str) -> &'static str {
    match code {
        "ar" => "Arabic",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "tr" => "Turkish",
        "zh" => "Chinese",
        "ja" => "Japanese",
        "hi" => "Hindi",
        _ => "English",
    }
}

#[derive(Clone)]
struct DocumentTranslationBlock {
    id: String,
    op_index: usize,
    source: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    font_size: f32,
    font_family: String,
    is_bold: bool,
    is_italic: bool,
    color_hex: String,
    detected_align: String,
    translation: Option<String>,
    error: Option<String>,
}

#[derive(Clone)]
struct DocumentTranslationImage {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone)]
struct DocumentTranslationPage {
    page_height_pt: f32,
    blocks: Vec<DocumentTranslationBlock>,
    images: Vec<DocumentTranslationImage>,
    message: Option<String>,
}

enum DocumentTranslationRowKind {
    TextRow(Vec<DocumentTranslationBlock>),
    Image(DocumentTranslationImage),
}

struct DocumentTranslationRow {
    kind: DocumentTranslationRowKind,
    gap_before: f32,
}

fn document_translation_blocks(content: &PageEditableContent) -> Vec<DocumentTranslationBlock> {
    content
        .text_blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| !block.text.trim().is_empty() && block.angle_deg.abs() < 1.0)
        .map(|(index, block)| DocumentTranslationBlock {
            id: format!("{}-{index}", block.op_index),
            op_index: block.op_index,
            source: block.text.trim().to_owned(),
            x: block.x.clamp(0.0, 1.0),
            y: block.y.clamp(0.0, 1.0),
            width: block.width.clamp(0.01, 1.0),
            height: block.height.clamp(0.001, 1.0),
            font_size: block.font_size.max(6.0),
            font_family: block.font_family.clone(),
            is_bold: block.is_bold || block.font_name.to_ascii_lowercase().contains("bold"),
            is_italic: block.is_italic
                || block.font_name.to_ascii_lowercase().contains("italic")
                || block.font_name.to_ascii_lowercase().contains("oblique"),
            color_hex: rgb_to_hex(block.color),
            detected_align: block.detected_align.clone(),
            translation: None,
            error: None,
        })
        .collect()
}

fn document_translation_images(content: &PageEditableContent) -> Vec<DocumentTranslationImage> {
    content
        .image_blocks
        .iter()
        .filter(|img| img.width > 0.01 && img.height > 0.01)
        .map(|img| DocumentTranslationImage {
            x: img.x.clamp(0.0, 0.99),
            y: img.y.clamp(0.0, 0.99),
            width: img.width.clamp(0.01, 1.0 - img.x.clamp(0.0, 0.99)),
            height: img.height.clamp(0.01, 1.0 - img.y.clamp(0.0, 0.99)),
        })
        .collect()
}

/// Group text blocks into visual rows (keeping columns and table cells separate)
/// and interleave embedded images in vertical reading order so nothing overlaps.
fn document_translation_rows(
    blocks: &[DocumentTranslationBlock],
    images: &[DocumentTranslationImage],
) -> Vec<DocumentTranslationRow> {
    let mut sorted = blocks.to_vec();
    sorted.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    let mut text_rows: Vec<(f32, f32, Vec<DocumentTranslationBlock>)> = Vec::new();
    for block in sorted {
        let should_new = text_rows
            .last()
            .is_none_or(|(row_y, _, _)| (block.y - *row_y).abs() > 0.012);
        if should_new {
            let top = block.y;
            let bottom = (block.y + block.height).min(1.0);
            text_rows.push((top, bottom, vec![block]));
        } else if let Some((row_y, row_bottom, row)) = text_rows.last_mut() {
            *row_y = row_y.min(block.y);
            *row_bottom = row_bottom.max((block.y + block.height).min(1.0));
            row.push(block);
        }
    }
    let mut items: Vec<(f32, f32, DocumentTranslationRowKind)> = text_rows
        .into_iter()
        .map(|(top, bottom, mut row)| {
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            (top, bottom, DocumentTranslationRowKind::TextRow(row))
        })
        .collect();
    for img in images {
        items.push((
            img.y,
            (img.y + img.height).min(1.0),
            DocumentTranslationRowKind::Image(img.clone()),
        ));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut previous_bottom = 0.0_f32;
    items
        .into_iter()
        .map(|(top, bottom, kind)| {
            let gap_before = (top - previous_bottom).max(0.0);
            previous_bottom = previous_bottom.max(bottom);
            DocumentTranslationRow { kind, gap_before }
        })
        .collect()
}

/// Build exact percentage grid columns and per-cell column indices so multi-column
/// layouts and table cells sit at their real PDF X positions without overlapping.
fn document_translation_row_grid(blocks: &[DocumentTranslationBlock]) -> (String, Vec<usize>) {
    let mut tracks: Vec<f32> = Vec::new();
    let mut cell_cols: Vec<usize> = Vec::with_capacity(blocks.len());
    let mut cursor = 0.0_f32;
    for (idx, block) in blocks.iter().enumerate() {
        let start = block.x.clamp(cursor, 0.98);
        let max_right = blocks
            .get(idx + 1)
            .map(|next| (next.x - 0.012).max(start + block.width.min(0.98 - start)))
            .unwrap_or(0.96);
        let width = block
            .width
            .max(0.04)
            .min((max_right - start).max(0.04))
            .min((1.0 - start).max(0.02));
        if start - cursor > 0.002 {
            tracks.push((start - cursor) * 100.0);
        }
        tracks.push(width * 100.0);
        cell_cols.push(tracks.len()); // 1-based CSS grid column index
        cursor = (start + width).min(1.0);
    }
    if 1.0 - cursor > 0.002 {
        tracks.push((1.0 - cursor) * 100.0);
    }
    let template = tracks
        .into_iter()
        .map(|pct| format!("minmax(0, {pct:.3}%)"))
        .collect::<Vec<_>>()
        .join(" ");
    (template, cell_cols)
}

#[component]
pub fn DocumentStudio(
    tab: Signal<OpenTab>,
    on_apply_edit: Callback<(String, String)>,
    on_undo: Callback<()>,
    on_redo: Callback<()>,
    on_save: Callback<()>,
    on_save_as: Callback<()>,
    on_open_path: Callback<String>,
    on_status: Callback<(StatusKind, String)>,
) -> impl IntoView {
    let i18n = use_i18n();
    let initial_tab = tab.get_untracked();
    let initial_pages = build_page_items(&initial_tab);
    let initial_split = format!("1-{}", initial_tab.meta.page_count.clamp(1, 2));

    // Layout & active mode signals
    let (left_open, set_left_open) = signal(true);
    let (active_tool, set_active_tool) = signal::<Option<StudioToolId>>(None);
    let (quick_mode, set_quick_mode) = signal(QuickMode::Select);
    let (translation_open, set_translation_open) = signal(
        tauri_api::storage_get("paperbat.translation.open").as_deref() == Some("true"),
    );
    let (translation_source, set_translation_source) = signal(String::new());
    let (translation_source_language, set_translation_source_language) = signal(
        tauri_api::storage_get("paperbat.translation.source_language")
            .unwrap_or_else(|| "Auto detect".into()),
    );
    let translation_source_ref = NodeRef::<leptos::html::Textarea>::new();
    let (translation_language, set_translation_language) = signal(
        tauri_api::storage_get("paperbat.translation.language")
            .unwrap_or_else(|| translation_language_for_locale(&i18n.code.get_untracked()).into()),
    );
    let (translation_provider, set_translation_provider) = signal(
        tauri_api::storage_get("paperbat.translation.provider").unwrap_or_else(|| "gemini".into()),
    );
    let (translation_result, set_translation_result) = signal::<Option<tauri_api::TranslationResult>>(None);
    let (translation_error, set_translation_error) = signal::<Option<String>>(None);
    let (translation_busy, set_translation_busy) = signal(false);
    let (translation_request, set_translation_request) = signal(0u64);
    let clear_translation_response = move || {
        set_translation_request.update(|id| *id = id.wrapping_add(1));
        set_translation_busy.set(false);
        set_translation_result.set(None);
        set_translation_error.set(None);
    };
    let start_translation = move || {
        set_translation_request.update(|id| *id = id.wrapping_add(1));
        let request_id = translation_request.get_untracked();
        let text = translation_source.get_untracked();
        if text.trim().is_empty() || text.len() > 12_000 {
            set_translation_busy.set(false);
            set_translation_result.set(None);
            set_translation_error.set(Some(i18n.t(
                "translation.invalid_source",
                "Enter 1 to 12,000 bytes of text to translate.",
            )));
            return;
        }
        let source_language = translation_source_language.get_untracked();
        let language = translation_language.get_untracked();
        let provider = translation_provider.get_untracked();
        set_translation_busy.set(true);
        set_translation_result.set(None);
        set_translation_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let result = tauri_api::translate_selection(&text, &source_language, &language, &provider).await;
            if translation_request.get_untracked() != request_id {
                return;
            }
            set_translation_busy.set(false);
            match result {
                Ok(value) => set_translation_result.set(Some(value)),
                Err(error) => set_translation_error.set(Some(error)),
            }
        });
    };
    // Do not auto-focus the translation textarea when the panel opens:
    // focusing it clears the user's active PDF text selection.
    let (right_tab, set_right_tab) = signal::<Option<RightDrawerTab>>(None);
    let (invert_page_dark, set_invert_page_dark) = signal(false);
    let (organize_grid_open, set_organize_grid_open) = signal(false);
    let (presentation_mode, set_presentation_mode) = signal(false);

    // Resizable left & right drawer widths (persisted in localStorage, double-click handle to reset)
    let init_left_w = tauri_api::storage_get("paperbat.studio.left_w")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.clamp(180.0, 480.0))
        .unwrap_or(252.0);
    let init_right_w = tauri_api::storage_get("paperbat.studio.right_w")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.clamp(220.0, 680.0))
        .unwrap_or(288.0);
    let (left_drawer_w, set_left_drawer_w) = signal::<f32>(init_left_w);
    let (right_drawer_w, set_right_drawer_w) = signal::<f32>(init_right_w);
    let (resizing_left, set_resizing_left) = signal(false);
    let (resizing_right, set_resizing_right) = signal(false);
    let resize_anchor = StoredValue::new_local(None::<(f32, f32)>);

    // Editable Document Properties (Ctrl+D)
    let (meta_title, set_meta_title) = signal(initial_tab.meta.title.clone().unwrap_or_default());
    let (meta_author, set_meta_author) =
        signal(initial_tab.meta.author.clone().unwrap_or_default());
    let (meta_subject, set_meta_subject) =
        signal(initial_tab.meta.subject.clone().unwrap_or_default());
    let (meta_keywords, set_meta_keywords) = signal(String::new());

    // Pages & render state
    let (pages, set_pages) = signal::<Vec<OrganizeGridItem>>(initial_pages);
    let (dirty_order, set_dirty_order) = signal(false);
    let (active_index, set_active_index) = signal::<usize>(0);
    let (zoom, set_zoom) = signal::<f32>(1.2);
    let (visual_zoom, set_visual_zoom) = signal::<f32>(1.2);
    let zoom_debounce_id = StoredValue::new_local(None::<i32>);
    let pinch_start_dist = StoredValue::new_local(None::<f64>);
    let pinch_start_zoom = StoredValue::new_local(1.2_f32);
    let (rendered_pages, set_rendered_pages) = signal::<HashMap<u32, RenderedPage>>(HashMap::new());
    let (loading_page, set_loading_page) = signal(false);
    let (thumbnails, set_thumbnails) = signal::<HashMap<u32, String>>(HashMap::new());
    let (system_fonts, set_system_fonts) = signal::<Vec<SystemFontFamily>>(Vec::new());
    let (busy, set_busy) = signal(false);
    let (document_translation_pages, set_document_translation_pages) = signal::<HashMap<u32, DocumentTranslationPage>>(HashMap::new());
    let (document_translation_show, set_document_translation_show) = signal(false);
    let (document_translation_running, set_document_translation_running) = signal(false);
    let (document_translation_cancelled, set_document_translation_cancelled) = signal(false);
    let (document_translation_progress, set_document_translation_progress) = signal((0usize, 0usize));
    let (document_translation_errors, set_document_translation_errors) = signal::<Vec<String>>(Vec::new());
    let (document_translation_error_count, set_document_translation_error_count) = signal(0usize);
    let has_document_translation_errors = move || -> bool {
        document_translation_error_count.get() > 0
    };
    let (document_translation_fallback, set_document_translation_fallback) = signal::<Option<String>>(None);
    let (document_translation_job_id, set_document_translation_job_id) = signal::<Option<String>>(None);
    let (document_translation_generation, set_document_translation_generation) = signal(0u64);
    let record_document_translation_error = move |message: String| {
        set_document_translation_error_count.update(|count| *count += 1);
        set_document_translation_errors.update(|errors| {
            if errors.len() == 8 { errors.remove(0); }
            errors.push(message);
        });
    };
    let start_document_translation = move || {
        if document_translation_running.get_untracked() { return; }
        let page_items = pages.get_untracked();
        let total = page_items.len();
        let document_id = tab.with_untracked(|t| t.meta.file_path.clone());
        let source_language = translation_source_language.get_untracked();
        let target_language = translation_language.get_untracked();
        let provider = translation_provider.get_untracked();
        let job_id = format!("{}-{}", js_sys::Date::now() as u64, (js_sys::Math::random() * 1_000_000_000.0) as u64);
        set_document_translation_generation.update(|n| *n = n.wrapping_add(1));
        let generation = document_translation_generation.get_untracked();
        set_document_translation_running.set(true);
        set_document_translation_cancelled.set(false);
        set_document_translation_show.set(true);
        set_document_translation_progress.set((0, total));
        set_document_translation_errors.set(Vec::new());
        set_document_translation_error_count.set(0);
        set_document_translation_fallback.set(None);
        set_document_translation_pages.set(HashMap::new());
        set_document_translation_job_id.set(Some(job_id.clone()));
        wasm_bindgen_futures::spawn_local(async move {
            'pages: for (page_index, item) in page_items.into_iter().enumerate() {
                if document_translation_generation.get_untracked() != generation { break; }
                let page = item.source_page;
                set_document_translation_progress.set((page_index + 1, total));
                if item.rotate_delta != 0 {
                    set_document_translation_pages.update(|map| { map.insert(page, DocumentTranslationPage {
                        page_height_pt: 841.89,
                        blocks: Vec::new(),
                        images: Vec::new(),
                        message: Some(i18n.t("translation.document_rotated", "Translation unavailable for rotated pages.")),
                    }); });
                    continue;
                }
                let content = match tauri_api::inspect_page_translation_blocks(&document_id, page).await {
                    Ok(content) => content,
                    Err(error) => {
                        if document_translation_generation.get_untracked() != generation { break; }
                        record_document_translation_error(format!("Page {page}: {error}"));
                        set_document_translation_pages.update(|map| { map.insert(page, DocumentTranslationPage {
                            page_height_pt: 841.89,
                            blocks: Vec::new(),
                            images: Vec::new(),
                            message: Some(error),
                        }); });
                        continue;
                    }
                };
                if document_translation_generation.get_untracked() != generation { break; }
                let page_height_pt = content.page_height_pt.max(1.0);
                let images = document_translation_images(&content);
                let mut blocks = document_translation_blocks(&content);
                if blocks.is_empty() {
                    set_document_translation_pages.update(|map| { map.insert(page, DocumentTranslationPage {
                        page_height_pt,
                        blocks,
                        images,
                        message: Some(i18n.t("translation.document_no_text", "No selectable text on this page.")),
                    }); });
                    continue;
                }
                let mut batches: Vec<Vec<tauri_api::TranslationBlockInput>> = Vec::new();
                let mut batch = Vec::new();
                let mut bytes = 0usize;
                for block in &mut blocks {
                    if block.source.len() > 12_000 {
                        block.error = Some(i18n.t("translation.document_block_too_long", "Text block exceeds the 12,000-byte limit."));
                        record_document_translation_error(format!("Page {page}, block {}: text is too long.", block.id));
                        continue;
                    }
                    if batch.len() == 8 || bytes + block.source.len() > 12_000 {
                        batches.push(std::mem::take(&mut batch));
                        bytes = 0;
                    }
                    bytes += block.source.len();
                    batch.push(tauri_api::TranslationBlockInput { id: block.id.clone(), text: block.source.clone() });
                }
                if !batch.is_empty() { batches.push(batch); }
                set_document_translation_pages.update(|map| { map.insert(page, DocumentTranslationPage {
                    page_height_pt,
                    blocks,
                    images,
                    message: None,
                }); });
                for batch in batches {
                    if document_translation_generation.get_untracked() != generation { break 'pages; }
                    let response = tauri_api::translate_blocks(&document_id, page, &job_id, &source_language, &target_language, &provider, &batch).await;
                    if document_translation_generation.get_untracked() != generation { break 'pages; }
                    match response {
                        Ok(results) => {
                            for result in results {
                                if let Some(reason) = result.result.as_ref().and_then(|r| r.fallback_reason.as_ref()) {
                                    set_document_translation_fallback.set(Some(reason.clone()));
                                }
                                if let Some(error) = &result.error {
                                    record_document_translation_error(format!("Page {page}, block {}: {error}", result.id));
                                }
                                set_document_translation_pages.update(|map| {
                                    if let Some(page_data) = map.get_mut(&page) {
                                        if let Some(block) = page_data.blocks.iter_mut().find(|b| b.id == result.id) {
                                            block.translation = result.result.map(|r| r.translation);
                                            block.error = result.error;
                                        }
                                    }
                                });
                            }
                        }
                        Err(error) => {
                            record_document_translation_error(format!("Page {page}: {error}"));
                            set_document_translation_pages.update(|map| {
                                if let Some(page_data) = map.get_mut(&page) {
                                    for block in &mut page_data.blocks {
                                        if batch.iter().any(|input| input.id == block.id) {
                                            block.error = Some(error.clone());
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
            }
            let _ = tauri_api::finish_translation_job(&job_id).await;
            if document_translation_generation.get_untracked() == generation {
                set_document_translation_running.set(false);
                set_document_translation_job_id.set(None);
                set_document_translation_progress.set((total, total));
            }
        });
    };
    let document_translation_context = StoredValue::new_local((
        initial_tab.meta.file_path.clone(),
        translation_source_language.get_untracked(),
        translation_language.get_untracked(),
        translation_provider.get_untracked(),
        pages.with_untracked(|list| list.iter().map(|p| (p.source_page, p.rotate_delta)).collect::<Vec<_>>()),
    ));
    Effect::new(move |_| {
        let current = (
            tab.with(|t| t.meta.file_path.clone()),
            translation_source_language.get(),
            translation_language.get(),
            translation_provider.get(),
            pages.with(|list| list.iter().map(|p| (p.source_page, p.rotate_delta)).collect::<Vec<_>>()),
        );
        if document_translation_context.get_value() != current {
            document_translation_context.set_value(current);
            set_document_translation_generation.update(|n| *n = n.wrapping_add(1));
            set_document_translation_running.set(false);
            set_document_translation_show.set(false);
            set_document_translation_pages.set(HashMap::new());
            set_document_translation_progress.set((0, 0));
            set_document_translation_fallback.set(None);
            if let Some(job_id) = document_translation_job_id.get_untracked() {
                set_document_translation_job_id.set(None);
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = tauri_api::cancel_translation_job(&job_id).await;
                });
            }
        }
    });
    let cancel_document_translation = move || {
        if let Some(job_id) = document_translation_job_id.get_untracked() {
            set_document_translation_generation.update(|n| *n = n.wrapping_add(1));
            set_document_translation_running.set(false);
            set_document_translation_cancelled.set(true);
            set_document_translation_job_id.set(None);
            wasm_bindgen_futures::spawn_local(async move {
                let _ = tauri_api::cancel_translation_job(&job_id).await;
            });
        }
    };

    // Tool configuration parameters
    let (split_spec, set_split_spec) = signal(initial_split);
    let (burst_size, set_burst_size) = signal::<u32>(1);
    let (compress_preset, set_compress_preset) = signal("balanced".to_string());
    let (export_format, set_export_format) = signal("docx".to_string());
    let (password_input, set_password_input) = signal(String::new());
    let (watermark_text, set_watermark_text) = signal("CONFIDENTIAL".to_string());
    let (watermark_opacity, set_watermark_opacity) = signal::<f32>(0.2);
    let (crop_margin_pct, set_crop_margin_pct) = signal::<u32>(5);
    let (header_text, set_header_text) = signal(String::new());
    let (footer_text, set_footer_text) = signal(String::new());
    let (include_page_nums, set_include_page_nums) = signal(true);
    let (bates_prefix, set_bates_prefix) = signal("DOC-".to_string());

    // Interactive overlays
    let (sig_modal_open, set_sig_modal_open) = signal(false);
    let (pending_sig, set_pending_sig) = signal::<Option<String>>(None);
    let (pending_sig_aspect, set_pending_sig_aspect) = signal::<Option<f32>>(None);
    let (pending_insert_image, set_pending_insert_image) = signal::<Option<String>>(None);
    let (pending_insert_image_preview, set_pending_insert_image_preview) =
        signal::<Option<String>>(None);
    let (pending_insert_image_aspect, set_pending_insert_image_aspect) =
        signal::<Option<f32>>(None);
    let (overlay_rect, set_overlay_rect) = signal(NormalizedRect {
        x: 0.54,
        y: 0.72,
        width: 0.22,
        height: 0.06,
    });
    let (text_draft, set_text_draft) = signal("Reviewed by Paperbat".to_string());
    let (text_size, set_text_size) = signal::<f32>(11.0);
    let text_drag = StoredValue::new(None::<(i32, i32, f32, f32)>);
    let note_drag = StoredValue::new(None::<(i32, i32, f32, f32)>);

    // Native print dialog state
    let (print_modal_open, set_print_modal_open) = signal(false);
    let (printers_info, set_printers_info) = signal::<Option<tauri_api::PrinterListInfo>>(None);
    let (printers_error, set_printers_error) = signal::<Option<String>>(None);
    let (print_selected_printer, set_print_selected_printer) = signal(String::new());
    let (print_page_scope, set_print_page_scope) = signal("all".to_string());
    let (print_page_range, set_print_page_range) = signal("1".to_string());
    let (print_copies, set_print_copies) = signal::<u32>(1);
    let (print_orientation, set_print_orientation) = signal("auto".to_string());
    let (print_scale_mode, set_print_scale_mode) = signal("fit".to_string());
    let (print_scale_percent, set_print_scale_percent) = signal::<u32>(100);
    let (print_margin_mm, set_print_margin_mm) = signal::<u32>(0);
    let (print_grayscale, set_print_grayscale) = signal(false);
    let (print_page_subset, set_print_page_subset) = signal("all".to_string());
    let (print_reverse_order, set_print_reverse_order) = signal(false);
    let (print_preview_idx, set_print_preview_idx) = signal::<usize>(0);
    let (print_preview_url, set_print_preview_url) = signal::<Option<String>>(None);
    let (print_dpi, set_print_dpi) = signal::<u32>(200);
    let (printing_busy, set_printing_busy) = signal(false);
    let (print_sheet_pages, set_print_sheet_pages) = signal::<Vec<String>>(Vec::new());
    let (text_family, set_text_family) = signal("sans".to_string());
    let (text_bold, set_text_bold) = signal(false);
    let (text_italic, set_text_italic) = signal(false);
    let (text_underline, set_text_underline) = signal(false);
    let (text_strikethrough, set_text_strikethrough) = signal(false);
    let (text_color_hex, set_text_color_hex) = signal("#111111".to_string());
    let (text_align, set_text_align) = signal("left".to_string());
    let (text_highlight, set_text_highlight) = signal::<Option<String>>(None);
    let (text_script, set_text_script) = signal("normal".to_string());
    let (text_pos, set_text_pos) = signal(NormPoint { x: 0.12, y: 0.15 });
    let (sig_scope, set_sig_scope) = signal("current".to_string());
    let (sig_range_input, set_sig_range_input) = signal("1".to_string());
    let (note_comment, set_note_comment) = signal("Please double-check this section.".to_string());
    let (note_pos, set_note_pos) = signal(NormPoint { x: 0.20, y: 0.22 });
    let (stamp_index, set_stamp_index) = signal::<usize>(0);

    // Freehand ink drawing
    let (ink_strokes, set_ink_strokes) = signal::<Vec<Vec<NormPoint>>>(Vec::new());
    let drawing_ink = StoredValue::new(false);
    let (ink_color, set_ink_color) = signal(TEXT_COLORS[2]);

    // Search, Summary, Compare, Bookmarks, Forms, Preflight & Extracted Text
    let (search_query, set_search_query) = signal(String::new());
    let (search_hits, set_search_hits) = signal::<Vec<SearchHit>>(Vec::new());
    let (extracted_text, set_extracted_text) = signal::<Option<String>>(None);
    let (summary, set_summary) = signal::<Option<PdfSummary>>(None);
    let (compare_report, set_compare_report) = signal::<Option<CompareReport>>(None);
    let (bookmarks, set_bookmarks) = signal::<Option<Vec<BookmarkItem>>>(None);
    let (form_fields, set_form_fields) = signal::<Option<Vec<FormFieldInfo>>>(None);
    let (form_draft, set_form_draft) = signal::<HashMap<String, String>>(HashMap::new());
    let (signatures_info, set_signatures_info) = signal::<Option<Vec<SignatureInfo>>>(None);
    let (preflight, set_preflight) = signal::<Option<PreflightReport>>(None);

    // In-place Edit Mode state
    let (editable_content, set_editable_content) = signal::<Option<PageEditableContent>>(None);
    let (selected_text_block, set_selected_text_block) = signal::<Option<EditableTextBlock>>(None);
    let (selected_image_block, set_selected_image_block) =
        signal::<Option<EditableImageBlock>>(None);
    let (edit_block_value, set_edit_block_value) = signal(String::new());
    let (edit_block_font_size, set_edit_block_font_size) = signal::<f32>(12.0);
    let (edit_block_font_family, set_edit_block_font_family) = signal("original".to_string());
    let (edit_block_bold, set_edit_block_bold) = signal(false);
    let (edit_block_italic, set_edit_block_italic) = signal(false);
    let (edit_block_underline, set_edit_block_underline) = signal(false);
    let (edit_block_strikethrough, set_edit_block_strikethrough) = signal(false);
    let (edit_block_color_hex, set_edit_block_color_hex) = signal("#141418".to_string());
    let (edit_block_align, set_edit_block_align) = signal("left".to_string());
    let (edit_block_align_explicit, set_edit_block_align_explicit) = signal(false);
    let (edit_block_highlight, set_edit_block_highlight) = signal::<Option<String>>(None);
    let (edit_block_script, set_edit_block_script) = signal("normal".to_string());
    let (edit_block_letter_spacing, set_edit_block_letter_spacing) = signal::<f32>(0.0);
    let (edit_block_line_height, set_edit_block_line_height) = signal::<f32>(1.2);
    let init_dock = match tauri_api::storage_get("paperbat.studio.edit_dock").as_deref() {
        Some("left") => EditDock::Left,
        Some("right") => EditDock::Right,
        _ => EditDock::Float,
    };
    let (edit_dock, set_edit_dock) = signal(init_dock);
    let (edit_block_pos_override, set_edit_block_pos_override) = signal::<Option<(f32, f32)>>(None);
    let (popover_offset, set_popover_offset) = signal::<(f32, f32)>((0.0, 0.0));
    let popover_drag = StoredValue::new(None::<(i32, i32, f32, f32)>);
    let bbox_drag = StoredValue::new(None::<(i32, i32, f32, f32)>);
    let (find_text_val, set_find_text_val) = signal(String::new());
    let (replace_text_val, set_replace_text_val) = signal(String::new());

    // DOM refs & non-reactive tracking values
    let search_input_ref = NodeRef::<leptos::html::Input>::new();
    let page_jump_ref = NodeRef::<leptos::html::Input>::new();
    let viewer_ref = NodeRef::<leptos::html::Div>::new();
    let drag_interaction = StoredValue::new(None::<DragInteraction>);
    let hand_pan_origin = StoredValue::new(None::<(i32, i32, i32, i32)>);
    let last_wheel_flip_ms = StoredValue::new(0.0_f64);
    let programmatic_scroll_until = StoredValue::new(0.0_f64);

    let set_dock_mode = move |next: EditDock| {
        set_edit_dock.set(next);
        let key = match next {
            EditDock::Left => {
                set_left_open.set(true);
                if right_tab.get_untracked() == Some(RightDrawerTab::TextEdit) {
                    set_right_tab.set(None);
                }
                "left"
            }
            EditDock::Right => {
                set_right_tab.set(Some(RightDrawerTab::TextEdit));
                "right"
            }
            EditDock::Float => {
                if right_tab.get_untracked() == Some(RightDrawerTab::TextEdit) {
                    set_right_tab.set(None);
                }
                set_popover_offset.set((0.0, 0.0));
                "float"
            }
        };
        tauri_api::storage_set("paperbat.studio.edit_dock", key);
    };

    let scroll_to_page = move |idx: usize| {
        set_active_index.set(idx);
        if !presentation_mode.get_untracked() {
            programmatic_scroll_until.set_value(js_sys::Date::now() + 250.0);
            if let Some(el) = active_stage_el(idx) {
                el.scroll_into_view();
            }
        } else if let Some(el) = viewer_ref.get_untracked() {
            el.set_scroll_top(0);
        }
    };

    // Load installed OS font families once for the Word-ribbon font dropdown
    Effect::new(move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(list) = tauri_api::list_system_fonts().await {
                set_system_fonts.try_set(list);
            }
        });
    });

    let last_tab_id = StoredValue::new(initial_tab.id.clone());
    let last_file_path = StoredValue::new(initial_tab.meta.file_path.clone());
    let last_initial_tool = StoredValue::new((String::new(), None::<String>, 0u64));
    let render_gen = StoredValue::new(0u64);
    let inspect_gen = StoredValue::new(0u64);
    let thumb_gen = StoredValue::new(0u64);

    // Derived active page item & source page
    let current_source_page = Signal::derive(move || {
        let idx = active_index.get();
        pages
            .with(|list| list.get(idx).map(|p| p.source_page))
            .unwrap_or(1)
    });

    let current_rotate_delta = Signal::derive(move || {
        let idx = active_index.get();
        pages
            .with(|list| list.get(idx).map(|p| p.rotate_delta))
            .unwrap_or(0)
    });

    let active_page_dims_pt = move || -> (f32, f32) {
        let src_page = current_source_page.get_untracked();
        let rot_delta = current_rotate_delta.get_untracked();
        let (raw_w, raw_h) = tab.with_untracked(|t| {
            t.meta
                .pages
                .iter()
                .find(|mp| mp.page_number == src_page)
                .map(|mp| (mp.width_pt.max(120.0), mp.height_pt.max(120.0)))
                .unwrap_or((595.28, 841.89))
        });
        if (rot_delta % 180).abs() == 90 {
            (raw_h, raw_w)
        } else {
            (raw_w, raw_h)
        }
    };

    let refresh_printers = move || {
        set_printers_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::list_printers().await {
                Ok(info) => {
                    let chosen = info
                        .default_printer
                        .clone()
                        .or_else(|| info.printers.first().cloned())
                        .unwrap_or_default();
                    set_print_selected_printer.try_update(|cur| {
                        if cur.is_empty() || !info.printers.contains(cur) {
                            *cur = chosen;
                        }
                    });
                    set_printers_info.try_set(Some(info));
                }
                Err(err) => {
                    set_printers_info.try_set(Some(tauri_api::PrinterListInfo {
                        default_printer: None,
                        printers: Vec::new(),
                    }));
                    set_printers_error.try_set(Some(err));
                }
            }
        });
    };

    let print_target_pages = Memo::new(move |_| {
        let total = tab.with(|t| t.meta.page_count).max(1);
        let cur = current_source_page.get().clamp(1, total);
        let scope = print_page_scope.get();
        let range = print_page_range.get();
        let subset = print_page_subset.get();
        let reverse = print_reverse_order.get();
        let mut list = match scope.as_str() {
            "current" => vec![cur],
            "range" => parse_sig_pages("range", &range, cur, total).unwrap_or_else(|_| vec![cur]),
            _ => (1..=total).collect(),
        };
        match subset.as_str() {
            "odd" => list.retain(|p| p % 2 == 1),
            "even" => list.retain(|p| p % 2 == 0),
            _ => {}
        }
        if reverse {
            list.reverse();
        }
        list
    });

    Effect::new(move |_| {
        if !print_modal_open.get() {
            return;
        }
        let targets = print_target_pages.get();
        if targets.is_empty() {
            set_print_preview_url.set(None);
            return;
        }
        let idx = print_preview_idx.get().min(targets.len() - 1);
        if idx != print_preview_idx.get_untracked() {
            set_print_preview_idx.set(idx);
        }
        let target_page = targets[idx];
        if let Some(cached) =
            rendered_pages.with_untracked(|m| m.get(&target_page).map(|r| r.data_url.clone()))
        {
            set_print_preview_url.set(Some(cached));
            return;
        }
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(r) = tauri_api::render_page(&path, target_page, 1.25).await {
                let still_wanted = print_modal_open.get_untracked()
                    && print_target_pages.with_untracked(|ts| {
                        let ci = print_preview_idx.get_untracked();
                        ts.get(ci.min(ts.len().saturating_sub(1))).copied() == Some(target_page)
                    });
                if still_wanted {
                    set_print_preview_url.try_set(Some(r.data_url));
                }
            }
        });
    });

    let open_print_modal = move || {
        let total = pages.with_untracked(Vec::len).max(1);
        set_print_page_range.set(if total == 1 {
            "1".to_string()
        } else {
            format!("1-{total}")
        });
        set_print_preview_idx.set(0);
        set_print_preview_url.set(None);
        set_print_sheet_pages.set(Vec::new());
        set_print_modal_open.set(true);
        refresh_printers();
    };

    // Helper: activate interactive quick mode
    let activate_mode = move |mode: QuickMode| {
        set_quick_mode.set(mode);
        set_selected_text_block.set(None);
        set_selected_image_block.set(None);
        match mode {
            QuickMode::Sign => set_sig_modal_open.set(true),
            QuickMode::Highlight => set_overlay_rect.set(NormalizedRect {
                x: 0.14,
                y: 0.25,
                width: 0.42,
                height: 0.045,
            }),
            QuickMode::Redact => set_overlay_rect.set(NormalizedRect {
                x: 0.14,
                y: 0.30,
                width: 0.34,
                height: 0.05,
            }),
            QuickMode::Stamp => set_overlay_rect.set(NormalizedRect {
                x: 0.56,
                y: 0.12,
                width: 0.28,
                height: 0.075,
            }),
            QuickMode::Draw => set_ink_strokes.set(Vec::new()),
            _ => {}
        }
    };

    // Helper: rotate a page in the local page list
    let rotate_page = move |idx: usize| {
        set_pages.update(|list| {
            if let Some(p) = list.get_mut(idx) {
                p.rotate_delta = (p.rotate_delta + 90) % 360;
            }
        });
        set_dirty_order.set(true);
    };

    let move_page = move |idx: usize, dir: isize| {
        let len = pages.with_untracked(Vec::len);
        let target = idx as isize + dir;
        if target < 0 || target as usize >= len {
            return;
        }
        let target = target as usize;
        set_pages.update(|list| {
            list.swap(idx, target);
        });
        set_active_index.set(target);
        set_dirty_order.set(true);
    };

    let delete_page = move |idx: usize| {
        let len = pages.with_untracked(Vec::len);
        if len <= 1 {
            return;
        }
        set_pages.update(|list| {
            if idx < list.len() {
                list.remove(idx);
            }
        });
        set_active_index.update(|c| {
            let max_idx = len.saturating_sub(2);
            if *c > max_idx {
                *c = max_idx;
            }
        });
        set_dirty_order.set(true);
    };

    Effect::new(move |_| {
        let current = tab.get();
        let tab_changed = current.id != last_tab_id.get_value();
        let path = current.meta.file_path.clone();
        if tab_changed || path != last_file_path.get_value() {
            last_tab_id.set_value(current.id.clone());
            last_file_path.set_value(path);
            let new_pages = build_page_items(&current);
            let page_count = current.meta.page_count;
            set_pages.set(new_pages);
            set_dirty_order.set(false);
            if tab_changed {
                set_active_index.set(0);
                set_rendered_pages.set(HashMap::new());
                set_search_hits.set(Vec::new());
                set_compare_report.set(None);
                set_meta_title.set(current.meta.title.clone().unwrap_or_default());
                set_meta_author.set(current.meta.author.clone().unwrap_or_default());
                set_meta_subject.set(current.meta.subject.clone().unwrap_or_default());
                set_meta_keywords.set(String::new());
                set_pending_sig.set(None);
                set_pending_sig_aspect.set(None);
                set_pending_insert_image.set(None);
                set_pending_insert_image_preview.set(None);
                set_pending_insert_image_aspect.set(None);
                set_organize_grid_open.set(false);
            } else {
                set_active_index.update(|cur| {
                    let max_idx = (page_count as usize).saturating_sub(1);
                    if *cur > max_idx {
                        *cur = max_idx;
                    }
                });
            }
            set_thumbnails.set(HashMap::new());
            set_extracted_text.set(None);
            set_summary.set(None);
            set_bookmarks.set(None);
            set_form_fields.set(None);
            set_form_draft.set(HashMap::new());
            set_signatures_info.set(None);
            set_preflight.set(None);
            set_ink_strokes.set(Vec::new());
            set_editable_content.set(None);
            set_selected_text_block.set(None);
            set_selected_image_block.set(None);
            set_edit_block_pos_override.set(None);
            set_popover_offset.set((0.0, 0.0));
            set_split_spec.set(format!("1-{}", page_count.clamp(1, 2)));
        }

        // React to initial_tool routed from Home / AllToolsView / Command Palette
        let tool_key = (
            current.id.clone(),
            current.initial_tool.clone(),
            current.initial_tool_seq,
        );
        if tool_key != last_initial_tool.get_value() {
            last_initial_tool.set_value(tool_key);
            if let Some(tool_name) = current.initial_tool.as_deref()
                && let Some(tool) = StudioToolId::from_name(tool_name)
            {
                set_active_tool.set(Some(tool));
                set_left_open.set(true);
                match tool {
                    StudioToolId::Organize => set_organize_grid_open.set(true),
                    StudioToolId::Sign => {
                        set_quick_mode.set(QuickMode::Sign);
                        set_sig_modal_open.set(true);
                    }
                    StudioToolId::Edit => set_quick_mode.set(QuickMode::EditContent),
                    StudioToolId::AddText => set_quick_mode.set(QuickMode::Text),
                    StudioToolId::Comment => set_quick_mode.set(QuickMode::Comment),
                    StudioToolId::Draw => set_quick_mode.set(QuickMode::Draw),
                    StudioToolId::Redact => {
                        set_quick_mode.set(QuickMode::Redact);
                        set_overlay_rect.set(NormalizedRect {
                            x: 0.14,
                            y: 0.30,
                            width: 0.34,
                            height: 0.05,
                        });
                    }
                    StudioToolId::Stamp => {
                        set_quick_mode.set(QuickMode::Stamp);
                        set_overlay_rect.set(NormalizedRect {
                            x: 0.56,
                            y: 0.12,
                            width: 0.28,
                            height: 0.075,
                        });
                    }
                    StudioToolId::Export => match tool_name {
                        "export_md" => set_export_format.set("md".to_string()),
                        "export_html" => set_export_format.set("html".to_string()),
                        "export_images" => set_export_format.set("png".to_string()),
                        _ => set_export_format.set("docx".to_string()),
                    },
                    StudioToolId::Highlight => {
                        set_quick_mode.set(QuickMode::Highlight);
                        set_overlay_rect.set(NormalizedRect {
                            x: 0.14,
                            y: 0.30,
                            width: 0.34,
                            height: 0.05,
                        });
                    }
                    StudioToolId::InsertBlank => {
                        let path = current.meta.file_path.clone();
                        let after = current_source_page.get_untracked();
                        set_busy.set(true);
                        wasm_bindgen_futures::spawn_local(async move {
                            match tauri_api::create_temp_output("blank").await {
                                Ok(out) => {
                                    match tauri_api::insert_blank_page(&path, after, &out).await {
                                        Ok(_) => on_apply_edit.run((
                                            out,
                                            i18n.tf(
                                                "studio.status.blank_inserted",
                                                "Inserted blank A4 page after page {page}",
                                                &[("page", &after.to_string())],
                                            ),
                                        )),
                                        Err(err) => on_status.run((StatusKind::Err, err)),
                                    }
                                }
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::InsertFromFile => {
                        let path = current.meta.file_path.clone();
                        let after = current_source_page.get_untracked();
                        wasm_bindgen_futures::spawn_local(async move {
                            let Some(src_file) = tauri_api::pick_insertable_file().await else {
                                return;
                            };
                            set_busy.try_set(true);
                            match tauri_api::create_temp_output("insert_file").await {
                                Ok(out) => {
                                    match tauri_api::insert_file_pages(&path, &src_file, after, &out)
                                        .await
                                    {
                                        Ok(count) => on_apply_edit.run((
                                            out,
                                            i18n.tf(
                                                "studio.status.file_inserted",
                                                "Inserted {count} page(s) after page {page}",
                                                &[
                                                    ("count", &count.to_string()),
                                                    ("page", &after.to_string()),
                                                ],
                                            ),
                                        )),
                                        Err(err) => on_status.run((StatusKind::Err, err)),
                                    }
                                }
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::ScanPage => {
                        let path = current.meta.file_path.clone();
                        let after = current_source_page.get_untracked();
                        set_busy.set(true);
                        on_status.run((
                            StatusKind::Idle,
                            i18n.t("scan.scanning", "Opening scanner..."),
                        ));
                        wasm_bindgen_futures::spawn_local(async move {
                            match tauri_api::create_temp_output("scan_insert").await {
                                Ok(out) => {
                                    match tauri_api::scan_insert_page(&path, after, &out).await {
                                        Ok(count) => on_apply_edit.run((
                                            out,
                                            i18n.tf(
                                                "studio.status.scan_inserted",
                                                "Scanned and inserted {count} page(s) after page {page}",
                                                &[
                                                    ("count", &count.to_string()),
                                                    ("page", &after.to_string()),
                                                ],
                                            ),
                                        )),
                                        Err(err) => {
                                            on_status.run(tauri_api::format_scan_error(&i18n, &err))
                                        }
                                    }
                                }
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::InsertImage => {
                        let (page_w, page_h) = active_page_dims_pt();
                        wasm_bindgen_futures::spawn_local(async move {
                            let Some(img_path) = tauri_api::pick_single_image().await else {
                                return;
                            };
                            let (preview_url, rect, aspect) = match tauri_api::read_image_preview(&img_path).await {
                                Ok(dto) => {
                                    let aspect = (dto.width as f32 / dto.height.max(1) as f32).clamp(0.15, 8.0);
                                    let mut w_pt = (page_w * 0.36).clamp(80.0, 260.0);
                                    let mut h_pt = w_pt / aspect;
                                    let max_h_pt = (page_h * 0.30).clamp(60.0, 240.0);
                                    if h_pt > max_h_pt {
                                        h_pt = max_h_pt;
                                        w_pt = h_pt * aspect;
                                    }
                                    let wn = (w_pt / page_w).clamp(0.04, 0.72);
                                    let hn = (h_pt / page_h).clamp(0.03, 0.72);
                                    (
                                        Some(dto.data_url),
                                        NormalizedRect {
                                            x: ((1.0 - wn) * 0.5).max(0.0),
                                            y: ((1.0 - hn) * 0.5).max(0.0),
                                            width: wn,
                                            height: hn,
                                        },
                                        Some(aspect),
                                    )
                                }
                                Err(_) => (
                                    None,
                                    NormalizedRect {
                                        x: 0.25,
                                        y: 0.25,
                                        width: 0.35,
                                        height: 0.25,
                                    },
                                    None,
                                ),
                            };
                            set_pending_insert_image.try_set(Some(img_path));
                            set_pending_insert_image_preview.try_set(preview_url);
                            set_pending_insert_image_aspect.try_set(aspect);
                            set_overlay_rect.try_set(rect);
                            set_quick_mode.try_set(QuickMode::InsertImage);
                        });
                    }
                    StudioToolId::Compare => {
                        let path = current.meta.file_path.clone();
                        let page = current_source_page.get_untracked();
                        wasm_bindgen_futures::spawn_local(async move {
                            let Some(other) = tauri_api::pick_open_pdf().await else {
                                return;
                            };
                            set_busy.try_set(true);
                            match tauri_api::compare_pdfs(&path, &other, page).await {
                                Ok(rep) => {
                                    let msg = i18n.tf(
                                        "studio.status.compared",
                                        "Compared page {page}: {pct}% visual change.",
                                        &[
                                            ("page", &rep.page_number.to_string()),
                                            ("pct", &format!("{:.2}", rep.diff_pixel_percent)),
                                        ],
                                    );
                                    set_compare_report.try_set(Some(rep));
                                    on_status.run((StatusKind::Ok, msg));
                                }
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::Sanitize => {
                        let path = current.meta.file_path.clone();
                        set_busy.set(true);
                        wasm_bindgen_futures::spawn_local(async move {
                            match tauri_api::create_temp_output("sanitize").await {
                                Ok(out) => match tauri_api::sanitize_metadata(&path, &out).await {
                                    Ok(_) => on_apply_edit.run((
                                        out,
                                        i18n.t(
                                            "studio.status.sanitized",
                                            "Sanitized hidden metadata",
                                        ),
                                    )),
                                    Err(err) => on_status.run((StatusKind::Err, err)),
                                },
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::Text => {
                        let path = current.meta.file_path.clone();
                        set_busy.set(true);
                        wasm_bindgen_futures::spawn_local(async move {
                            match tauri_api::extract_text(&path, None).await {
                                Ok(text) => {
                                    let len = text.len();
                                    set_extracted_text.try_set(Some(text));
                                    set_right_tab.try_set(Some(RightDrawerTab::Text));
                                    on_status.run((
                                        StatusKind::Ok,
                                        i18n.tf(
                                            "studio.status.extracted_chars",
                                            "Extracted {count} characters.",
                                            &[("count", &len.to_string())],
                                        ),
                                    ));
                                }
                                Err(err) => on_status.run((StatusKind::Err, err)),
                            }
                            set_busy.try_set(false);
                        });
                    }
                    StudioToolId::Forms => set_right_tab.set(Some(RightDrawerTab::Forms)),
                    StudioToolId::Bookmarks => set_right_tab.set(Some(RightDrawerTab::Bookmarks)),
                    StudioToolId::Preflight => set_right_tab.set(Some(RightDrawerTab::Preflight)),
                    StudioToolId::Summary => set_right_tab.set(Some(RightDrawerTab::Summary)),
                    _ => {}
                }
            }
        }
    });

    // Eagerly preload and render all pages in priority order around active_index
    // whenever the document file path, page list length, or zoom changes.
    Effect::new(move |_| {
        let path = tab.with(|t| t.meta.file_path.clone());
        let page_nums: Vec<u32> = pages.with(|list| list.iter().map(|p| p.source_page).collect());
        let scale = zoom.get();
        let my_gen = render_gen.get_value().wrapping_add(1);
        render_gen.set_value(my_gen);
        set_loading_page.set(rendered_pages.with_untracked(HashMap::is_empty));

        let mut unique_pages: Vec<u32> = Vec::with_capacity(page_nums.len());
        for p in &page_nums {
            if !unique_pages.contains(p) {
                unique_pages.push(*p);
            }
        }
        let anchor_src = current_source_page.get_untracked();
        let anchor_pos = unique_pages
            .iter()
            .position(|&p| p == anchor_src)
            .unwrap_or(0);
        let mut order: Vec<u32> = Vec::with_capacity(unique_pages.len());
        if !unique_pages.is_empty() {
            order.push(unique_pages[anchor_pos]);
            let mut offset = 1usize;
            while order.len() < unique_pages.len() {
                if anchor_pos + offset < unique_pages.len() {
                    order.push(unique_pages[anchor_pos + offset]);
                }
                if anchor_pos >= offset {
                    order.push(unique_pages[anchor_pos - offset]);
                }
                offset += 1;
            }
        }

        wasm_bindgen_futures::spawn_local(async move {
            for (i, pnum) in order.into_iter().enumerate() {
                if render_gen.try_get_value() != Some(my_gen) {
                    return;
                }
                match tauri_api::render_page(&path, pnum, scale).await {
                    Ok(res) => {
                        if render_gen.try_get_value() != Some(my_gen) {
                            return;
                        }
                        set_rendered_pages.try_update(|map| {
                            map.insert(pnum, res);
                        });
                        if i == 0 {
                            set_loading_page.try_set(false);
                        }
                    }
                    Err(err) => {
                        if i == 0 && render_gen.try_get_value() == Some(my_gen) {
                            set_loading_page.try_set(false);
                            on_status.run((
                                StatusKind::Err,
                                i18n.tf(
                                    "studio.status.render_failed",
                                    "Render failed: {err}",
                                    &[("err", &err)],
                                ),
                            ));
                        }
                    }
                }
            }
            if render_gen.try_get_value() == Some(my_gen) {
                set_loading_page.try_set(false);
            }
        });
    });

    // Always inspect page text & image objects on load so text is immediately mouse-selectable
    // in Select mode AND ready for instant click-to-edit in Edit PDF Content mode.
    Effect::new(move |_| {
        let mode = quick_mode.get();
        let path = tab.with(|t| t.meta.file_path.clone());
        let page_num = current_source_page.get();
        let my_gen = inspect_gen.get_value().wrapping_add(1);
        inspect_gen.set_value(my_gen);
        set_selected_text_block.set(None);
        set_selected_image_block.set(None);

        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::inspect_page_elements(&path, page_num).await {
                Ok(res) => {
                    if inspect_gen.try_get_value() != Some(my_gen) {
                        return;
                    }
                    set_editable_content.try_set(Some(res));
                }
                Err(err) => {
                    if inspect_gen.try_get_value() == Some(my_gen) && mode == QuickMode::EditContent
                    {
                        on_status.run((
                            StatusKind::Err,
                            i18n.tf(
                                "studio.status.inspect_failed",
                                "Could not inspect page content: {err}",
                                &[("err", &err)],
                            ),
                        ));
                    }
                }
            }
        });
    });

    // Lazy-load thumbnails when Thumbnail drawer or Organize Grid opens
    Effect::new(move |_| {
        let rtab = right_tab.get();
        let grid_open = organize_grid_open.get();
        let (path, page_count) = tab.with(|t| (t.meta.file_path.clone(), t.meta.page_count));
        if rtab != Some(RightDrawerTab::Thumbnails) && !grid_open {
            return;
        }
        let my_gen = thumb_gen.get_value().wrapping_add(1);
        thumb_gen.set_value(my_gen);
        let cap = page_count.min(40);

        wasm_bindgen_futures::spawn_local(async move {
            for p in 1..=cap {
                if thumb_gen.try_get_value() != Some(my_gen) {
                    return;
                }
                if thumbnails
                    .try_with_untracked(|m| m.contains_key(&p))
                    .unwrap_or(true)
                {
                    continue;
                }
                if let Ok(t) = tauri_api::render_page(&path, p, 0.34).await {
                    if thumb_gen.try_get_value() != Some(my_gen) {
                        return;
                    }
                    set_thumbnails.try_update(|m| {
                        m.insert(p, t.data_url);
                    });
                }
            }
        });
    });

    // Auto-load right drawer inspector data (Bookmarks, Forms, Preflight, Summary)
    Effect::new(move |_| {
        let rtab = right_tab.get();
        let path = tab.with(|t| t.meta.file_path.clone());
        match rtab {
            Some(RightDrawerTab::Bookmarks) if bookmarks.with_untracked(Option::is_none) => {
                wasm_bindgen_futures::spawn_local(async move {
                    match tauri_api::list_bookmarks(&path).await {
                        Ok(list) => {
                            set_bookmarks.try_set(Some(list));
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                });
            }
            Some(RightDrawerTab::Forms) if form_fields.with_untracked(Option::is_none) => {
                wasm_bindgen_futures::spawn_local(async move {
                    match tauri_api::list_form_fields(&path).await {
                        Ok(fields) => {
                            let mut init = HashMap::new();
                            for f in &fields {
                                init.insert(f.name.clone(), f.value.clone());
                            }
                            set_form_draft.try_set(init);
                            set_form_fields.try_set(Some(fields));
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                });
            }
            Some(RightDrawerTab::Signatures) if signatures_info.with_untracked(Option::is_none) => {
                wasm_bindgen_futures::spawn_local(async move {
                    match tauri_api::inspect_signatures(&path).await {
                        Ok(list) => {
                            set_signatures_info.try_set(Some(list));
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                });
            }
            Some(RightDrawerTab::Preflight) if preflight.with_untracked(Option::is_none) => {
                wasm_bindgen_futures::spawn_local(async move {
                    match tauri_api::preflight_audit(&path).await {
                        Ok(rep) => {
                            set_preflight.try_set(Some(rep));
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                });
            }
            Some(RightDrawerTab::Summary) if summary.with_untracked(Option::is_none) => {
                wasm_bindgen_futures::spawn_local(async move {
                    match tauri_api::summarize_pdf(&path, 5).await {
                        Ok(sum) => {
                            set_summary.try_set(Some(sum));
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                });
            }
            _ => {}
        }
    });

    // Keyboard shortcuts scoped to DocumentStudio (cleaned up cleanly on unmount)
    let key_handle =
        window_event_listener(leptos::ev::keydown, move |e: web_sys::KeyboardEvent| {
            let tag = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .map(|el| el.tag_name())
                .unwrap_or_default();
            let typing = tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT";
            let ctrl = e.ctrl_key() || e.meta_key();
            let key = e.key();

            if ctrl && key.eq_ignore_ascii_case("f") {
                e.prevent_default();
                if let Some(el) = search_input_ref.get_untracked() {
                    let _ = el.focus();
                }
                return;
            }
            if ctrl && e.shift_key() && (key == "=" || key == "+") {
                e.prevent_default();
                rotate_page(active_index.get_untracked());
                return;
            }
            if ctrl && e.shift_key() && (key == "-" || key == "_") {
                e.prevent_default();
                let idx = active_index.get_untracked();
                set_pages.update(|list| {
                    if let Some(p) = list.get_mut(idx) {
                        p.rotate_delta = (p.rotate_delta + 270) % 360;
                    }
                });
                set_dirty_order.set(true);
                return;
            }
            if ctrl && (key == "=" || key == "+") {
                e.prevent_default();
                set_zoom.update(|z| {
                    let snapped = (*z * 10.0).round() / 10.0;
                    *z = (snapped + 0.10).clamp(0.3, 4.0);
                });
                return;
            }
            if ctrl && key == "-" {
                e.prevent_default();
                set_zoom.update(|z| {
                    let snapped = (*z * 10.0).round() / 10.0;
                    *z = (snapped - 0.10).clamp(0.3, 4.0);
                });
                return;
            }
            if key == "F11" || (ctrl && key.eq_ignore_ascii_case("l")) {
                e.prevent_default();
                let next_pres = !presentation_mode.get_untracked();
                set_presentation_mode.set(next_pres);
                if next_pres {
                    set_left_open.set(false);
                    set_right_tab.set(None);
                } else {
                    set_left_open.set(true);
                }
                wasm_bindgen_futures::spawn_local(async {
                    let _ = tauri_api::toggle_fullscreen().await;
                });
                return;
            }
            if ctrl && key.eq_ignore_ascii_case("p") {
                e.prevent_default();
                open_print_modal();
                return;
            }
            if ctrl && key.eq_ignore_ascii_case("d") {
                e.prevent_default();
                set_right_tab.update(|t| {
                    *t = if *t == Some(RightDrawerTab::Metadata) {
                        None
                    } else {
                        Some(RightDrawerTab::Metadata)
                    };
                });
                return;
            }
            if ctrl && e.shift_key() && key.eq_ignore_ascii_case("n") {
                e.prevent_default();
                if let Some(el) = page_jump_ref.get_untracked() {
                    let _ = el.focus();
                    el.select();
                }
                return;
            }
            if ctrl && e.shift_key() && key.eq_ignore_ascii_case("r") {
                e.prevent_default();
                rotate_page(active_index.get_untracked());
                return;
            }
            if key == "F4" {
                e.prevent_default();
                set_left_open.update(|o| *o = !*o);
                return;
            }
            if key == "F8" {
                e.prevent_default();
                set_right_tab.update(|t| {
                    *t = if t.is_some() {
                        None
                    } else {
                        Some(RightDrawerTab::Thumbnails)
                    };
                });
                return;
            }
            if ctrl && key == "1" {
                e.prevent_default();
                set_zoom.set(1.0);
                return;
            }
            if ctrl && key == "2" {
                e.prevent_default();
                // Dynamic Fit Width using CSS stage dimensions (1:1 PDF points at zoom 1.0)
                let fit_w = viewer_ref
                    .get_untracked()
                    .map(|el| {
                        let vw = (el.client_width() as f32 - 56.0).max(240.0);
                        let (pw, _) = active_page_dims_pt();
                        (vw / pw).clamp(0.4, 3.0)
                    })
                    .unwrap_or(1.35);
                set_zoom.set(fit_w);
                return;
            }
            if ctrl && key == "0" {
                e.prevent_default();
                // Dynamic Fit Page using displayed (rotation-aware) PDF point dimensions
                let fit_p = viewer_ref
                    .get_untracked()
                    .map(|el| {
                        let vw = (el.client_width() as f32 - 56.0).max(240.0);
                        let vh = (el.client_height() as f32 - 48.0).max(240.0);
                        let (pw, ph) = active_page_dims_pt();
                        (vw / pw).min(vh / ph).clamp(0.4, 3.0)
                    })
                    .unwrap_or(1.15);
                set_zoom.set(fit_p);
                return;
            }
            if key == "Escape" {
                if presentation_mode.get_untracked() {
                    set_presentation_mode.set(false);
                    set_left_open.set(true);
                    wasm_bindgen_futures::spawn_local(async {
                        let _ = tauri_api::toggle_fullscreen().await;
                    });
                    return;
                }
                if print_modal_open.get_untracked() {
                    set_print_modal_open.set(false);
                    return;
                }
                set_quick_mode.set(QuickMode::Select);
                set_selected_text_block.set(None);
                set_selected_image_block.set(None);
                set_pending_sig.set(None);
                set_pending_sig_aspect.set(None);
                set_pending_insert_image.set(None);
                set_pending_insert_image_preview.set(None);
                set_pending_insert_image_aspect.set(None);
                set_ink_strokes.set(Vec::new());
                set_compare_report.set(None);
                set_organize_grid_open.set(false);
                return;
            }
            if typing || ctrl {
                return;
            }

            let page_len = pages.with_untracked(Vec::len);
            let go_next_page = || {
                let cur = active_index.get_untracked();
                if cur + 1 < page_len {
                    scroll_to_page(cur + 1);
                }
            };
            let go_prev_page = || {
                let cur = active_index.get_untracked();
                if cur > 0 {
                    scroll_to_page(cur - 1);
                }
            };

            match key.as_str() {
                "Home" => {
                    e.prevent_default();
                    scroll_to_page(0);
                }
                "End" => {
                    e.prevent_default();
                    scroll_to_page(page_len.saturating_sub(1));
                }
                "PageDown" | "ArrowRight" | "n" | "N" | "j" | "J" => {
                    e.prevent_default();
                    go_next_page();
                }
                "PageUp" | "ArrowLeft" | "p" | "P" | "k" | "K" => {
                    e.prevent_default();
                    go_prev_page();
                }
                "ArrowDown" | "Enter" => {
                    e.prevent_default();
                    if let Some(el) = viewer_ref.get_untracked() {
                        let remaining = el.scroll_height() - (el.scroll_top() + el.client_height());
                        if remaining > 6 {
                            el.set_scroll_top(el.scroll_top() + 90);
                        } else {
                            go_next_page();
                        }
                    } else {
                        go_next_page();
                    }
                }
                "ArrowUp" => {
                    e.prevent_default();
                    if let Some(el) = viewer_ref.get_untracked() {
                        if el.scroll_top() > 6 {
                            el.set_scroll_top((el.scroll_top() - 90).max(0));
                        } else {
                            go_prev_page();
                        }
                    } else {
                        go_prev_page();
                    }
                }
                " " => {
                    e.prevent_default();
                    if e.shift_key() {
                        if let Some(el) = viewer_ref.get_untracked() {
                            if el.scroll_top() > 6 {
                                let step = (el.client_height() as f32 * 0.8) as i32;
                                el.set_scroll_top((el.scroll_top() - step).max(0));
                            } else {
                                go_prev_page();
                            }
                        } else {
                            go_prev_page();
                        }
                    } else if let Some(el) = viewer_ref.get_untracked() {
                        let remaining = el.scroll_height() - (el.scroll_top() + el.client_height());
                        if remaining > 6 {
                            let step = (el.client_height() as f32 * 0.8) as i32;
                            el.set_scroll_top(el.scroll_top() + step);
                        } else {
                            go_next_page();
                        }
                    } else {
                        go_next_page();
                    }
                }
                "v" | "V" => set_quick_mode.set(QuickMode::Select),
                "h" | "H" => set_quick_mode.set(QuickMode::Hand),
                "e" | "E" => activate_mode(QuickMode::EditContent),
                "s" | "S" => activate_mode(QuickMode::Comment),
                "u" | "U" => activate_mode(QuickMode::Highlight),
                "d" | "D" => activate_mode(QuickMode::Draw),
                "t" | "T" => activate_mode(QuickMode::Text),
                _ => {}
            }
        });
    on_cleanup(move || key_handle.remove());

    // Keep visual_zoom synced whenever crisp zoom is changed via buttons or shortcuts
    Effect::new(move |_| {
        set_visual_zoom.set(zoom.get());
    });

    // Smooth 60 FPS visual pinch-zoom with 130ms debounced crisp hayro re-render
    let schedule_pinch_zoom = move |target: f32| {
        let clamped = target.clamp(0.3, 4.0);
        set_visual_zoom.set(clamped);
        if let Some(win) = web_sys::window() {
            if let Some(old_id) = zoom_debounce_id.get_value() {
                win.clear_timeout_with_handle(old_id);
            }
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                set_zoom.try_set(clamped);
            });
            if let Ok(id) = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                130,
            ) {
                zoom_debounce_id.set_value(Some(id));
            }
        }
    };

    // Windows Precision Touchpad / macOS Trackpad pinch-to-zoom + exact ±10% Ctrl+MouseWheel
    // AND smooth slide-deck wheel navigation when scrolling past the edge of a page (PowerPoint PDFs).
    if let Some(win) = web_sys::window() {
        let wheel_cb = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::WheelEvent)>::new(
            move |e: web_sys::WheelEvent| {
                let dy = e.delta_y() as f32;
                if e.ctrl_key() || e.meta_key() {
                    e.prevent_default();
                    let cur = visual_zoom.get_untracked();
                    // Discrete mouse wheel notches (deltaMode != 0 or |deltaY| >= 48) step by exact ±10%.
                    // Fine continuous deltas from precision touchpad pinch zoom smoothly.
                    let is_discrete_wheel = e.delta_mode() != 0 || dy.abs() >= 48.0;
                    let next = if is_discrete_wheel {
                        let snapped = (cur * 10.0).round() / 10.0;
                        if dy < 0.0 {
                            snapped + 0.10
                        } else if dy > 0.0 {
                            snapped - 0.10
                        } else {
                            cur
                        }
                    } else {
                        let factor = (-dy * 0.0045).exp();
                        cur * factor
                    };
                    schedule_pinch_zoom(next);
                    return;
                }
                // Non-Ctrl scroll: only flip slides at page edges in Presentation Mode;
                // normal reading uses continuous vertical scrolling across all pages.
                if !presentation_mode.get_untracked() || dy.abs() < 12.0 || organize_grid_open.get_untracked() {
                    return;
                }
                if let Some(el) = viewer_ref.get_untracked() {
                    let at_top = el.scroll_top() <= 2;
                    let at_bottom = el.scroll_top() + el.client_height() >= el.scroll_height() - 2;
                    let now = js_sys::Date::now();
                    if now - last_wheel_flip_ms.get_value() < 240.0 {
                        return;
                    }
                    let page_len = pages.with_untracked(Vec::len);
                    let cur = active_index.get_untracked();
                    if dy > 0.0 && at_bottom && cur + 1 < page_len {
                        last_wheel_flip_ms.set_value(now);
                        set_active_index.set(cur + 1);
                        el.set_scroll_top(0);
                    } else if dy < 0.0 && at_top && cur > 0 {
                        last_wheel_flip_ms.set_value(now);
                        set_active_index.set(cur - 1);
                        el.set_scroll_top(0);
                    }
                }
            },
        );
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        let _ = win.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            wheel_cb.as_ref().unchecked_ref(),
            &opts,
        );
        let wheel_cb_holder = StoredValue::new_local(Some(wheel_cb));
        on_cleanup(move || {
            let mut taken = None;
            wheel_cb_holder.update_value(|slot| {
                taken = slot.take();
            });
            if let Some(cb) = taken
                && let Some(w) = web_sys::window()
            {
                let _ = w.remove_event_listener_with_callback("wheel", cb.as_ref().unchecked_ref());
            }
            if let Some(old_id) = zoom_debounce_id.get_value()
                && let Some(w) = web_sys::window()
            {
                w.clear_timeout_with_handle(old_id);
            }
        });
    }

    // Coordinate conversion helper for active page stage
    let get_norm_point = move |client_x: i32, client_y: i32| -> Option<NormPoint> {
        let stage = active_stage_el(active_index.get_untracked())?;
        let rect = stage.get_bounding_client_rect();
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let x = ((client_x as f64 - rect.left()) / rect.width()).clamp(0.0, 1.0) as f32;
        let y = ((client_y as f64 - rect.top()) / rect.height()).clamp(0.0, 1.0) as f32;
        Some(NormPoint { x, y })
    };

    // Draggable & Corner-Resizable Overlay Pointer Handlers
    let start_overlay_drag = move |ev: leptos::ev::PointerEvent, kind: DragKind| {
        ev.stop_propagation();
        if let Some(el) = ev
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = el.set_pointer_capture(ev.pointer_id());
        }
        drag_interaction.set_value(Some(DragInteraction {
            kind,
            start_x: ev.client_x() as f32,
            start_y: ev.client_y() as f32,
            orig: overlay_rect.get_untracked(),
        }));
    };

    let move_overlay_drag = move |ev: leptos::ev::PointerEvent| {
        let Some(active) = drag_interaction.get_value() else {
            return;
        };
        let Some(stage) = active_stage_el(active_index.get_untracked()) else {
            return;
        };
        let b = stage.get_bounding_client_rect();
        if b.width() <= 0.0 || b.height() <= 0.0 {
            return;
        }
        let dx = (ev.client_x() as f32 - active.start_x) / b.width() as f32;
        let dy = (ev.client_y() as f32 - active.start_y) / b.height() as f32;
        let min_w = 0.015_f32;
        let min_h = 0.010_f32;
        let o = active.orig;
        match active.kind {
            DragKind::Move => {
                set_overlay_rect.set(NormalizedRect {
                    x: (o.x + dx).clamp(0.0, (1.0 - o.width).max(0.0)),
                    y: (o.y + dy).clamp(0.0, (1.0 - o.height).max(0.0)),
                    width: o.width,
                    height: o.height,
                });
            }
            corner => {
                let locked_norm_aspect = match quick_mode.get_untracked() {
                    QuickMode::Sign => pending_sig_aspect.get_untracked(),
                    QuickMode::InsertImage => pending_insert_image_aspect.get_untracked(),
                    _ => None,
                }
                .map(|img_aspect| {
                    let (pw, ph) = active_page_dims_pt();
                    (img_aspect * (ph / pw)).max(0.05)
                });

                let (mut x, mut y, mut w, mut h) = match corner {
                    DragKind::ResizeSE => {
                        let nw = (o.width + dx).clamp(min_w, (1.0 - o.x).max(min_w));
                        let nh = (o.height + dy).clamp(min_h, (1.0 - o.y).max(min_h));
                        (o.x, o.y, nw, nh)
                    }
                    DragKind::ResizeNW => {
                        let anchor_x = o.x + o.width;
                        let anchor_y = o.y + o.height;
                        let nw = (o.width - dx).clamp(min_w, anchor_x.max(min_w));
                        let nh = (o.height - dy).clamp(min_h, anchor_y.max(min_h));
                        (anchor_x - nw, anchor_y - nh, nw, nh)
                    }
                    DragKind::ResizeNE => {
                        let anchor_y = o.y + o.height;
                        let nw = (o.width + dx).clamp(min_w, (1.0 - o.x).max(min_w));
                        let nh = (o.height - dy).clamp(min_h, anchor_y.max(min_h));
                        (o.x, anchor_y - nh, nw, nh)
                    }
                    DragKind::ResizeSW => {
                        let anchor_x = o.x + o.width;
                        let nw = (o.width - dx).clamp(min_w, anchor_x.max(min_w));
                        let nh = (o.height + dy).clamp(min_h, (1.0 - o.y).max(min_h));
                        (anchor_x - nw, o.y, nw, nh)
                    }
                    DragKind::Move => (o.x, o.y, o.width, o.height),
                };

                if let Some(na) = locked_norm_aspect {
                    let (max_w, max_h) = match corner {
                        DragKind::ResizeSE => ((1.0 - o.x).max(min_w), (1.0 - o.y).max(min_h)),
                        DragKind::ResizeNW => ((o.x + o.width).max(min_w), (o.y + o.height).max(min_h)),
                        DragKind::ResizeNE => ((1.0 - o.x).max(min_w), (o.y + o.height).max(min_h)),
                        DragKind::ResizeSW => ((o.x + o.width).max(min_w), (1.0 - o.y).max(min_h)),
                        DragKind::Move => (1.0, 1.0),
                    };
                    let mut fit_w = w.clamp(min_w, max_w);
                    let mut fit_h = fit_w / na;
                    if fit_h > max_h {
                        fit_h = max_h;
                        fit_w = fit_h * na;
                    }
                    if fit_h < min_h {
                        fit_h = min_h;
                        fit_w = (fit_h * na).min(max_w);
                    }
                    w = fit_w;
                    h = fit_h;
                    match corner {
                        DragKind::ResizeSE => {
                            x = o.x;
                            y = o.y;
                        }
                        DragKind::ResizeNW => {
                            x = o.x + o.width - w;
                            y = o.y + o.height - h;
                        }
                        DragKind::ResizeNE => {
                            x = o.x;
                            y = o.y + o.height - h;
                        }
                        DragKind::ResizeSW => {
                            x = o.x + o.width - w;
                            y = o.y;
                        }
                        DragKind::Move => {}
                    }
                }

                set_overlay_rect.set(NormalizedRect {
                    x: x.clamp(0.0, (1.0 - w).max(0.0)),
                    y: y.clamp(0.0, (1.0 - h).max(0.0)),
                    width: w,
                    height: h,
                });
            }
        }
    };

    let end_overlay_drag = move |_: leptos::ev::PointerEvent| {
        drag_interaction.set_value(None);
    };

    let on_stage_pointer_down = move |ev: leptos::ev::PointerEvent| {
        let Some(pt) = get_norm_point(ev.client_x(), ev.client_y()) else {
            return;
        };
        match quick_mode.get_untracked() {
            QuickMode::Text => set_text_pos.set(pt),
            QuickMode::Comment => set_note_pos.set(pt),
            QuickMode::Draw => {
                if let Some(el) = ev
                    .current_target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                {
                    let _ = el.set_pointer_capture(ev.pointer_id());
                }
                drawing_ink.set_value(true);
                set_ink_strokes.update(|strokes| strokes.push(vec![pt]));
            }
            QuickMode::EditContent => {
                set_selected_text_block.set(None);
                set_selected_image_block.set(None);
            }
            QuickMode::Highlight
            | QuickMode::Redact
            | QuickMode::Stamp
            | QuickMode::Sign
            | QuickMode::InsertImage => {
                set_overlay_rect.update(|r| {
                    r.x = (pt.x - r.width * 0.5).clamp(0.0, (1.0 - r.width).max(0.0));
                    r.y = (pt.y - r.height * 0.5).clamp(0.0, (1.0 - r.height).max(0.0));
                });
            }
            QuickMode::Select | QuickMode::Hand => {}
        }
    };

    let on_stage_pointer_move = move |ev: leptos::ev::PointerEvent| {
        if quick_mode.get_untracked() != QuickMode::Draw || !drawing_ink.get_value() {
            return;
        }
        let Some(pt) = get_norm_point(ev.client_x(), ev.client_y()) else {
            return;
        };
        set_ink_strokes.update(|strokes| {
            if let Some(last) = strokes.last_mut() {
                last.push(pt);
            } else {
                strokes.push(vec![pt]);
            }
        });
    };

    let on_stage_pointer_up = move |_: leptos::ev::PointerEvent| {
        drawing_ink.set_value(false);
    };

    // -----------------------------------------------------------------------
    // All Tool Actions
    // -----------------------------------------------------------------------

    let handle_run_search = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let query = search_query.get_untracked();
        if query.trim().is_empty() {
            return;
        }
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::search_text(&path, &query).await {
                Ok(hits) => {
                    let count = hits.len();
                    if let Some(first) = hits.first() {
                        let first_page = first.page_number;
                        let found_idx = pages
                            .try_with_untracked(|list| {
                                list.iter().position(|p| p.source_page == first_page)
                            })
                            .flatten();
                        if let Some(idx) = found_idx {
                            scroll_to_page(idx);
                        }
                        on_status.run((
                            StatusKind::Ok,
                            i18n.tf(
                                "studio.status.matches",
                                "Found matches on {count} page(s).",
                                &[("count", &count.to_string())],
                            ),
                        ));
                    } else {
                        on_status.run((
                            StatusKind::Idle,
                            i18n.tf(
                                "studio.status.no_matches",
                                "No matches for \"{query}\".",
                                &[("query", &query)],
                            ),
                        ));
                    }
                    set_search_hits.try_set(hits);
                    set_right_tab.try_set(Some(RightDrawerTab::Search));
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_extract_text = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::extract_text(&path, None).await {
                Ok(text) => {
                    let len = text.len();
                    set_extracted_text.try_set(Some(text));
                    set_right_tab.try_set(Some(RightDrawerTab::Text));
                    on_status.run((
                        StatusKind::Ok,
                        i18n.tf(
                            "studio.status.extracted_chars",
                            "Extracted {count} characters.",
                            &[("count", &len.to_string())],
                        ),
                    ));
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_compare = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let page = current_source_page.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(other) = tauri_api::pick_open_pdf().await else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::compare_pdfs(&path, &other, page).await {
                Ok(rep) => {
                    let msg = i18n.tf(
                        "studio.status.compared",
                        "Compared page {page}: {pct}% visual change.",
                        &[
                            ("page", &rep.page_number.to_string()),
                            ("pct", &format!("{:.2}", rep.diff_pixel_percent)),
                        ],
                    );
                    set_compare_report.try_set(Some(rep));
                    on_status.run((StatusKind::Ok, msg));
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_export = move |_| {
        let (path, file_name) =
            tab.with_untracked(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()));
        let fmt = export_format.get_untracked();
        let stem = strip_pdf_ext(&file_name);
        wasm_bindgen_futures::spawn_local(async move {
            set_busy.try_set(true);
            let result: Result<Option<String>, String> = match fmt.as_str() {
                "docx" => {
                    if let Some(out) = tauri_api::pick_save_with_ext(
                        &format!("{stem}.docx"),
                        "Word Document",
                        "docx",
                    )
                    .await
                    {
                        tauri_api::export_docx(&path, &out).await.map(|n| {
                            Some(i18n.tf(
                                "studio.status.exported_docx",
                                "Exported {count} page(s) to editable Word (.docx) -> {out}",
                                &[("count", &n.to_string()), ("out", &out)],
                            ))
                        })
                    } else {
                        Ok(None)
                    }
                }
                "md" => {
                    if let Some(out) =
                        tauri_api::pick_save_with_ext(&format!("{stem}.md"), "Markdown", "md").await
                    {
                        tauri_api::export_markdown(&path, &out).await.map(|n| {
                            Some(i18n.tf(
                                "studio.status.exported_md",
                                "Exported {count} page(s) to Markdown -> {out}",
                                &[("count", &n.to_string()), ("out", &out)],
                            ))
                        })
                    } else {
                        Ok(None)
                    }
                }
                "html" => {
                    if let Some(out) = tauri_api::pick_save_with_ext(
                        &format!("{stem}.html"),
                        "HTML Document",
                        "html",
                    )
                    .await
                    {
                        tauri_api::export_html(&path, &out).await.map(|n| {
                            Some(i18n.tf(
                                "studio.status.exported_html",
                                "Exported {count} page(s) to HTML -> {out}",
                                &[("count", &n.to_string()), ("out", &out)],
                            ))
                        })
                    } else {
                        Ok(None)
                    }
                }
                img_fmt => {
                    if let Some(dir) = tauri_api::pick_output_dir().await {
                        tauri_api::export_images(&path, &dir, img_fmt, 150.0, None)
                            .await
                            .map(|files| {
                                Some(i18n.tf(
                                    "studio.status.exported_imgs",
                                    "Exported {count} {fmt} images to {dir}",
                                    &[
                                        ("count", &files.len().to_string()),
                                        ("fmt", &img_fmt.to_ascii_uppercase()),
                                        ("dir", &dir),
                                    ],
                                ))
                            })
                    } else {
                        Ok(None)
                    }
                }
            };
            match result {
                Ok(Some(msg)) => on_status.run((StatusKind::Ok, msg)),
                Ok(None) => {}
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_burst = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let chunk = burst_size.get_untracked().max(1);
        wasm_bindgen_futures::spawn_local(async move {
            let Some(dir) = tauri_api::pick_output_dir().await else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::burst_pdf(&path, chunk, &dir).await {
                Ok(files) => on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "studio.status.burst",
                        "Split into {files} PDF files ({pages} page(s) each) in {dir}",
                        &[
                            ("files", &files.len().to_string()),
                            ("pages", &chunk.to_string()),
                            ("dir", &dir),
                        ],
                    ),
                )),
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_save_organized_live = move || {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let transforms: Vec<PageTransform> = pages.with_untracked(|list| {
            list.iter()
                .map(|p| PageTransform {
                    source_page: p.source_page,
                    rotate_delta: p.rotate_delta,
                })
                .collect()
        });
        let total = transforms.len();
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("organize").await {
                Ok(out) => match tauri_api::save_organized(&path, &transforms, &out).await {
                    Ok(_) => {
                        on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.organized",
                                "Applied page organization ({count} pages)",
                                &[("count", &total.to_string())],
                            ),
                        ));
                        set_organize_grid_open.try_set(false);
                    }
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_insert_blank_page = move |after_page_1_based: u32| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("blank").await {
                Ok(out) => {
                    match tauri_api::insert_blank_page(&path, after_page_1_based, &out).await {
                        Ok(_) => on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.blank_inserted",
                                "Inserted blank A4 page after page {page}",
                                &[("page", &after_page_1_based.to_string())],
                            ),
                        )),
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_insert_from_file = move |after_page_1_based: u32| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let Some(src_file) = tauri_api::pick_insertable_file().await else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::create_temp_output("insert_file").await {
                Ok(out) => {
                    match tauri_api::insert_file_pages(&path, &src_file, after_page_1_based, &out)
                        .await
                    {
                        Ok(count) => on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.file_inserted",
                                "Inserted {count} page(s) after page {page}",
                                &[
                                    ("count", &count.to_string()),
                                    ("page", &after_page_1_based.to_string()),
                                ],
                            ),
                        )),
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_scan_insert_page = move |after_page_1_based: u32| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        on_status.run((
            StatusKind::Idle,
            i18n.t("scan.scanning", "Opening scanner..."),
        ));
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("scan_insert").await {
                Ok(out) => {
                    match tauri_api::scan_insert_page(&path, after_page_1_based, &out).await {
                        Ok(count) => on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.scan_inserted",
                                "Scanned and inserted {count} page(s) after page {page}",
                                &[
                                    ("count", &count.to_string()),
                                    ("page", &after_page_1_based.to_string()),
                                ],
                            ),
                        )),
                        Err(err) => on_status.run(tauri_api::format_scan_error(&i18n, &err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_extract_selected = move |page_numbers: Vec<u32>| {
        if page_numbers.is_empty() {
            return;
        }
        let (path, file_name) =
            tab.with_untracked(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()));
        let spec = page_numbers
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        wasm_bindgen_futures::spawn_local(async move {
            let Some(out) = tauri_api::pick_save_pdf(&format!("extracted-{file_name}")).await
            else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::split_pdf(&path, &spec, &out).await {
                Ok(count) => on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "studio.status.extracted_pages",
                        "Extracted {count} page(s) -> {out}",
                        &[("count", &count.to_string()), ("out", &out)],
                    ),
                )),
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_merge = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let picked = tauri_api::pick_multiple_pdfs().await;
            if picked.is_empty() {
                return;
            }
            set_busy.try_set(true);
            let mut inputs = vec![path];
            inputs.extend(picked);
            let total = inputs.len();
            match tauri_api::create_temp_output("merge").await {
                Ok(out) => match tauri_api::merge_pdfs(&inputs, &out).await {
                    Ok(_) => on_apply_edit.run((
                        out,
                        i18n.tf(
                            "studio.status.combined",
                            "Combined {count} PDFs",
                            &[("count", &total.to_string())],
                        ),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_split = move |_| {
        let (path, file_name) =
            tab.with_untracked(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()));
        let spec = split_spec.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(out) = tauri_api::pick_save_pdf(&format!("split-{file_name}")).await else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::split_pdf(&path, &spec, &out).await {
                Ok(count) => on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "studio.status.extracted_pages",
                        "Extracted {count} page(s) -> {out}",
                        &[("count", &count.to_string()), ("out", &out)],
                    ),
                )),
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_compress = move |_| {
        let (path, file_name) =
            tab.with_untracked(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()));
        let preset = compress_preset.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(out) = tauri_api::pick_save_pdf(&format!("compressed-{file_name}")).await
            else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::compress_pdf(&path, &preset, &out).await {
                Ok(r) => on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "studio.status.compressed",
                        "Compressed {orig} -> {next} ({pct}% saved, {images} images)",
                        &[
                            ("orig", &format_bytes(r.original_bytes)),
                            ("next", &format_bytes(r.compressed_bytes)),
                            ("pct", &format!("{:.1}", r.reduction_percent)),
                            ("images", &r.images_recompressed.to_string()),
                        ],
                    ),
                )),
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_start_insert_image = move |_| {
        let (page_w, page_h) = active_page_dims_pt();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(img_path) = tauri_api::pick_single_image().await else {
                return;
            };
            let (preview_url, rect, aspect) = match tauri_api::read_image_preview(&img_path).await {
                Ok(dto) => {
                    let aspect = (dto.width as f32 / dto.height.max(1) as f32).clamp(0.15, 8.0);
                    let mut w_pt = (page_w * 0.36).clamp(80.0, 260.0);
                    let mut h_pt = w_pt / aspect;
                    let max_h_pt = (page_h * 0.30).clamp(60.0, 240.0);
                    if h_pt > max_h_pt {
                        h_pt = max_h_pt;
                        w_pt = h_pt * aspect;
                    }
                    let wn = (w_pt / page_w).clamp(0.04, 0.72);
                    let hn = (h_pt / page_h).clamp(0.03, 0.72);
                    (
                        Some(dto.data_url),
                        NormalizedRect {
                            x: ((1.0 - wn) * 0.5).max(0.0),
                            y: ((1.0 - hn) * 0.5).max(0.0),
                            width: wn,
                            height: hn,
                        },
                        Some(aspect),
                    )
                }
                Err(_) => (
                    None,
                    NormalizedRect {
                        x: 0.25,
                        y: 0.25,
                        width: 0.35,
                        height: 0.25,
                    },
                    None,
                ),
            };
            set_pending_insert_image.try_set(Some(img_path));
            set_pending_insert_image_preview.try_set(preview_url);
            set_pending_insert_image_aspect.try_set(aspect);
            set_overlay_rect.try_set(rect);
            set_quick_mode.try_set(QuickMode::InsertImage);
        });
    };

    let handle_images_to_pdf = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let imgs = tauri_api::pick_images().await;
            if imgs.is_empty() {
                return;
            }
            let Some(out) = tauri_api::pick_save_pdf("images-combined.pdf").await else {
                return;
            };
            set_busy.try_set(true);
            match tauri_api::images_to_pdf(&imgs, &out).await {
                Ok(count) => {
                    on_status.run((
                        StatusKind::Ok,
                        i18n.tf(
                            "studio.status.created_pdf",
                            "Created {pages}-page PDF -> {out}",
                            &[("pages", &count.to_string()), ("out", &out)],
                        ),
                    ));
                    on_open_path.run(out);
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_save_forms = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let values = form_draft.get_untracked();
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("forms").await {
                Ok(out) => match tauri_api::fill_form_fields(&path, &values, &out).await {
                    Ok(_) => on_apply_edit.run((
                        out,
                        i18n.t("studio.status.filled_forms", "Filled PDF form fields"),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_save_text_block = move |delete_block: bool| {
        let Some(block) = selected_text_block.get_untracked() else {
            return;
        };
        let pos_override = edit_block_pos_override.get_untracked();
        set_selected_text_block.set(None);
        set_edit_block_pos_override.set(None);
        set_popover_offset.set((0.0, 0.0));
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let page = current_source_page.get_untracked();
        let new_text = if delete_block {
            String::new()
        } else {
            edit_block_value.get_untracked()
        };
        let size_val = edit_block_font_size.get_untracked();
        let new_size = if delete_block || (size_val - block.font_size).abs() < 0.05 {
            None
        } else {
            Some(size_val)
        };
        let fam_val = edit_block_font_family.get_untracked();
        let font_family = if delete_block || fam_val == "original" {
            None
        } else {
            Some(fam_val)
        };
        let orig_hex = rgb_to_hex(block.color);
        let cur_hex = edit_block_color_hex.get_untracked();
        let new_color = if delete_block || cur_hex.eq_ignore_ascii_case(&orig_hex) {
            None
        } else {
            hex_to_rgb(&cur_hex)
        };
        let bold_val = edit_block_bold.get_untracked();
        let italic_val = edit_block_italic.get_untracked();
        let underline_val = !delete_block && edit_block_underline.get_untracked();
        let strike_val = !delete_block && edit_block_strikethrough.get_untracked();
        let align_val = if delete_block || !edit_block_align_explicit.get_untracked() {
            None
        } else {
            Some(edit_block_align.get_untracked())
        };
        let hl_rgb = if delete_block {
            None
        } else {
            edit_block_highlight
                .get_untracked()
                .and_then(|h| hex_to_rgb(&h))
        };
        let script_val = if delete_block {
            None
        } else {
            Some(edit_block_script.get_untracked())
        };
        let letter_sp = edit_block_letter_spacing.get_untracked();
        let line_ht = edit_block_line_height.get_untracked();
        if right_tab.get_untracked() == Some(RightDrawerTab::TextEdit) {
            set_right_tab.set(None);
        }
        let (new_x, new_y) = if delete_block {
            (None, None)
        } else if let Some((nx, ny)) = pos_override {
            (Some(nx), Some(ny))
        } else {
            (None, None)
        };
        let label = if delete_block {
            i18n.t("studio.status.deleted_text", "Deleted text from PDF")
        } else {
            i18n.t(
                "studio.status.edited_text",
                "Edited text directly inside PDF",
            )
        };
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("edit-text").await {
                Ok(out) => match tauri_api::edit_text_block(
                    &path,
                    page,
                    block.op_index,
                    &new_text,
                    new_size,
                    font_family.as_deref(),
                    new_x,
                    new_y,
                    new_color,
                    Some(bold_val),
                    Some(italic_val),
                    underline_val,
                    strike_val,
                    align_val.as_deref(),
                    hl_rgb,
                    script_val.as_deref(),
                    letter_sp,
                    line_ht,
                    &out,
                )
                .await
                {
                    Ok(()) => on_apply_edit.run((out, label.clone())),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_find_replace = move |_| {
        let find = find_text_val.get_untracked();
        if find.trim().is_empty() {
            return;
        }
        let replace = replace_text_val.get_untracked();
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("fnr").await {
                Ok(out) => {
                    match tauri_api::find_replace_text(&path, &find, &replace, None, &out).await {
                        Ok(count) => on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.replaced",
                                "Replaced {count} occurrence(s) in place",
                                &[("count", &count.to_string())],
                            ),
                        )),
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_replace_image = move |_| {
        let Some(target) = selected_image_block.get_untracked() else {
            return;
        };
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let page = current_source_page.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(img_path) = tauri_api::pick_single_image().await else {
                return;
            };
            set_selected_image_block.try_set(None);
            set_busy.try_set(true);
            match tauri_api::create_temp_output("replace-img").await {
                Ok(out) => match tauri_api::replace_pdf_image(
                    &path,
                    page,
                    &target.xobject_name,
                    &img_path,
                    &out,
                )
                .await
                {
                    Ok(()) => on_apply_edit.run((
                        out,
                        i18n.tf(
                            "studio.status.replaced_image",
                            "Replaced embedded image ({name})",
                            &[("name", &target.xobject_name)],
                        ),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_delete_image = move |_| {
        let Some(target) = selected_image_block.get_untracked() else {
            return;
        };
        set_selected_image_block.set(None);
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let page = current_source_page.get_untracked();
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("delete-img").await {
                Ok(out) => {
                    match tauri_api::delete_pdf_image(&path, page, target.op_index, &out).await {
                        Ok(()) => on_apply_edit.run((
                            out,
                            i18n.tf(
                                "studio.status.deleted_image",
                                "Deleted embedded image ({name})",
                                &[("name", &target.xobject_name)],
                            ),
                        )),
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_apply_interactive = move |_| {
        let mode = quick_mode.get_untracked();
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let page = current_source_page.get_untracked();
        let rect = overlay_rect.get_untracked();
        let sig = pending_sig.get_untracked();
        let ins_img = pending_insert_image.get_untracked();
        let txt = text_draft.get_untracked();
        let tpos = text_pos.get_untracked();
        let tsize = text_size.get_untracked();
        let tfam = text_family.get_untracked();
        let tbold = text_bold.get_untracked();
        let titalic = text_italic.get_untracked();
        let tunder = text_underline.get_untracked();
        let tstrike = text_strikethrough.get_untracked();
        let tcolor = hex_to_rgb(&text_color_hex.get_untracked()).unwrap_or_default();
        let talign = text_align.get_untracked();
        let thl = text_highlight.get_untracked().and_then(|h| hex_to_rgb(&h));
        let tscript = text_script.get_untracked();
        let s_scope = sig_scope.get_untracked();
        let s_range = sig_range_input.get_untracked();
        let total_pages = tab.with_untracked(|t| t.meta.page_count);
        let comment = note_comment.get_untracked();
        let npos = note_pos.get_untracked();
        let strokes = ink_strokes.get_untracked();
        let icolor = ink_color.get_untracked().rgb;
        let preset = STAMP_PRESETS[stamp_index.get_untracked().min(STAMP_PRESETS.len() - 1)];

        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output(mode.label()).await {
                Ok(out) => {
                    let res: Result<(), String> = match mode {
                        QuickMode::Sign => {
                            if let Some(png) = sig {
                                match parse_sig_pages(&s_scope, &s_range, page, total_pages) {
                                    Ok(target_pages) => {
                                        tauri_api::stamp_signature_pages(
                                            &path,
                                            page,
                                            Some(target_pages),
                                            &png,
                                            rect,
                                            &out,
                                        )
                                        .await
                                    }
                                    Err(err) => Err(err),
                                }
                            } else {
                                Err(i18n.t("studio.status.no_sig", "No signature created yet."))
                            }
                        }
                        QuickMode::InsertImage => {
                            if let Some(img_path) = ins_img {
                                tauri_api::insert_image_on_page(&path, page, &img_path, rect, &out)
                                    .await
                            } else {
                                Err(i18n.t("studio.status.no_img", "No image selected."))
                            }
                        }
                        QuickMode::Text => {
                            tauri_api::add_text(
                                &path,
                                page,
                                &txt,
                                tpos.x,
                                tpos.y,
                                tsize,
                                &tfam,
                                tbold,
                                titalic,
                                tunder,
                                tstrike,
                                tcolor,
                                Some(talign.as_str()),
                                thl,
                                Some(tscript.as_str()),
                                0.0,
                                1.28,
                                &out,
                            )
                            .await
                        }
                        QuickMode::Comment => {
                            tauri_api::add_sticky_note(
                                &path,
                                page,
                                "Paperbat User",
                                &comment,
                                npos.x,
                                npos.y,
                                &out,
                            )
                            .await
                        }
                        QuickMode::Draw => {
                            tauri_api::add_freehand_ink(&path, page, &strokes, 2.6, icolor, &out)
                                .await
                        }
                        QuickMode::Highlight => {
                            tauri_api::add_highlight(
                                &path,
                                page,
                                rect,
                                RgbColor {
                                    r: 1.0,
                                    g: 0.88,
                                    b: 0.15,
                                },
                                &out,
                            )
                            .await
                        }
                        QuickMode::Redact => tauri_api::add_redact(&path, page, rect, &out).await,
                        QuickMode::Stamp => {
                            tauri_api::add_stamp(
                                &path,
                                page,
                                preset.label,
                                rect,
                                preset.color,
                                &out,
                            )
                            .await
                        }
                        QuickMode::Select | QuickMode::Hand | QuickMode::EditContent => Ok(()),
                    };
                    match res {
                        Ok(()) => {
                            on_apply_edit.run((
                                out,
                                i18n.tf(
                                    "studio.status.applied",
                                    "Applied {mode}",
                                    &[("mode", mode.label())],
                                ),
                            ));
                            set_pending_sig.try_set(None);
                            set_pending_sig_aspect.try_set(None);
                            set_pending_insert_image.try_set(None);
                            set_pending_insert_image_preview.try_set(None);
                            set_pending_insert_image_aspect.try_set(None);
                            set_ink_strokes.try_set(Vec::new());
                            set_quick_mode.try_set(QuickMode::Select);
                        }
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_sanitize = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("sanitize").await {
                Ok(out) => match tauri_api::sanitize_metadata(&path, &out).await {
                    Ok(_) => on_apply_edit.run((
                        out,
                        i18n.t("studio.status.sanitized", "Sanitized hidden metadata"),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_crop = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let pct = crop_margin_pct.get_untracked();
        let frac = pct as f32 / 100.0;
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("crop").await {
                Ok(out) => match tauri_api::crop_pages(
                    &path,
                    CropMargins {
                        top: frac,
                        bottom: frac,
                        left: frac,
                        right: frac,
                    },
                    &out,
                )
                .await
                {
                    Ok(_) => on_apply_edit.run((
                        out,
                        i18n.tf(
                            "studio.status.cropped",
                            "Cropped margins by {pct}%",
                            &[("pct", &pct.to_string())],
                        ),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_bates = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let hdr = header_text.get_untracked();
        let ftr = footer_text.get_untracked();
        let bates = bates_prefix.get_untracked();
        let cfg = HeaderFooterConfig {
            header_text: (!hdr.trim().is_empty()).then(|| hdr.trim().to_string()),
            footer_text: (!ftr.trim().is_empty()).then(|| ftr.trim().to_string()),
            include_page_numbers: include_page_nums.get_untracked(),
            bates_prefix: (!bates.trim().is_empty()).then(|| bates.trim().to_string()),
            bates_start: 1,
            font_size: 9.5,
        };
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("bates").await {
                Ok(out) => match tauri_api::add_header_footer_bates(&path, &cfg, &out).await {
                    Ok(_) => on_apply_edit.run((
                        out,
                        i18n.t(
                            "studio.status.bates",
                            "Applied headers, footers & Bates numbering",
                        ),
                    )),
                    Err(err) => on_status.run((StatusKind::Err, err)),
                },
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_watermark = move |_| {
        let path = tab.with_untracked(|t| t.meta.file_path.clone());
        let text = watermark_text.get_untracked();
        let opacity = watermark_opacity.get_untracked();
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_temp_output("watermark").await {
                Ok(out) => {
                    match tauri_api::add_watermark(&path, &text, opacity, 56.0, &out).await {
                        Ok(_) => on_apply_edit.run((
                            out,
                            i18n.t("studio.status.watermarked", "Added watermark to all pages"),
                        )),
                        Err(err) => on_status.run((StatusKind::Err, err)),
                    }
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.try_set(false);
        });
    };

    let handle_protect_or_unlock = move |_| {
        let pw = password_input.get_untracked();
        if pw.is_empty() {
            return;
        }
        let is_protect = active_tool.get_untracked() == Some(StudioToolId::Protect);
        let (path, file_name) =
            tab.with_untracked(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()));
        let default_name = if is_protect {
            format!("protected-{file_name}")
        } else {
            format!("unlocked-{file_name}")
        };
        wasm_bindgen_futures::spawn_local(async move {
            let Some(out) = tauri_api::pick_save_pdf(&default_name).await else {
                return;
            };
            set_busy.try_set(true);
            if is_protect {
                match tauri_api::protect_pdf(&path, &pw, &out).await {
                    Ok(()) => {
                        on_status.run((
                            StatusKind::Ok,
                            i18n.tf(
                                "studio.status.encrypted",
                                "Encrypted with PDF 2.0 AES-256 -> {out}",
                                &[("out", &out)],
                            ),
                        ));
                        set_password_input.try_set(String::new());
                    }
                    Err(err) => on_status.run((StatusKind::Err, err)),
                }
            } else {
                match tauri_api::unlock_pdf(&path, &pw, &out).await {
                    Ok(()) => {
                        on_apply_edit.run((
                            out.clone(),
                            i18n.tf(
                                "studio.status.unlocked",
                                "Removed password -> {out}",
                                &[("out", &out)],
                            ),
                        ));
                        set_password_input.try_set(String::new());
                    }
                    Err(err) => on_status.run((StatusKind::Err, err)),
                }
            }
            set_busy.try_set(false);
        });
    };

    let render_word_editor = move |tb: EditableTextBlock, is_floating: bool| {
        let left_pct = (tb.x * 100.0).clamp(2.0, 48.0);
        let top_pct = ((tb.y + tb.height) * 100.0 + 2.0).clamp(2.0, 62.0);
        let tb_reset = tb.clone();
        let orig_font_label = format!("{} ({})", i18n.t("editor.font_original", "Original"), tb.font_name);
        let root_class = if is_floating {
            "inline-edit-popover word-editor-floating"
        } else {
            "inline-edit-popover word-editor-docked"
        };
        let root_style = move || {
            if is_floating {
                let (ox, oy) = popover_offset.get();
                format!("left:{left_pct}%;top:{top_pct}%;transform:translate({ox:.0}px,{oy:.0}px)")
            } else {
                String::new()
            }
        };
        view! {
            <div
                class=root_class
                style=root_style
                on:click=move |ev: leptos::ev::MouseEvent| ev.stop_propagation()
                on:pointerdown=move |ev: leptos::ev::PointerEvent| ev.stop_propagation()
            >
                <div
                    class="inline-edit-popover-header"
                    on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                        if !is_floating {
                            return;
                        }
                        ev.stop_propagation();
                        if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                            let _ = el.set_pointer_capture(ev.pointer_id());
                        }
                        let (ox, oy) = popover_offset.get_untracked();
                        popover_drag.set_value(Some((ev.client_x(), ev.client_y(), ox, oy)));
                    }
                    on:pointermove=move |ev: leptos::ev::PointerEvent| {
                        if !is_floating {
                            return;
                        }
                        if let Some((sx, sy, ox, oy)) = popover_drag.get_value() {
                            set_popover_offset.set((
                                ox + (ev.client_x() - sx) as f32,
                                oy + (ev.client_y() - sy) as f32,
                            ));
                        }
                    }
                    on:pointerup=move |ev: leptos::ev::PointerEvent| {
                        if !is_floating {
                            return;
                        }
                        if popover_drag.get_value().is_some() {
                            popover_drag.set_value(None);
                            if let Some(v) = viewer_ref.get_untracked() {
                                let vr = v.get_bounding_client_rect();
                                let cx = ev.client_x() as f64;
                                if cx <= vr.left() + 52.0 {
                                    set_dock_mode(EditDock::Left);
                                } else if cx >= vr.right() - 52.0 {
                                    set_dock_mode(EditDock::Right);
                                }
                            }
                        }
                    }
                    on:pointercancel=move |_| popover_drag.set_value(None)
                >
                    <span class="word-editor-title">{move || i18n.t("editor.title", "Edit PDF Text In-Place")}</span>
                    <div class="word-dock-btns" on:pointerdown=move |ev: leptos::ev::PointerEvent| ev.stop_propagation()>
                        <button
                            type="button"
                            class=move || if edit_dock.get() == EditDock::Left { "dock-btn active" } else { "dock-btn" }
                            title=move || i18n.t("editor.dock_left", "Dock left")
                            on:click=move |_| set_dock_mode(EditDock::Left)
                        >"◧"</button>
                        <button
                            type="button"
                            class=move || if edit_dock.get() == EditDock::Float { "dock-btn active" } else { "dock-btn" }
                            title=move || i18n.t("editor.dock_float", "Float panel")
                            on:click=move |_| set_dock_mode(EditDock::Float)
                        >"▣"</button>
                        <button
                            type="button"
                            class=move || if edit_dock.get() == EditDock::Right { "dock-btn active" } else { "dock-btn" }
                            title=move || i18n.t("editor.dock_right", "Dock right")
                            on:click=move |_| set_dock_mode(EditDock::Right)
                        >"◨"</button>
                        <button
                            type="button"
                            class="mini-btn"
                            on:click=move |_| {
                                set_selected_text_block.set(None);
                                if right_tab.get_untracked() == Some(RightDrawerTab::TextEdit) {
                                    set_right_tab.set(None);
                                }
                            }
                        >
                            {svg_icon(IC_X, 13, "currentColor")}
                        </button>
                    </div>
                </div>

                <div class="inline-edit-popover-body">
                    <textarea
                        class="inline-edit-textarea"
                        rows="2"
                        autofocus=true
                        prop:value=move || edit_block_value.get()
                        on:input=move |ev| set_edit_block_value.set(event_target_value(&ev))
                    />

                    // Word Ribbon Row 1: Font family + Size + A^ / Av + Case (Aa) + Clear Formatting
                    <div class="word-ribbon-row">
                        <select
                            class="select word-font-select"
                            prop:value=move || edit_block_font_family.get()
                            on:change=move |ev| set_edit_block_font_family.set(event_target_value(&ev))
                        >
                            <option value="original">{orig_font_label}</option>
                            <option value="sans">{move || i18n.t("editor.font_sans", "Sans (Helvetica)")}</option>
                            <option value="serif">{move || i18n.t("editor.font_serif", "Serif (Times)")}</option>
                            <option value="mono">{move || i18n.t("editor.font_mono", "Mono (Courier)")}</option>
                            {move || {
                                let fonts = system_fonts.get();
                                if fonts.is_empty() {
                                    ().into_any()
                                } else {
                                    let grp_label = i18n.t("editor.sys_fonts", "System Fonts");
                                    view! {
                                        <optgroup label=grp_label>
                                            {fonts.into_iter().map(|f| {
                                                let val = f.family.clone();
                                                let label = f.family;
                                                view! { <option value=val>{label}</option> }
                                            }).collect_view()}
                                        </optgroup>
                                    }.into_any()
                                }
                            }}
                        </select>
                        <input
                            type="number"
                            class="input word-size-input"
                            min="3"
                            max="144"
                            step="0.5"
                            prop:value=move || format_font_size(edit_block_font_size.get())
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                    set_edit_block_font_size.set(v.clamp(3.0, 144.0));
                                }
                            }
                            title=move || i18n.t("editor.font_size", "Font size (pt)")
                        />
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.size_inc", "Increase font size")
                            on:click=move |_| set_edit_block_font_size.update(|s| *s = step_font_size(*s, true))
                        >"A^"</button>
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.size_dec", "Decrease font size")
                            on:click=move |_| set_edit_block_font_size.update(|s| *s = step_font_size(*s, false))
                        >"Av"</button>
                        <select
                            class="select word-case-select"
                            title=move || i18n.t("editor.case_label", "Change case")
                            prop:value=""
                            on:change=move |ev| {
                                let mode = event_target_value(&ev);
                                if !mode.is_empty() {
                                    set_edit_block_value.update(|v| *v = transform_case(v, &mode));
                                }
                            }
                        >
                            <option value="">"Aa"</option>
                            <option value="sentence">{move || i18n.t("editor.case_sentence", "Sentence case")}</option>
                            <option value="lower">{move || i18n.t("editor.case_lower", "lowercase")}</option>
                            <option value="upper">{move || i18n.t("editor.case_upper", "UPPERCASE")}</option>
                            <option value="title">{move || i18n.t("editor.case_title", "Capitalize Each Word")}</option>
                            <option value="toggle">{move || i18n.t("editor.case_toggle", "tOGGLE cASE")}</option>
                        </select>
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.clear_fmt", "Clear formatting")
                            on:click=move |_| {
                                set_edit_block_bold.set(false);
                                set_edit_block_italic.set(false);
                                set_edit_block_underline.set(false);
                                set_edit_block_strikethrough.set(false);
                                set_edit_block_script.set("normal".to_string());
                                set_edit_block_highlight.set(None);
                                set_edit_block_letter_spacing.set(0.0);
                                set_edit_block_line_height.set(1.2);
                                set_edit_block_color_hex.set("#111111".to_string());
                            }
                        >"A✕"</button>
                    </div>

                    // Word Ribbon Row 2: B I U S x2 x^2 + Text Color
                    <div class="word-ribbon-row">
                        <button
                            type="button"
                            class=move || if edit_block_bold.get() { "wb-btn active" } else { "wb-btn" }
                            style="font-weight:800"
                            title=move || i18n.t("editor.bold", "Bold")
                            on:click=move |_| set_edit_block_bold.update(|b| *b = !*b)
                        >"B"</button>
                        <button
                            type="button"
                            class=move || if edit_block_italic.get() { "wb-btn active" } else { "wb-btn" }
                            style="font-style:italic;font-family:Georgia,serif"
                            title=move || i18n.t("editor.italic", "Italic")
                            on:click=move |_| set_edit_block_italic.update(|b| *b = !*b)
                        >"I"</button>
                        <button
                            type="button"
                            class=move || if edit_block_underline.get() { "wb-btn active" } else { "wb-btn" }
                            style="text-decoration:underline"
                            title=move || i18n.t("editor.underline", "Underline")
                            on:click=move |_| set_edit_block_underline.update(|b| *b = !*b)
                        >"U"</button>
                        <button
                            type="button"
                            class=move || if edit_block_strikethrough.get() { "wb-btn active" } else { "wb-btn" }
                            style="text-decoration:line-through"
                            title=move || i18n.t("editor.strikethrough", "Strikethrough")
                            on:click=move |_| set_edit_block_strikethrough.update(|b| *b = !*b)
                        >"S"</button>
                        <button
                            type="button"
                            class=move || if edit_block_script.get() == "sub" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.sub", "Subscript")
                            on:click=move |_| set_edit_block_script.update(|s| *s = if s == "sub" { "normal".to_string() } else { "sub".to_string() })
                        >"x₂"</button>
                        <button
                            type="button"
                            class=move || if edit_block_script.get() == "sup" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.sup", "Superscript")
                            on:click=move |_| set_edit_block_script.update(|s| *s = if s == "sup" { "normal".to_string() } else { "sup".to_string() })
                        >"x²"</button>
                        <span class="wb-sep" />
                        <input
                            type="color"
                            class="color-picker-input"
                            title=move || i18n.t("editor.color_picker", "Text color")
                            prop:value=move || edit_block_color_hex.get()
                            on:input=move |ev| set_edit_block_color_hex.set(event_target_value(&ev))
                        />
                        {TEXT_COLORS.iter().copied().take(6).map(|c| {
                            let hex = c.css.to_string();
                            let hex_cmp = hex.clone();
                            view! {
                                <button
                                    type="button"
                                    class="wb-swatch"
                                    on:click=move |_| set_edit_block_color_hex.set(hex.clone())
                                    style=move || format!(
                                        "background:{};border-color:{}",
                                        c.css,
                                        if edit_block_color_hex.get().eq_ignore_ascii_case(&hex_cmp) { "var(--blue)" } else { "var(--border-strong)" }
                                    )
                                />
                            }
                        }).collect_view()}
                    </div>

                    // Word Ribbon Row 3: Highlight color + Clear highlight
                    <div class="word-ribbon-row">
                        <span class="wb-mini-label">{move || i18n.t("editor.highlight", "Highlight")}</span>
                        {HIGHLIGHT_SWATCHES.iter().copied().map(|hc| {
                            let h = hc.to_string();
                            let h_cmp = h.clone();
                            view! {
                                <button
                                    type="button"
                                    class="wb-swatch"
                                    style=move || format!(
                                        "background:{hc};border-color:{}",
                                        if edit_block_highlight.get().as_deref() == Some(h_cmp.as_str()) { "var(--blue)" } else { "var(--border-strong)" }
                                    )
                                    on:click=move |_| set_edit_block_highlight.set(Some(h.clone()))
                                />
                            }
                        }).collect_view()}
                        <input
                            type="color"
                            class="color-picker-input"
                            style="width:20px;height:20px"
                            title=move || i18n.t("editor.highlight_custom", "Custom highlight color")
                            prop:value=move || edit_block_highlight.get().unwrap_or_else(|| "#fef08a".to_string())
                            on:input=move |ev| set_edit_block_highlight.set(Some(event_target_value(&ev)))
                        />
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.highlight_none", "No highlight")
                            on:click=move |_| set_edit_block_highlight.set(None)
                        >"⊘"</button>
                    </div>

                    // Word Ribbon Row 4: Alignment + Lists + Indent + Spacing
                    <div class="word-ribbon-row">
                        <button
                            type="button"
                            class=move || if edit_block_align.get() == "left" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.align_left", "Align left")
                            on:click=move |_| {
                                set_edit_block_align.set("left".to_string());
                                set_edit_block_align_explicit.set(true);
                                set_edit_block_pos_override.set(None);
                            }
                        >"⫷"</button>
                        <button
                            type="button"
                            class=move || if edit_block_align.get() == "center" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.align_center", "Center")
                            on:click=move |_| {
                                set_edit_block_align.set("center".to_string());
                                set_edit_block_align_explicit.set(true);
                                set_edit_block_pos_override.set(None);
                            }
                        >"≡"</button>
                        <button
                            type="button"
                            class=move || if edit_block_align.get() == "right" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.align_right", "Align right")
                            on:click=move |_| {
                                set_edit_block_align.set("right".to_string());
                                set_edit_block_align_explicit.set(true);
                                set_edit_block_pos_override.set(None);
                            }
                        >"⫸"</button>
                        <button
                            type="button"
                            class=move || if edit_block_align.get() == "justify" { "wb-btn active" } else { "wb-btn" }
                            title=move || i18n.t("editor.align_justify", "Justify")
                            on:click=move |_| {
                                set_edit_block_align.set("justify".to_string());
                                set_edit_block_align_explicit.set(true);
                                set_edit_block_pos_override.set(None);
                            }
                        >"☰"</button>
                        <span class="wb-sep" />
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.bullets", "Bullet list")
                            on:click=move |_| set_edit_block_value.update(|v| *v = toggle_bullet_lines(v))
                        >"•"</button>
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.numbering", "Numbered list")
                            on:click=move |_| set_edit_block_value.update(|v| *v = toggle_numbered_lines(v))
                        >"1."</button>
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.indent_dec", "Decrease indent")
                            on:click=move |_| {
                                let (ox, oy) = edit_block_pos_override.get_untracked().unwrap_or((tb_reset.x, tb_reset.y));
                                set_edit_block_pos_override.set(Some(((ox - 0.025).clamp(0.0, 0.92), oy)));
                            }
                        >"⇤"</button>
                        <button
                            type="button"
                            class="wb-btn"
                            title=move || i18n.t("editor.indent_inc", "Increase indent")
                            on:click=move |_| {
                                let (ox, oy) = edit_block_pos_override.get_untracked().unwrap_or((tb_reset.x, tb_reset.y));
                                set_edit_block_pos_override.set(Some(((ox + 0.025).clamp(0.0, 0.92), oy)));
                            }
                        >"⇥"</button>
                    </div>

                    <div class="word-ribbon-row">
                        <span class="wb-mini-label">{move || i18n.t("editor.line_spacing", "Line")}</span>
                        <select
                            class="select"
                            style="width:66px;padding:3px 6px;font-size:11.5px"
                            prop:value=move || format!("{:.2}", edit_block_line_height.get())
                            on:change=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                    set_edit_block_line_height.set(v.clamp(0.8, 3.0));
                                }
                            }
                        >
                            <option value="1.00">"1.0"</option>
                            <option value="1.15">"1.15"</option>
                            <option value="1.20">"1.2"</option>
                            <option value="1.50">"1.5"</option>
                            <option value="2.00">"2.0"</option>
                        </select>
                        <span class="wb-mini-label" style="margin-left:4px">{move || i18n.t("editor.letter_spacing", "Spacing")}</span>
                        <input
                            type="number"
                            class="input"
                            style="width:58px;padding:3px 6px;font-size:11.5px"
                            min="-2"
                            max="12"
                            step="0.2"
                            prop:value=move || format!("{:.1}", edit_block_letter_spacing.get())
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                    set_edit_block_letter_spacing.set(v.clamp(-2.0, 12.0));
                                }
                            }
                        />
                        <button
                            type="button"
                            class="btn btn-sm"
                            style="margin-left:auto"
                            on:click=move |_| {
                                set_edit_block_font_size.set(tb_reset.font_size);
                                set_edit_block_font_family.set("original".to_string());
                                set_edit_block_bold.set(tb_reset.is_bold);
                                set_edit_block_italic.set(tb_reset.is_italic);
                                set_edit_block_underline.set(false);
                                set_edit_block_strikethrough.set(false);
                                set_edit_block_color_hex.set(rgb_to_hex(tb_reset.color));
                                set_edit_block_align.set(if tb_reset.detected_align.is_empty() { "left".to_string() } else { tb_reset.detected_align.clone() });
                                set_edit_block_align_explicit.set(false);
                                set_edit_block_highlight.set(None);
                                set_edit_block_script.set("normal".to_string());
                                set_edit_block_letter_spacing.set(0.0);
                                set_edit_block_line_height.set(1.2);
                                set_edit_block_pos_override.set(None);
                            }
                        >
                            {move || i18n.t("editor.reset", "Reset")}
                        </button>
                    </div>
                </div>

                <div class="inline-edit-popover-footer">
                    <button
                        type="button"
                        class="btn btn-danger"
                        disabled=move || busy.get()
                        on:click=move |_| handle_save_text_block(true)
                    >
                        {svg_icon(IC_TRASH, 12, "currentColor")}
                        " " {move || i18n.t("editor.delete", "Delete")}
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary"
                        disabled=move || busy.get()
                        on:click=move |_| handle_save_text_block(false)
                    >
                        {svg_icon(IC_CHECK, 12, "currentColor")}
                        " " {move || i18n.t("studio.apply_live", "Apply Live")}
                    </button>
                </div>
            </div>
        }
    };

    view! {
        <>
            // 1. Secondary Sub-Nav Bar (Document Studio Top Bar + Undo/Redo/Save/Print)
            <div class="studio-subbar">
                <div class="subbar-tabs">
                    <button
                        type="button"
                        class=move || if left_open.get() && active_tool.get().is_none() { "subbar-tab active" } else { "subbar-tab" }
                        on:click=move |_| {
                            set_left_open.set(true);
                            set_active_tool.set(None);
                        }
                    >
                        {move || i18n.t("nav.all_tools", "All tools")}
                    </button>
                    <button
                        type="button"
                        class=move || {
                            let m = quick_mode.get();
                            if m == QuickMode::EditContent || m == QuickMode::Text || active_tool.get() == Some(StudioToolId::Edit) {
                                "subbar-tab active"
                            } else {
                                "subbar-tab"
                            }
                        }
                        on:click=move |_| {
                            set_left_open.set(true);
                            set_active_tool.set(Some(StudioToolId::Edit));
                            activate_mode(QuickMode::EditContent);
                        }
                    >
                        {move || i18n.t("studio.tab_edit", "Edit")}
                    </button>
                    <button
                        type="button"
                        class=move || if active_tool.get() == Some(StudioToolId::Export) { "subbar-tab active" } else { "subbar-tab" }
                        on:click=move |_| {
                            set_left_open.set(true);
                            set_active_tool.set(Some(StudioToolId::Export));
                        }
                    >
                        {move || i18n.t("studio.tab_convert", "Convert")}
                    </button>
                    <button
                        type="button"
                        class=move || {
                            if quick_mode.get() == QuickMode::Sign || active_tool.get() == Some(StudioToolId::Sign) {
                                "subbar-tab active"
                            } else {
                                "subbar-tab"
                            }
                        }
                        on:click=move |_| {
                            set_left_open.set(true);
                            set_active_tool.set(Some(StudioToolId::Sign));
                            activate_mode(QuickMode::Sign);
                        }
                    >
                        {move || i18n.t("studio.tab_esign", "E-Sign")}
                    </button>
                    <button
                        type="button"
                        class=move || if organize_grid_open.get() { "subbar-tab active" } else { "subbar-tab" }
                        on:click=move |_| set_organize_grid_open.set(true)
                    >
                        {move || i18n.t("studio.tab_organize", "Organize")}
                    </button>
                </div>

                <div class="subbar-right">
                    <form class="find-inline" on:submit=handle_run_search>
                        {svg_icon(IC_SEARCH, 13, "var(--text-muted)")}
                        <input
                            node_ref=search_input_ref
                            prop:value=move || search_query.get()
                            on:input=move |ev| set_search_query.set(event_target_value(&ev))
                            placeholder=move || i18n.t("studio.find_placeholder", "Find text (Ctrl+F)")
                        />
                    </form>

                    <button
                        type="button"
                        class="rail-btn"
                        disabled=move || tab.with(|t| t.undo_stack.is_empty()) || busy.get()
                        title=move || i18n.t("studio.undo_title", "Undo (Ctrl+Z)")
                        on:click=move |_| on_undo.run(())
                    >
                        {svg_icon(IC_UNDO, 15, "currentColor")}
                    </button>
                    <button
                        type="button"
                        class="rail-btn"
                        disabled=move || tab.with(|t| t.redo_stack.is_empty()) || busy.get()
                        title=move || i18n.t("studio.redo_title", "Redo (Ctrl+Y)")
                        on:click=move |_| on_redo.run(())
                    >
                        {svg_icon(IC_REDO, 15, "currentColor")}
                    </button>

                    <Show when=move || dirty_order.get()>
                        <button
                            type="button"
                            class="btn btn-primary"
                            disabled=move || busy.get()
                            on:click=move |_| handle_save_organized_live()
                        >
                            {svg_icon(IC_CHECK, 13, "currentColor")}
                            " " {move || i18n.t("studio.apply_order", "Apply Page Order")}
                        </button>
                    </Show>

                    <button
                        type="button"
                        class=move || if tab.with(|t| t.dirty) { "btn btn-primary" } else { "btn" }
                        disabled=move || busy.get()
                        on:click=move |_| on_save.run(())
                        title=move || i18n.t("studio.save_title", "Save to file (Ctrl+S)")
                    >
                        {svg_icon(IC_SAVE, 13, "currentColor")}
                        " " {move || if tab.with(|t| t.dirty) { i18n.t("studio.save_dirty", "Save*") } else { i18n.t("studio.save", "Save") }}
                    </button>
                    <button
                        type="button"
                        class="rail-btn"
                        disabled=move || busy.get()
                        on:click=move |_| on_save_as.run(())
                        title=move || i18n.t("studio.save_as_title", "Save As… (Ctrl+Shift+S)")
                    >
                        {svg_icon(IC_DOWNLOAD, 15, "currentColor")}
                    </button>
                    <button
                        type="button"
                        class="rail-btn"
                        title=move || i18n.t("studio.print_title", "Print (Ctrl+P)")
                        on:click=move |_| open_print_modal()
                    >
                        {svg_icon(IC_PRINT, 15, "currentColor")}
                    </button>
                    <button
                        type="button"
                        class=move || if translation_open.get() { "btn btn-primary" } else { "btn" }
                        title=move || i18n.t("translation.toggle", "Toggle translation panel")
                        aria-label=move || i18n.t("translation.toggle", "Toggle translation panel")
                        aria-expanded=move || translation_open.get().to_string()
                        on:click=move |_| {
                            let next = !translation_open.get_untracked();
                            set_translation_open.set(next);
                            tauri_api::storage_set("paperbat.translation.open", if next { "true" } else { "false" });
                        }
                    >
                        {svg_icon(IC_GLOBE, 13, "currentColor")}
                        " " {move || i18n.t("translation.title", "Translate")}
                    </button>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || document_translation_running.get() || pages.with(Vec::is_empty)
                        on:click=move |_| start_document_translation()
                    >
                        {move || i18n.t("translation.document_action", "Translate Document")}
                    </button>
                    <button
                        type="button"
                        class=move || if document_translation_show.get() { "btn btn-primary" } else { "btn" }
                        disabled=move || document_translation_progress.with(|(_, total)| *total == 0)
                        aria-pressed=move || document_translation_show.get().to_string()
                        on:click=move |_| set_document_translation_show.update(|show| *show = !*show)
                    >
                        {move || if document_translation_show.get() {
                            i18n.t("translation.document_hide", "Hide Translations")
                        } else {
                            i18n.t("translation.document_show", "Show Translations")
                        }}
                    </button>
                    <Show when=move || document_translation_running.get()>
                        <button type="button" class="btn btn-danger" on:click=move |_| cancel_document_translation()>
                            {move || i18n.t("translation.document_cancel", "Cancel")}
                        </button>
                    </Show>
                    <button
                        type="button"
                        class="summary-pill-btn"
                        disabled=move || busy.get()
                        on:click=move |_| set_right_tab.set(Some(RightDrawerTab::Summary))
                    >
                        {svg_icon(IC_SPARKLES, 13, "currentColor")}
                        " " {move || i18n.t("studio.quick_summary", "Quick Summary")}
                    </button>
                </div>
            </div>

            // Main 4-Zone Document Studio
            <div class="studio-body">
                // 2. Left All Tools Drawer (resizable)
                <Show when=move || left_open.get()>
                    <aside
                        class="all-tools-drawer"
                        style=move || format!("width:{}px", left_drawer_w.get().round() as i32)
                    >
                        <div class="drawer-header">
                            <span>{move || i18n.t("nav.all_tools", "All tools")}</span>
                            <button
                                type="button"
                                class="mini-btn"
                                on:click=move |_| set_left_open.set(false)
                            >
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>

                        <div class="drawer-scroll">
                            {move || {
                                if edit_dock.get() == EditDock::Left {
                                    selected_text_block.get().map(|tb| render_word_editor(tb, false)).into_any()
                                } else {
                                    ().into_any()
                                }
                            }}
                            // Group A: Summary, Export, Edit, Images, Combine, Organize, Blank, Split
                            <>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=move |_| set_right_tab.set(Some(RightDrawerTab::Summary))
                                >
                                    {svg_icon(IC_SPARKLES, 16, "#c084fc")}
                                    " " {move || i18n.t("tools.summary.label", "Document Summary")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Export) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Export))
                                >
                                    {svg_icon(IC_EXPORT, 16, "#f43f5e")}
                                    " " {move || i18n.t("studio.tool_export", "Export (Word / MD / PNG)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || {
                                        if active_tool.get() == Some(StudioToolId::Edit) || quick_mode.get() == QuickMode::EditContent {
                                            "tool-row active"
                                        } else {
                                            "tool-row"
                                        }
                                    }
                                    on:click=move |_| {
                                        set_active_tool.set(Some(StudioToolId::Edit));
                                        activate_mode(QuickMode::EditContent);
                                    }
                                >
                                    {svg_icon(IC_EDIT, 16, "#38bdf8")}
                                    " " {move || i18n.t("studio.tool_edit", "Edit PDF (Text & Images)")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_start_insert_image
                                >
                                    {svg_icon(IC_IMAGE, 16, "#34d399")}
                                    " " {move || i18n.t("studio.tool_insert_image", "Insert Image onto Page")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_images_to_pdf
                                >
                                    {svg_icon(IC_PLUS, 16, "#fb7185")}
                                    " " {move || i18n.t("studio.tool_images_to_pdf", "Create PDF from Images")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_merge
                                >
                                    {svg_icon(IC_LAYERS, 16, "#f97316")}
                                    " " {move || i18n.t("tools.combine.label", "Combine files (Merge)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Organize) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| {
                                        set_active_tool.set(Some(StudioToolId::Organize));
                                        set_organize_grid_open.set(true);
                                    }
                                >
                                    {svg_icon(IC_GRID, 16, "#60a5fa")}
                                    " " {move || i18n.t("tools.organize.label", "Organize Pages Grid")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=move |_| handle_insert_blank_page(current_source_page.get_untracked())
                                >
                                    {svg_icon(IC_FILE, 16, "#38bdf8")}
                                    " " {move || i18n.t("tools.insert_blank.label", "Insert Blank Page")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=move |_| handle_insert_from_file(current_source_page.get_untracked())
                                >
                                    {svg_icon(IC_FILE_PLUS, 16, "#818cf8")}
                                    " " {move || i18n.t("studio.tool_insert_from_file", "Insert Pages from File")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=move |_| handle_scan_insert_page(current_source_page.get_untracked())
                                >
                                    {svg_icon(IC_SCANNER, 16, "#06b6d4")}
                                    " " {move || i18n.t("studio.tool_scan_page", "Scan Page into PDF")}
                                </button>
                            </>

                            // Group B: Split/Burst, Comment, Draw, Sign, Forms, Compress, Crop, Bates
                            <>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Burst) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Burst))
                                >
                                    {svg_icon(IC_SCISSORS, 16, "#fb923c")}
                                    " " {move || i18n.t("studio.tool_split", "Split / Burst Chunks")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if quick_mode.get() == QuickMode::Comment { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| activate_mode(QuickMode::Comment)
                                >
                                    {svg_icon(IC_COMMENT, 16, "#facc15")}
                                    " " {move || i18n.t("studio.tool_comment", "Add Comment (Sticky Note)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if quick_mode.get() == QuickMode::Draw { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| activate_mode(QuickMode::Draw)
                                >
                                    {svg_icon(IC_PEN, 16, "#fb7185")}
                                    " " {move || i18n.t("studio.tool_draw", "Freehand Draw (Ink)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Sign) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| {
                                        set_active_tool.set(Some(StudioToolId::Sign));
                                        activate_mode(QuickMode::Sign);
                                    }
                                >
                                    {svg_icon(IC_PEN, 16, "#a78bfa")}
                                    " " {move || i18n.t("tools.sign.label", "Fill & Sign")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if right_tab.get() == Some(RightDrawerTab::Signatures) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| {
                                        set_signatures_info.set(None);
                                        set_right_tab.set(Some(RightDrawerTab::Signatures));
                                    }
                                >
                                    {svg_icon(IC_SHIELD, 16, "#34d399")}
                                    " " {move || i18n.t("studio.tool_sig_inspect", "Signature Properties")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if right_tab.get() == Some(RightDrawerTab::Forms) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_right_tab.set(Some(RightDrawerTab::Forms))
                                >
                                    {svg_icon(IC_CLIPBOARD, 16, "#22d3ee")}
                                    " " {move || i18n.t("tools.forms.label", "Fill PDF Forms")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Compress) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Compress))
                                >
                                    {svg_icon(IC_COMPRESS, 16, "#fb923c")}
                                    " " {move || i18n.t("home.tile_compress", "Compress a PDF")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Crop) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Crop))
                                >
                                    {svg_icon(IC_CROP, 16, "#34d399")}
                                    " " {move || i18n.t("tools.crop.label", "Crop pages")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Bates) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Bates))
                                >
                                    {svg_icon(IC_HASH, 16, "#818cf8")}
                                    " " {move || i18n.t("studio.tool_bates", "Headers, Footers & Bates")}
                                </button>
                            </>

                            // Group C: Stamp, Watermark, Compare, Preflight, Protect, Unlock, Redact, Sanitize, Extract
                            <>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Stamp) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| {
                                        set_active_tool.set(Some(StudioToolId::Stamp));
                                        activate_mode(QuickMode::Stamp);
                                    }
                                >
                                    {svg_icon(IC_STAMP, 16, "#4ade80")}
                                    " " {move || i18n.t("tools.stamp.label", "Add a Stamp")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Watermark) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Watermark))
                                >
                                    {svg_icon(IC_DROPLET, 16, "#2dd4bf")}
                                    " " {move || i18n.t("tools.watermark.label", "Add Watermark")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_compare
                                >
                                    {svg_icon(IC_COMPARE, 16, "#f472b6")}
                                    " " {move || i18n.t("tools.compare.label", "Compare files (Visual Diff)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if right_tab.get() == Some(RightDrawerTab::Preflight) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_right_tab.set(Some(RightDrawerTab::Preflight))
                                >
                                    {svg_icon(IC_SHIELD, 16, "#4ade80")}
                                    " " {move || i18n.t("tools.preflight.label", "Preflight Print Audit")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Protect) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Protect))
                                >
                                    {svg_icon(IC_LOCK, 16, "#facc15")}
                                    " " {move || i18n.t("tools.protect.label", "Protect a PDF (AES-256)")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Unlock) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| set_active_tool.set(Some(StudioToolId::Unlock))
                                >
                                    {svg_icon(IC_UNLOCK, 16, "#94a3b8")}
                                    " " {move || i18n.t("tools.unlock.label", "Unlock a PDF")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if active_tool.get() == Some(StudioToolId::Redact) { "tool-row active" } else { "tool-row" }
                                    on:click=move |_| {
                                        set_active_tool.set(Some(StudioToolId::Redact));
                                        activate_mode(QuickMode::Redact);
                                    }
                                >
                                    {svg_icon(IC_EYE_OFF, 16, "#ef4444")}
                                    " " {move || i18n.t("studio.tool_redact", "Redact permanently")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_sanitize
                                >
                                    {svg_icon(IC_SHIELD, 16, "#f87171")}
                                    " " {move || i18n.t("tools.sanitize.label", "Sanitize Hidden Metadata")}
                                </button>
                                <button
                                    type="button"
                                    class="tool-row"
                                    on:click=handle_extract_text
                                >
                                    {svg_icon(IC_FILE, 16, "#c084fc")}
                                    " " {move || i18n.t("tools.text.label", "Extract All Text")}
                                </button>
                            </>
                        </div>

                        // Contextual inline tool configuration box
                        {move || match active_tool.get() {
                            Some(StudioToolId::Edit) => view! {
                                <div class="tool-config-box">
                                    <div style="font-size:12px;color:var(--blue);font-weight:600">
                                        {move || i18n.t("studio.edit.title", "In-Place PDF Editor")}
                                    </div>
                                    <p style="font-size:11.5px;color:var(--text-muted);line-height:1.4">
                                        {move || i18n.t("studio.edit.hint", "Click any blue text box or violet image box on the page to edit or delete directly.")}
                                    </p>
                                    <button
                                        type="button"
                                        class="btn btn-square"
                                        on:click=move |_| activate_mode(QuickMode::Text)
                                    >
                                        {svg_icon(IC_TYPE, 13, "currentColor")}
                                        " " {move || i18n.t("studio.edit.add_text", "Add New Text Box")}
                                    </button>
                                    <div style="border-top:1px solid var(--border);padding-top:8px">
                                        <label>{move || i18n.t("studio.edit.find_replace", "Find & Replace Across PDF")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || find_text_val.get()
                                            on:input=move |ev| set_find_text_val.set(event_target_value(&ev))
                                            placeholder=move || i18n.t("studio.edit.find_placeholder", "Find existing text…")
                                            style="margin-bottom:6px"
                                        />
                                        <input
                                            class="input"
                                            prop:value=move || replace_text_val.get()
                                            on:input=move |ev| set_replace_text_val.set(event_target_value(&ev))
                                            placeholder=move || i18n.t("studio.edit.replace_placeholder", "Replace with…")
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get() || find_text_val.get().trim().is_empty()
                                        on:click=handle_find_replace
                                    >
                                        {move || i18n.t("studio.edit.replace_all", "Replace All Live")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Export) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.t("studio.export.format", "Export Format")}</label>
                                        <select
                                            class="select"
                                            prop:value=move || export_format.get()
                                            on:change=move |ev| set_export_format.set(event_target_value(&ev))
                                        >
                                            <option value="docx">{move || i18n.t("studio.export.docx", "Microsoft Word (.docx)")}</option>
                                            <option value="md">{move || i18n.t("studio.export.md", "Markdown (.md)")}</option>
                                            <option value="html">{move || i18n.t("studio.export.html", "Standalone Web Page (.html)")}</option>
                                            <option value="png">{move || i18n.t("studio.export.png", "PNG Images (150 DPI)")}</option>
                                            <option value="jpeg">{move || i18n.t("studio.export.jpeg", "JPEG Images (150 DPI)")}</option>
                                        </select>
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_export
                                    >
                                        {move || i18n.t("studio.export.action", "Export Now…")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Compress) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.t("studio.compress.level", "Compression Level")}</label>
                                        <select
                                            class="select"
                                            prop:value=move || compress_preset.get()
                                            on:change=move |ev| set_compress_preset.set(event_target_value(&ev))
                                        >
                                            <option value="light">{move || i18n.t("studio.compress.light", "Light (85% JPEG, 2400px)")}</option>
                                            <option value="balanced">{move || i18n.t("studio.compress.balanced", "Balanced (68% JPEG, 1600px)")}</option>
                                            <option value="extreme">{move || i18n.t("studio.compress.extreme", "Extreme (45% JPEG, 1100px)")}</option>
                                        </select>
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_compress
                                    >
                                        {move || i18n.t("studio.compress.action", "Compress & Save…")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Organize) | Some(StudioToolId::Burst) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.t("studio.split.ranges", "Extract Page Ranges")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || split_spec.get()
                                            on:input=move |ev| set_split_spec.set(event_target_value(&ev))
                                            placeholder="1-3, 5"
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_split
                                    >
                                        {svg_icon(IC_SCISSORS, 13, "currentColor")}
                                        " " {move || i18n.t("studio.split.extract_btn", "Extract Range…")}
                                    </button>
                                    <div style="border-top:1px solid var(--border);padding-top:8px">
                                        <label>{move || i18n.t("studio.split.burst_label", "Burst Into Chunks (Pages per file)")}</label>
                                        <input
                                            type="number"
                                            class="input"
                                            min="1"
                                            max=move || tab.with(|t| t.meta.page_count.to_string())
                                            prop:value=move || burst_size.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                                    set_burst_size.set(v.max(1));
                                                }
                                            }
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn"
                                        disabled=move || busy.get()
                                        on:click=handle_burst
                                    >
                                        {move || i18n.t("studio.split.burst_btn", "Burst to Folder…")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Crop) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.tf("studio.crop.label", "Trim All Margins ({pct}%)", &[("pct", &crop_margin_pct.get().to_string())])}</label>
                                        <input
                                            type="range"
                                            min="1"
                                            max="25"
                                            prop:value=move || crop_margin_pct.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                                    set_crop_margin_pct.set(v.clamp(1, 25));
                                                }
                                            }
                                            style="width:100%"
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_crop
                                    >
                                        {move || i18n.t("studio.crop.action", "Apply Crop Live")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Bates) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.t("studio.bates.header", "Header Text")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || header_text.get()
                                            on:input=move |ev| set_header_text.set(event_target_value(&ev))
                                            placeholder=move || i18n.t("studio.bates.header_ph", "Company / Case Title")
                                        />
                                    </div>
                                    <div>
                                        <label>{move || i18n.t("studio.bates.footer", "Footer Text")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || footer_text.get()
                                            on:input=move |ev| set_footer_text.set(event_target_value(&ev))
                                            placeholder=move || i18n.t("studio.bates.footer_ph", "Confidential")
                                        />
                                    </div>
                                    <div>
                                        <label>{move || i18n.t("studio.bates.prefix", "Bates Prefix")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || bates_prefix.get()
                                            on:input=move |ev| set_bates_prefix.set(event_target_value(&ev))
                                            placeholder="EXH-"
                                        />
                                    </div>
                                    <label style="display:flex;align-items:center;gap:6px;cursor:pointer">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || include_page_nums.get()
                                            on:change=move |ev| set_include_page_nums.set(event_target_checked(&ev))
                                        />
                                        {move || i18n.t("studio.bates.page_nums", "Include \"Page N of M\"")}
                                    </label>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_bates
                                    >
                                        {move || i18n.t("studio.apply_live", "Apply Live")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Watermark) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>{move || i18n.t("studio.watermark.text", "Watermark Text")}</label>
                                        <input
                                            class="input"
                                            prop:value=move || watermark_text.get()
                                            on:input=move |ev| set_watermark_text.set(event_target_value(&ev))
                                        />
                                    </div>
                                    <div>
                                        <label>{move || i18n.tf("studio.watermark.opacity", "Opacity ({pct}%)", &[("pct", &((watermark_opacity.get() * 100.0).round() as u32).to_string())])}</label>
                                        <input
                                            type="range"
                                            min="0.08"
                                            max="0.6"
                                            step="0.04"
                                            prop:value=move || format!("{:.2}", watermark_opacity.get())
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                                    set_watermark_opacity.set(v.clamp(0.08, 0.6));
                                                }
                                            }
                                            style="width:100%"
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=handle_watermark
                                    >
                                        {move || i18n.t("studio.watermark.action", "Apply Watermark Live")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(StudioToolId::Protect) | Some(StudioToolId::Unlock) => view! {
                                <div class="tool-config-box">
                                    <div>
                                        <label>
                                            {move || if active_tool.get() == Some(StudioToolId::Protect) {
                                                i18n.t("studio.protect.label", "New AES-256 Password")
                                            } else {
                                                i18n.t("studio.unlock.label", "Current PDF Password")
                                            }}
                                        </label>
                                        <input
                                            type="password"
                                            class="input"
                                            prop:value=move || password_input.get()
                                            on:input=move |ev| set_password_input.set(event_target_value(&ev))
                                            placeholder=move || i18n.t("studio.password_ph", "Enter password…")
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get() || password_input.get().is_empty()
                                        on:click=handle_protect_or_unlock
                                    >
                                        {move || if active_tool.get() == Some(StudioToolId::Protect) {
                                            i18n.t("studio.protect.action", "Encrypt & Save…")
                                        } else {
                                            i18n.t("studio.unlock.action", "Unlock & Save…")
                                        }}
                                    </button>
                                </div>
                            }.into_any(),

                            _ => ().into_any(),
                        }}
                    </aside>
                    <div
                        class=move || if resizing_left.get() { "sidebar-resizer dragging" } else { "sidebar-resizer" }
                        title=move || i18n.t("ui.resize_sidebar", "Drag to resize sidebar · Double-click to reset")
                        on:dblclick=move |_| {
                            set_left_drawer_w.set(252.0);
                            tauri_api::storage_set("paperbat.studio.left_w", "252");
                        }
                        on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                            ev.prevent_default();
                            if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                let _ = el.set_pointer_capture(ev.pointer_id());
                            }
                            set_resizing_left.set(true);
                            resize_anchor.set_value(Some((ev.client_x() as f32, left_drawer_w.get_untracked())));
                        }
                        on:pointermove=move |ev: leptos::ev::PointerEvent| {
                            if !resizing_left.get_untracked() {
                                return;
                            }
                            if let Some((start_x, start_w)) = resize_anchor.get_value() {
                                let next = (start_w + (ev.client_x() as f32 - start_x)).clamp(180.0, 480.0);
                                set_left_drawer_w.set(next);
                            }
                        }
                        on:pointerup=move |_| {
                            if resizing_left.get_untracked() {
                                set_resizing_left.set(false);
                                resize_anchor.set_value(None);
                                tauri_api::storage_set("paperbat.studio.left_w", &(left_drawer_w.get_untracked().round() as i32).to_string());
                            }
                        }
                        on:pointercancel=move |_| {
                            set_resizing_left.set(false);
                            resize_anchor.set_value(None);
                        }
                    />
                </Show>

                // 3 & 4. Center Document Canvas + Floating Quick Action Rail
                <section class="canvas-area">
                    <Show when=move || document_translation_progress.with(|(_, total)| *total > 0)>
                        <div class="document-translation-status" role="status" aria-live="polite">
                            <strong>{move || {
                                let (current, total) = document_translation_progress.get();
                                if document_translation_cancelled.get() {
                                    i18n.t("translation.document_cancelled", "Document translation cancelled")
                                } else if document_translation_running.get() {
                                    i18n.tf("translation.document_progress", "Translating page {current} of {total}", &[("current", &current.to_string()), ("total", &total.to_string())])
                                } else {
                                    i18n.t("translation.document_complete", "Document translation complete")
                                }
                            }}</strong>
                            <Show when=move || document_translation_fallback.with(Option::is_some)>
                                <span>{move || document_translation_fallback.with(|reason| reason.as_ref().map(|r| format!("{r} {}", i18n.t("translation.fallback", "Using Local instead."))).unwrap_or_default())}</span>
                            </Show>
                            <Show when=has_document_translation_errors>
                                <span class="document-translation-error" role="alert">
                                    {move || i18n.tf("translation.document_errors", "{count} translation errors", &[("count", &document_translation_error_count.get().to_string())])}
                                    " · "
                                    {move || document_translation_errors.with(|errors| errors.last().cloned().unwrap_or_default())}
                                </span>
                            </Show>
                        </div>
                    </Show>
                    <div class="floating-quick-bar">
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Select { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.select", "Select / View (V or Esc)")
                            on:click=move |_| set_quick_mode.set(QuickMode::Select)
                        >
                            {svg_icon(IC_POINTER, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Hand { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.hand", "Hand Pan Tool (H) — Drag to scroll")
                            on:click=move |_| set_quick_mode.set(QuickMode::Hand)
                        >
                            {svg_icon(IC_HAND, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::EditContent { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.edit", "Edit Existing Text & Images (E)")
                            on:click=move |_| activate_mode(QuickMode::EditContent)
                        >
                            {svg_icon(IC_EDIT, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Comment { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.comment", "Sticky Note Comment (S)")
                            on:click=move |_| activate_mode(QuickMode::Comment)
                        >
                            {svg_icon(IC_COMMENT, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Highlight { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.highlight", "Highlight Region (U)")
                            on:click=move |_| activate_mode(QuickMode::Highlight)
                        >
                            {svg_icon(IC_HIGHLIGHT, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Draw { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.draw", "Freehand Ink Draw (D)")
                            on:click=move |_| activate_mode(QuickMode::Draw)
                        >
                            {svg_icon(IC_PEN, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Text { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.text", "Add New Text (T)")
                            on:click=move |_| activate_mode(QuickMode::Text)
                        >
                            {svg_icon(IC_TYPE, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Sign { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("tools.sign.label", "Fill & Sign")
                            on:click=move |_| activate_mode(QuickMode::Sign)
                        >
                            {svg_icon(IC_PEN, 16, "#a78bfa")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Stamp { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("tools.stamp.label", "Add Stamp")
                            on:click=move |_| activate_mode(QuickMode::Stamp)
                        >
                            {svg_icon(IC_STAMP, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if quick_mode.get() == QuickMode::Redact { "quick-tool-btn active" } else { "quick-tool-btn" }
                            title=move || i18n.t("studio.quick.redact", "Permanent Black Redact")
                            on:click=move |_| activate_mode(QuickMode::Redact)
                        >
                            {svg_icon(IC_EYE_OFF, 16, "currentColor")}
                        </button>
                    </div>

                    // Interactive Tool Action Banner
                    <Show when=move || quick_mode.get() != QuickMode::Select>
                        <div class="active-mode-banner">
                            {move || match quick_mode.get() {
                                QuickMode::EditContent => {
                                    if let Some(img) = selected_image_block.get() {
                                        let xname = img.xobject_name.clone();
                                        view! {
                                            <>
                                                <span style="color:#c084fc;font-weight:600">
                                                    {move || i18n.tf("studio.selected_image", "Selected Image ({name}):", &[("name", &xname)])}
                                                </span>
                                                <button
                                                    type="button"
                                                    class="btn btn-primary"
                                                    disabled=move || busy.get()
                                                    on:click=handle_replace_image
                                                >
                                                    {move || i18n.t("studio.replace_image", "Replace Image…")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn btn-danger"
                                                    disabled=move || busy.get()
                                                    on:click=handle_delete_image
                                                >
                                                    {svg_icon(IC_TRASH, 13, "currentColor")}
                                                    " " {move || i18n.t("studio.delete_image", "Delete Image")}
                                                </button>
                                            </>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <span>
                                                <strong>{move || i18n.t("studio.inplace_mode_title", "In-Place Edit Mode:")}</strong>
                                                " " {move || i18n.t("studio.inplace_mode_body", "Click any blue text box or violet image box on the page to edit live (edits are instant & undoable with")}
                                                " " <kbd>"Ctrl+Z"</kbd> ")."
                                            </span>
                                        }.into_any()
                                    }
                                }
                                QuickMode::Text => view! {
                                    <>
                                        <span>{move || i18n.t("studio.add_text_hint", "Click page to place text:")}</span>
                                        <input
                                            class="input"
                                            style="width:155px"
                                            prop:value=move || text_draft.get()
                                            on:input=move |ev| set_text_draft.set(event_target_value(&ev))
                                        />
                                        <select
                                            class="select"
                                            style="width:132px"
                                            prop:value=move || text_family.get()
                                            on:change=move |ev| set_text_family.set(event_target_value(&ev))
                                        >
                                            <option value="sans">{move || i18n.t("editor.font_sans", "Sans (Helvetica)")}</option>
                                            <option value="serif">{move || i18n.t("editor.font_serif", "Serif (Times)")}</option>
                                            <option value="mono">{move || i18n.t("editor.font_mono", "Mono (Courier)")}</option>
                                            {move || {
                                                let fonts = system_fonts.get();
                                                if fonts.is_empty() {
                                                    ().into_any()
                                                } else {
                                                    let grp_label = i18n.t("editor.sys_fonts", "System Fonts");
                                                    view! {
                                                        <optgroup label=grp_label>
                                                            {fonts.into_iter().map(|f| {
                                                                let v = f.family.clone();
                                                                view! { <option value=v>{f.family}</option> }
                                                            }).collect_view()}
                                                        </optgroup>
                                                    }.into_any()
                                                }
                                            }}
                                        </select>
                                        <input
                                            type="number"
                                            class="input"
                                            style="width:56px"
                                            min="4"
                                            max="144"
                                            step="0.5"
                                            prop:value=move || format_font_size(text_size.get())
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                                    set_text_size.set(v.clamp(4.0, 144.0));
                                                }
                                            }
                                        />
                                        <button type="button" class="wb-btn" on:click=move |_| set_text_size.update(|s| *s = step_font_size(*s, true))>"A^"</button>
                                        <button type="button" class="wb-btn" on:click=move |_| set_text_size.update(|s| *s = step_font_size(*s, false))>"Av"</button>
                                        <button
                                            type="button"
                                            class=move || if text_bold.get() { "wb-btn active" } else { "wb-btn" }
                                            style="font-weight:800"
                                            on:click=move |_| set_text_bold.update(|b| *b = !*b)
                                        >"B"</button>
                                        <button
                                            type="button"
                                            class=move || if text_italic.get() { "wb-btn active" } else { "wb-btn" }
                                            style="font-style:italic;font-family:Georgia,serif"
                                            on:click=move |_| set_text_italic.update(|b| *b = !*b)
                                        >"I"</button>
                                        <button
                                            type="button"
                                            class=move || if text_underline.get() { "wb-btn active" } else { "wb-btn" }
                                            style="text-decoration:underline"
                                            on:click=move |_| set_text_underline.update(|b| *b = !*b)
                                        >"U"</button>
                                        <button
                                            type="button"
                                            class=move || if text_strikethrough.get() { "wb-btn active" } else { "wb-btn" }
                                            style="text-decoration:line-through"
                                            on:click=move |_| set_text_strikethrough.update(|b| *b = !*b)
                                        >"S"</button>
                                        <button
                                            type="button"
                                            class=move || if text_script.get() == "sub" { "wb-btn active" } else { "wb-btn" }
                                            on:click=move |_| set_text_script.update(|s| *s = if s == "sub" { "normal".to_string() } else { "sub".to_string() })
                                        >"x₂"</button>
                                        <button
                                            type="button"
                                            class=move || if text_script.get() == "sup" { "wb-btn active" } else { "wb-btn" }
                                            on:click=move |_| set_text_script.update(|s| *s = if s == "sup" { "normal".to_string() } else { "sup".to_string() })
                                        >"x²"</button>
                                        <button
                                            type="button"
                                            class=move || if text_align.get() == "left" { "wb-btn active" } else { "wb-btn" }
                                            on:click=move |_| set_text_align.set("left".to_string())
                                        >"⫷"</button>
                                        <button
                                            type="button"
                                            class=move || if text_align.get() == "center" { "wb-btn active" } else { "wb-btn" }
                                            on:click=move |_| set_text_align.set("center".to_string())
                                        >"≡"</button>
                                        <button
                                            type="button"
                                            class=move || if text_align.get() == "right" { "wb-btn active" } else { "wb-btn" }
                                            on:click=move |_| set_text_align.set("right".to_string())
                                        >"⫸"</button>
                                        <input
                                            type="color"
                                            class="color-picker-input"
                                            title=move || i18n.t("editor.color_picker", "Text color")
                                            prop:value=move || text_color_hex.get()
                                            on:input=move |ev| set_text_color_hex.set(event_target_value(&ev))
                                        />
                                        <button
                                            type="button"
                                            class=move || if text_highlight.with(Option::is_some) { "wb-btn active" } else { "wb-btn" }
                                            title=move || i18n.t("editor.highlight", "Highlight")
                                            on:click=move |_| set_text_highlight.update(|h| *h = if h.is_some() { None } else { Some("#fef08a".to_string()) })
                                        >"▟"</button>
                                    </>
                                }.into_any(),
                                QuickMode::Comment => view! {
                                    <>
                                        <span>{move || i18n.t("studio.comment_hint", "Click page to drop sticky note:")}</span>
                                        <input
                                            class="input"
                                            style="width:240px"
                                            prop:value=move || note_comment.get()
                                            on:input=move |ev| set_note_comment.set(event_target_value(&ev))
                                        />
                                    </>
                                }.into_any(),
                                QuickMode::Draw => view! {
                                    <>
                                        <span>{move || i18n.tf("studio.draw_hint", "Draw directly on page ({count} strokes):", &[("count", &ink_strokes.with(Vec::len).to_string())])}</span>
                                        {TEXT_COLORS.iter().copied().map(|c| {
                                            view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| set_ink_color.set(c)
                                                    style=move || format!(
                                                        "width:20px;height:20px;border-radius:50%;background:{};border:{};cursor:pointer",
                                                        c.css,
                                                        if ink_color.get().css == c.css { "2px solid var(--blue)" } else { "2px solid transparent" }
                                                    )
                                                />
                                            }
                                        }).collect_view()}
                                        <button
                                            type="button"
                                            class="btn"
                                            on:click=move |_| set_ink_strokes.set(Vec::new())
                                        >
                                            {move || i18n.t("studio.clear_ink", "Clear Ink")}
                                        </button>
                                    </>
                                }.into_any(),
                                QuickMode::Highlight => view! {
                                    <span>{move || i18n.t("studio.highlight_hint", "Click, drag or resize the yellow highlight box, then click Apply.")}</span>
                                }.into_any(),
                                QuickMode::Redact => view! {
                                    <span style="color:var(--danger)">
                                        {move || i18n.t("studio.redact_hint", "Click, drag or resize the black redaction box over sensitive info, then click Apply.")}
                                    </span>
                                }.into_any(),
                                QuickMode::InsertImage => view! {
                                    <span>{move || i18n.t("studio.image_hint", "Drag or resize the image box, then click Apply to embed into the PDF.")}</span>
                                }.into_any(),
                                QuickMode::Stamp => view! {
                                    <>
                                        <span>{move || i18n.t("studio.stamp_label", "Stamp:")}</span>
                                        <select
                                            class="select"
                                            style="width:150px"
                                            prop:value=move || stamp_index.get().to_string()
                                            on:change=move |ev| {
                                                if let Ok(idx) = event_target_value(&ev).parse::<usize>() {
                                                    set_stamp_index.set(idx.min(STAMP_PRESETS.len() - 1));
                                                }
                                            }
                                        >
                                            {STAMP_PRESETS.iter().enumerate().map(|(i, s)| {
                                                let skey = s.key;
                                                let slabel = s.label;
                                                view! { <option value=i.to_string()>{move || i18n.t(skey, slabel)}</option> }
                                            }).collect_view()}
                                        </select>
                                    </>
                                }.into_any(),
                                QuickMode::Sign => view! {
                                    <>
                                        <span>
                                            {move || if pending_sig.with(Option::is_some) {
                                                i18n.t("sig.drag_hint", "Drag or resize signature, choose pages, then Apply.")
                                            } else {
                                                i18n.t("sig.create_first", "Draw or type your signature first.")
                                            }}
                                        </span>
                                        <Show when=move || pending_sig.with(Option::is_some)>
                                            <select
                                                class="select"
                                                style="width:130px"
                                                prop:value=move || sig_scope.get()
                                                on:change=move |ev| set_sig_scope.set(event_target_value(&ev))
                                            >
                                                <option value="current">{move || i18n.t("sig.scope_current", "Current page")}</option>
                                                <option value="all">{move || i18n.t("sig.scope_all", "All pages")}</option>
                                                <option value="range">{move || i18n.t("sig.scope_range", "Page range...")}</option>
                                            </select>
                                            <Show when=move || sig_scope.get() == "range">
                                                <input
                                                    class="input"
                                                    style="width:92px"
                                                    placeholder="1,3-5"
                                                    prop:value=move || sig_range_input.get()
                                                    on:input=move |ev| set_sig_range_input.set(event_target_value(&ev))
                                                />
                                            </Show>
                                        </Show>
                                    </>
                                }.into_any(),
                                QuickMode::Hand => view! {
                                    <span>
                                        <strong>{move || i18n.t("studio.hand_title", "Hand Pan Tool (H):")}</strong>
                                        " " {move || i18n.t("studio.hand_body", "Click and drag anywhere on the page to scroll smoothly. Press V or Esc to return to Select.")}
                                    </span>
                                }.into_any(),
                                QuickMode::Select => ().into_any(),
                            }}

                            <Show when=move || {
                                let m = quick_mode.get();
                                m != QuickMode::EditContent
                                    && m != QuickMode::Hand
                                    && (m != QuickMode::Sign || pending_sig.with(Option::is_some))
                                    && (m != QuickMode::Draw || !ink_strokes.with(Vec::is_empty))
                            }>
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    disabled=move || busy.get()
                                    on:click=handle_apply_interactive
                                >
                                    {svg_icon(IC_CHECK, 13, "currentColor")}
                                    " " {move || i18n.t("studio.apply_live", "Apply Live")}
                                </button>
                            </Show>

                            <button
                                type="button"
                                class="btn"
                                on:click=move |_| {
                                    set_quick_mode.set(QuickMode::Select);
                                    set_selected_text_block.set(None);
                                    set_selected_image_block.set(None);
                                    set_pending_sig.set(None);
                                    set_pending_sig_aspect.set(None);
                                    set_pending_insert_image.set(None);
                                    set_pending_insert_image_preview.set(None);
                                    set_pending_insert_image_aspect.set(None);
                                    set_ink_strokes.set(Vec::new());
                                }
                            >
                                {move || i18n.t("common.done", "Done")}
                            </button>
                        </div>
                    </Show>

                    // Scrollable PDF Page Viewport (continuous multi-page scroll + eager preloading + Presentation Mode)
                    <div
                        node_ref=viewer_ref
                        class="viewer-scroll"
                        on:scroll=move |_| {
                            if presentation_mode.get_untracked()
                                || js_sys::Date::now() < programmatic_scroll_until.get_value()
                            {
                                return;
                            }
                            let Some(v) = viewer_ref.get_untracked() else {
                                return;
                            };
                            let vr = v.get_bounding_client_rect();
                            let mid_y = vr.top() + vr.height() * 0.42;
                            let count = pages.with_untracked(Vec::len);
                            let mut best_idx = active_index.get_untracked();
                            let mut best_dist = f64::MAX;
                            for i in 0..count {
                                if let Some(el) = active_stage_el(i) {
                                    let r = el.get_bounding_client_rect();
                                    if r.top() <= mid_y && r.bottom() >= mid_y {
                                        best_idx = i;
                                        break;
                                    }
                                    let center = (r.top() + r.bottom()) * 0.5;
                                    let d = (center - mid_y).abs();
                                    if d < best_dist {
                                        best_dist = d;
                                        best_idx = i;
                                    }
                                }
                            }
                            if best_idx != active_index.get_untracked() {
                                set_active_index.set(best_idx);
                            }
                        }
                        on:pointerdown=move |ev: web_sys::PointerEvent| {
                            if quick_mode.get_untracked() == QuickMode::Hand
                                && let Some(el) = viewer_ref.get_untracked()
                            {
                                hand_pan_origin.set_value(Some((
                                    ev.client_x(),
                                    ev.client_y(),
                                    el.scroll_left(),
                                    el.scroll_top(),
                                )));
                            }
                        }
                        on:pointermove=move |ev: web_sys::PointerEvent| {
                            if quick_mode.get_untracked() == QuickMode::Hand
                                && let Some((sx, sy, sl, st)) = hand_pan_origin.get_value()
                                && let Some(el) = viewer_ref.get_untracked()
                            {
                                el.set_scroll_left(sl - (ev.client_x() - sx));
                                el.set_scroll_top(st - (ev.client_y() - sy));
                            }
                        }
                        on:pointerup=move |_: web_sys::PointerEvent| {
                            hand_pan_origin.set_value(None);
                        }
                        on:touchstart=move |ev: web_sys::TouchEvent| {
                            let touches = ev.touches();
                            if touches.length() == 2
                                && let (Some(t0), Some(t1)) = (touches.item(0), touches.item(1))
                            {
                                let dx = (t1.client_x() - t0.client_x()) as f64;
                                let dy = (t1.client_y() - t0.client_y()) as f64;
                                pinch_start_dist.set_value(Some((dx * dx + dy * dy).sqrt().max(1.0)));
                                pinch_start_zoom.set_value(visual_zoom.get_untracked());
                            }
                        }
                        on:touchmove=move |ev: web_sys::TouchEvent| {
                            let touches = ev.touches();
                            if touches.length() == 2
                                && let Some(start_dist) = pinch_start_dist.get_value()
                                && let (Some(t0), Some(t1)) = (touches.item(0), touches.item(1))
                            {
                                ev.prevent_default();
                                let dx = (t1.client_x() - t0.client_x()) as f64;
                                let dy = (t1.client_y() - t0.client_y()) as f64;
                                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                                let ratio = (dist / start_dist) as f32;
                                schedule_pinch_zoom(pinch_start_zoom.get_value() * ratio);
                            }
                        }
                        on:touchend=move |ev: web_sys::TouchEvent| {
                            if ev.touches().length() < 2 {
                                pinch_start_dist.set_value(None);
                            }
                        }
                    >
                        {move || {
                            let all_pages = pages.get();
                            let pres = presentation_mode.get();
                            let cur_idx = active_index.get();
                            let meta_pages = tab.with(|t| t.meta.pages.clone());
                            let render_list: Vec<(usize, OrganizeGridItem)> = if pres {
                                all_pages
                                    .into_iter()
                                    .enumerate()
                                    .filter(|(i, _)| *i == cur_idx)
                                    .collect()
                            } else {
                                all_pages.into_iter().enumerate().collect()
                            };
                            let _ = loading_page.get();

                            view! {
                                <div class="pages-column">
                                    {render_list.into_iter().map(|(idx, pitem)| {
                                        let src_page = pitem.source_page;
                                        let rot_delta = pitem.rotate_delta;
                                        let (raw_w, raw_h) = meta_pages
                                            .iter()
                                            .find(|mp| mp.page_number == src_page)
                                            .map(|mp| (mp.width_pt.max(120.0), mp.height_pt.max(120.0)))
                                            .unwrap_or((595.28, 841.89));
                                        // inspect_pdf already returns displayed (rotated) dimensions; only swap for unsaved UI rotation.
                                        let swap = (rot_delta % 180).abs() == 90;
                                        let (base_w, base_h) = if swap { (raw_h, raw_w) } else { (raw_w, raw_h) };
                                        let is_active_page = move || active_index.get() == idx;
                                        let stage_id = format!("pdf-page-stage-{idx}");

                                        let has_inline_translation = move || {
                                            document_translation_show.get()
                                                && document_translation_pages
                                                    .with(|map| map.contains_key(&src_page))
                                        };
                                        view! {
                                            <div class="translated-page-pair">
                                            <div
                                                id=stage_id
                                                class=move || {
                                                    let mut cls = if is_active_page() {
                                                        "page-stage active-page"
                                                    } else {
                                                        "page-stage"
                                                    }
                                                    .to_string();
                                                    if has_inline_translation() {
                                                        cls.push_str(" inline-translation-active");
                                                    }
                                                    cls
                                                }
                                                style=move || {
                                                    let vis = visual_zoom.get();
                                                    let w = base_w * vis;
                                                    let h = base_h * vis;
                                                    let cursor = match quick_mode.get() {
                                                        QuickMode::Hand => "grab",
                                                        QuickMode::Text | QuickMode::Comment | QuickMode::Draw => "crosshair",
                                                        _ => "default",
                                                    };
                                                    if has_inline_translation() {
                                                        format!("width:{w:.1}px;min-height:{h:.1}px;height:auto;cursor:{cursor};")
                                                    } else {
                                                        format!("width:{w:.1}px;height:{h:.1}px;cursor:{cursor};")
                                                    }
                                                }
                                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                    if !is_active_page() {
                                                        set_active_index.set(idx);
                                                    }
                                                    on_stage_pointer_down(ev);
                                                }
                                                on:pointermove=on_stage_pointer_move
                                                on:pointerup=on_stage_pointer_up
                                            >
                                                <Show when=move || !has_inline_translation()>
                                                {move || {
                                                    if let Some(pimg) = rendered_pages.with(|m| m.get(&src_page).cloned()) {
                                                        let alt = format!("Page {src_page}");
                                                        let rot = rot_delta;
                                                        let inv = invert_page_dark.get();
                                                        let mut st = String::from("width:100%;height:100%;display:block;");
                                                        if rot != 0 {
                                                            st.push_str(&format!("transform:rotate({rot}deg);"));
                                                        }
                                                        if inv {
                                                            st.push_str("filter:invert(0.92) hue-rotate(180deg);");
                                                        }
                                                        view! {
                                                            <img
                                                                class="page-img"
                                                                src=pimg.data_url
                                                                alt=alt
                                                                draggable="false"
                                                                style=st
                                                            />
                                                        }.into_any()
                                                    } else {
                                                        view! {
                                                            <div class="page-placeholder">
                                                                {i18n.tf("common.page_n", "Page {page}", &[("page", &src_page.to_string())])}
                                                            </div>
                                                        }.into_any()
                                                    }
                                                }}
                                                </Show>

                                                <Show when=has_inline_translation>
                                                    {move || document_translation_pages.with(|map| map.get(&src_page).cloned()).map(|page_data| {
                                                        let rows = document_translation_rows(&page_data.blocks, &page_data.images);
                                                        let page_h_pt = page_data.page_height_pt.max(1.0);
                                                        let message = page_data.message;
                                                        let cancelled = document_translation_cancelled.get();
                                                        let inv = invert_page_dark.get();
                                                        let raster_url = rendered_pages.with(|m| m.get(&src_page).map(|p| p.data_url.clone()));
                                                        let page_style = move || {
                                                            let vis = visual_zoom.get();
                                                            let mut st = format!(
                                                                "min-height:{:.1}px;",
                                                                base_h * vis
                                                            );
                                                            if inv {
                                                                st.push_str("filter:invert(0.92) hue-rotate(180deg);");
                                                            }
                                                            st
                                                        };
                                                        view! {
                                                            <div class="inline-translation-page" style=page_style>
                                                                {message.map(|message| view! { <p class="inline-translation-note">{message}</p> })}
                                                                <div class="inline-translation-flow">
                                                                    {rows.into_iter().map(|row| {
                                                                        let gap_before = row.gap_before;
                                                                        let row_margin = move || {
                                                                            let vis = visual_zoom.get();
                                                                            let raw_px = gap_before * page_h_pt * vis;
                                                                            format!("margin-top:{:.1}px;", raw_px.clamp(4.0 * vis, 64.0 * vis))
                                                                        };
                                                                        match row.kind {
                                                                            DocumentTranslationRowKind::Image(img) => {
                                                                                let url_opt = raster_url.clone();
                                                                                let img_box_style = move || {
                                                                                    let vis = visual_zoom.get();
                                                                                    let h_px = (img.height * base_h * vis).max(16.0);
                                                                                    format!(
                                                                                        "margin-left:{:.3}%;width:{:.3}%;height:{:.1}px;",
                                                                                        img.x * 100.0,
                                                                                        img.width * 100.0,
                                                                                        h_px
                                                                                    )
                                                                                };
                                                                                let inner_img_style = format!(
                                                                                    "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%;",
                                                                                    -(img.x / img.width) * 100.0,
                                                                                    -(img.y / img.height) * 100.0,
                                                                                    (1.0 / img.width) * 100.0,
                                                                                    (1.0 / img.height) * 100.0,
                                                                                );
                                                                                view! {
                                                                                    <div class="inline-translation-row" style=row_margin>
                                                                                        {url_opt.map(|url| view! {
                                                                                            <div class="inline-translation-image" style=img_box_style>
                                                                                                <img src=url alt="" draggable="false" style=inner_img_style />
                                                                                            </div>
                                                                                        })}
                                                                                    </div>
                                                                                }.into_any()
                                                                            }
                                                                            DocumentTranslationRowKind::TextRow(row_blocks) => {
                                                                                let (grid_template, cell_cols) = document_translation_row_grid(&row_blocks);
                                                                                let row_style = move || {
                                                                                    let vis = visual_zoom.get();
                                                                                    let raw_px = gap_before * page_h_pt * vis;
                                                                                    format!(
                                                                                        "margin-top:{:.1}px;grid-template-columns:{grid_template};",
                                                                                        raw_px.clamp(4.0 * vis, 64.0 * vis)
                                                                                    )
                                                                                };
                                                                                view! {
                                                                                    <div class="inline-translation-row inline-translation-text-row" style=row_style>
                                                                                        {row_blocks.into_iter().zip(cell_cols).map(|(block, col_idx)| {
                                                                                            let block_op_idx = block.op_index;
                                                                                            let fam = css_font_family(&block.font_family);
                                                                                            let weight = if block.is_bold { "700" } else { "400" };
                                                                                            let font_style = if block.is_italic { "italic" } else { "normal" };
                                                                                            let align = match block.detected_align.as_str() {
                                                                                                "center" => "center",
                                                                                                "right" => "right",
                                                                                                _ => "start",
                                                                                            };
                                                                                            let src_fs = block.font_size;
                                                                                            let color_hex = block.color_hex.clone();
                                                                                            let source_style = move || {
                                                                                                let vis = visual_zoom.get();
                                                                                                format!(
                                                                                                    "font-family:{fam};font-size:{:.2}px;font-weight:{weight};font-style:{font_style};color:{color_hex};text-align:{align};",
                                                                                                    (src_fs * vis).clamp(8.5, 48.0)
                                                                                                )
                                                                                            };
                                                                                            let target_style = move || {
                                                                                                let vis = visual_zoom.get();
                                                                                                format!(
                                                                                                    "font-size:{:.2}px;",
                                                                                                    (src_fs * 0.94 * vis).clamp(9.0, 36.0)
                                                                                                )
                                                                                            };
                                                                                            let translated = block.translation.unwrap_or_else(|| {
                                                                                                block.error.clone().unwrap_or_else(|| if cancelled {
                                                                                                    i18n.t("translation.document_not_translated", "Not translated")
                                                                                                } else {
                                                                                                    i18n.t("translation.document_pending", "Waiting for translation…")
                                                                                                })
                                                                                            });
                                                                                            let cell_class = if block.error.is_some() {
                                                                                                "inline-translation-cell failed"
                                                                                            } else {
                                                                                                "inline-translation-cell"
                                                                                            };
                                                                                            let cell_style = format!("grid-column:{col_idx};");
                                                                                            view! {
                                                                                                <div class=cell_class style=cell_style>
                                                                                                    <div class="inline-translation-source" style=source_style>{block.source}</div>
                                                                                                    <div class="inline-translation-target" dir="auto" style=target_style>{translated}</div>
                                                                                                    <button
                                                                                                        type="button"
                                                                                                        class="inline-translation-edit-btn"
                                                                                                        title=move || i18n.t("studio.edit_in_place", "Edit existing text and images (E)")
                                                                                                        on:click=move |ev: leptos::ev::MouseEvent| {
                                                                                                            ev.stop_propagation();
                                                                                                            set_active_index.set(idx);
                                                                                                            set_document_translation_show.set(false);
                                                                                                            activate_mode(QuickMode::EditContent);
                                                                                                            if let Some(target_block) = editable_content.with_untracked(|c| {
                                                                                                                c.as_ref()
                                                                                                                    .filter(|content| content.page_number == src_page)
                                                                                                                    .and_then(|content| content.text_blocks.iter().find(|b| b.op_index == block_op_idx).cloned())
                                                                                                            }) {
                                                                                                                set_selected_image_block.set(None);
                                                                                                                set_edit_block_value.set(target_block.text.clone());
                                                                                                                set_edit_block_font_size.set(target_block.font_size);
                                                                                                                set_edit_block_font_family.set("original".to_string());
                                                                                                                set_edit_block_bold.set(
                                                                                                                    target_block.is_bold
                                                                                                                        || target_block.font_name.to_ascii_lowercase().contains("bold")
                                                                                                                );
                                                                                                                set_edit_block_italic.set(
                                                                                                                    target_block.is_italic
                                                                                                                        || target_block.font_name.to_ascii_lowercase().contains("italic")
                                                                                                                        || target_block.font_name.to_ascii_lowercase().contains("oblique")
                                                                                                                );
                                                                                                                set_edit_block_color_hex.set(rgb_to_hex(target_block.color));
                                                                                                                set_edit_block_pos_override.set(None);
                                                                                                                set_selected_text_block.set(Some(target_block));
                                                                                                            }
                                                                                                        }
                                                                                                    >
                                                                                                        {move || i18n.t("common.edit", "Edit")}
                                                                                                    </button>
                                                                                                </div>
                                                                                            }
                                                                                        }).collect_view()}
                                                                                    </div>
                                                                                }.into_any()
                                                                            }
                                                                        }
                                                                    }).collect_view()}
                                                                </div>
                                                            </div>
                                                        }
                                                    })}
                                                </Show>

                                                // Active-page interactive overlays (text selection, edit boxes, draw, sign, etc.)
                                                <Show when=move || is_active_page() && !has_inline_translation()>
                                                    // Transparent 1:1 Aligned Selectable Text Layer
                                                    <Show when=move || quick_mode.get() == QuickMode::Select && current_rotate_delta.get() == 0 && editable_content.with(Option::is_some)>
                                                        {move || {
                                                            let Some(content) = editable_content.get() else {
                                                                return ().into_any();
                                                            };
                                                            if content.page_number != src_page {
                                                                return ().into_any();
                                                            }
                                                            let page_w_pt = content.page_width_pt.max(1.0);
                                                            let page_h_pt = content.page_height_pt.max(1.0);
                                                            let spans = content.text_blocks.into_iter().map(|tb| {
                                                                let fs_cqh = ((tb.font_size / page_h_pt) * 100.0).clamp(0.4, 25.0);
                                                                let target_w_pt = tb.width * page_w_pt;
                                                                let natural_w_pt = measure_text_width_at_100px(
                                                                    &tb.text,
                                                                    &tb.font_family,
                                                                    tb.is_bold,
                                                                    tb.is_italic,
                                                                )
                                                                .map(|w100| w100 * (tb.font_size / 100.0))
                                                                .unwrap_or(target_w_pt);
                                                                let scale_x = if natural_w_pt > 0.5 {
                                                                    (target_w_pt / natural_w_pt).clamp(0.45, 2.25)
                                                                } else {
                                                                    1.0
                                                                };
                                                                let css_family = css_font_family(&tb.font_family);
                                                                let weight = if tb.is_bold { "700" } else { "400" };
                                                                let font_style = if tb.is_italic { "italic" } else { "normal" };
                                                                let style_str = format!(
                                                                    "left:{:.4}%;top:{:.4}%;height:{:.4}%;font-size:{:.4}cqh;font-family:{css_family};font-weight:{weight};font-style:{font_style};transform:scaleX({:.4});",
                                                                    tb.x * 100.0,
                                                                    tb.y * 100.0,
                                                                    tb.height * 100.0,
                                                                    fs_cqh,
                                                                    scale_x,
                                                                );
                                                                view! {
                                                                    <div class="pdf-text-span" style=style_str>{tb.text}</div>
                                                                }
                                                            }).collect_view();
                                                            view! {
                                                                <div class="pdf-text-layer" on:mouseup=move |ev: leptos::ev::MouseEvent| {
                                                                    // Only capture/translate text selection when the Translation side panel is open.
                                                                    if !translation_open.get_untracked() {
                                                                        return;
                                                                    }
                                                                    let Some(win) = web_sys::window() else { return; };
                                                                    let Some(layer) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return; };
                                                                    let Ok(Some(selection)) = win.get_selection() else { return; };
                                                                    let selected = selection.to_string().as_string().unwrap_or_default();
                                                                    let selected = selected.trim();
                                                                    if selected.is_empty() || selection.range_count() == 0 {
                                                                        return;
                                                                    }
                                                                    let Ok(range) = selection.get_range_at(0) else { return; };
                                                                    let Ok(ancestor) = range.common_ancestor_container() else { return; };
                                                                    if !layer.contains(Some(&ancestor)) {
                                                                        return;
                                                                    }
                                                                    set_translation_source.set(selected.to_owned());
                                                                    start_translation();
                                                                }>{spans}</div>
                                                            }.into_any()
                                                        }}
                                                    </Show>

                                                    // Clickable Bounding Boxes wrapped in container-type:size `.pdf-edit-layer` (fixes zoom-out scaling!)
                                                    <Show when=move || quick_mode.get() == QuickMode::EditContent && editable_content.with(Option::is_some)>
                                                        {move || {
                                                            let Some(content) = editable_content.get() else {
                                                                return ().into_any();
                                                            };
                                                            if content.page_number != src_page {
                                                                return ().into_any();
                                                            }
                                                            let img_boxes = content.image_blocks.into_iter().map(|img| {
                                                                let op_idx = img.op_index;
                                                                let img_for_click = img.clone();
                                                                let style_str = format!(
                                                                    "left:{}%;top:{}%;width:{}%;height:{}%",
                                                                    img.x * 100.0,
                                                                    img.y * 100.0,
                                                                    img.width * 100.0,
                                                                    img.height * 100.0
                                                                );
                                                                let xobj_name = img.xobject_name.clone();
                                                                view! {
                                                                    <div
                                                                        class=move || {
                                                                            if selected_image_block.with(|s| s.as_ref().map(|b| b.op_index) == Some(op_idx)) {
                                                                                "edit-bbox edit-bbox-image selected"
                                                                            } else {
                                                                                "edit-bbox edit-bbox-image"
                                                                            }
                                                                        }
                                                                        style=style_str
                                                                        title=move || i18n.tf("studio.bbox_img_title", "Click to replace or delete image ({name})", &[("name", &xobj_name)])
                                                                        on:click=move |ev: leptos::ev::MouseEvent| {
                                                                            ev.stop_propagation();
                                                                            set_selected_text_block.set(None);
                                                                            set_selected_image_block.set(Some(img_for_click.clone()));
                                                                        }
                                                                    />
                                                                }
                                                            }).collect_view();

                                                            let page_h_pt = content.page_height_pt.max(1.0);
                                                            let mut col_l: Option<f32> = None;
                                                            let mut col_r: Option<f32> = None;
                                                            for b in &content.text_blocks {
                                                                if b.angle_deg.abs() > 0.5 {
                                                                    continue;
                                                                }
                                                                if b.x >= 0.03 && b.x <= 0.28 {
                                                                    col_l = Some(col_l.map_or(b.x, |c| c.min(b.x)));
                                                                }
                                                                let br = b.x + b.width;
                                                                if (0.72..=0.97).contains(&br) {
                                                                    col_r = Some(col_r.map_or(br, |c| c.max(br)));
                                                                }
                                                            }
                                                            let (col_nx0, col_nx1) = match (col_l, col_r) {
                                                                (Some(l), Some(r)) if r - l >= 0.45 => (l, r),
                                                                (Some(l), _) => (l, (1.0 - l).max(l + 0.45).min(0.96)),
                                                                (_, Some(r)) => ((1.0 - r).min(r - 0.45).max(0.04), r),
                                                                _ => (0.09, 0.91),
                                                            };
                                                            let txt_boxes = content.text_blocks.into_iter().map(|tb| {
                                                                let op_idx = tb.op_index;
                                                                let tb_for_click = tb.clone();
                                                                let tb_orig_x = tb.x;
                                                                let tb_orig_y = tb.y;
                                                                let tb_w = tb.width;
                                                                let tb_h = tb.height;
                                                                let tb_font_name = tb.font_name.clone();
                                                                let is_sel = move || {
                                                                    selected_text_block.with(|s| s.as_ref().map(|b| b.op_index) == Some(op_idx))
                                                                };
                                                                let box_style = move || {
                                                                    if is_sel() {
                                                                        let pos_ov = edit_block_pos_override.get();
                                                                        let (bx, by) = pos_ov.unwrap_or((tb_orig_x, tb_orig_y));
                                                                        let n_lines = edit_block_value.get().split('\n').count().max(1) as f32;
                                                                        let eff_h = (tb_h * n_lines).min(0.85);
                                                                        let (fx, fw) = if edit_block_align_explicit.get() {
                                                                            (col_nx0, (col_nx1 - col_nx0).max(tb_w))
                                                                        } else if pos_ov.is_none() {
                                                                            match edit_block_align.get().as_str() {
                                                                                "center" => {
                                                                                    let cx = tb_orig_x + tb_w * 0.5;
                                                                                    let half = (cx - 0.04).min(0.96 - cx).max(tb_w * 0.5);
                                                                                    (cx - half, half * 2.0)
                                                                                }
                                                                                "right" => {
                                                                                    let right = (tb_orig_x + tb_w).min(0.96);
                                                                                    let lx = col_nx0.min(tb_orig_x);
                                                                                    (lx, (right - lx).max(tb_w))
                                                                                }
                                                                                _ => (
                                                                                    tb_orig_x,
                                                                                    (col_nx1 - tb_orig_x).max(tb_w).min(0.96 - tb_orig_x),
                                                                                ),
                                                                            }
                                                                        } else {
                                                                            (bx, (0.96 - bx).max(tb_w))
                                                                        };
                                                                        format!(
                                                                            "left:{}%;top:{}%;width:{}%;height:{}%",
                                                                            fx * 100.0,
                                                                            by * 100.0,
                                                                            fw * 100.0,
                                                                            eff_h * 100.0
                                                                        )
                                                                    } else {
                                                                        format!(
                                                                            "left:{}%;top:{}%;width:{}%;height:{}%",
                                                                            tb_orig_x * 100.0,
                                                                            tb_orig_y * 100.0,
                                                                            tb_w * 100.0,
                                                                            tb_h * 100.0
                                                                        )
                                                                    }
                                                                };
                                                                let orig_text_for_title = tb.text.clone();
                                                                let orig_fn_sv = StoredValue::new(tb_font_name.clone());
                                                                view! {
                                                                    <div
                                                                        class=move || {
                                                                            if is_sel() {
                                                                                "edit-bbox edit-bbox-text selected"
                                                                            } else {
                                                                                "edit-bbox edit-bbox-text"
                                                                            }
                                                                        }
                                                                        style=box_style
                                                                        title=move || i18n.tf("studio.bbox_txt_title", "Click to edit in-place: \"{text}\"", &[("text", &orig_text_for_title)])
                                                                        on:click=move |ev: leptos::ev::MouseEvent| {
                                                                            ev.stop_propagation();
                                                                            if !is_sel() {
                                                                                set_selected_image_block.set(None);
                                                                                set_edit_block_value.set(tb_for_click.text.clone());
                                                                                set_edit_block_font_size.set(tb_for_click.font_size);
                                                                                set_edit_block_font_family.set("original".to_string());
                                                                                set_edit_block_bold.set(
                                                                                    tb_for_click.is_bold
                                                                                        || tb_for_click.font_name.to_ascii_lowercase().contains("bold")
                                                                                );
                                                                                set_edit_block_italic.set(
                                                                                    tb_for_click.is_italic
                                                                                        || tb_for_click.font_name.to_ascii_lowercase().contains("italic")
                                                                                        || tb_for_click.font_name.to_ascii_lowercase().contains("oblique")
                                                                                );
                                                                                set_edit_block_underline.set(false);
                                                                                set_edit_block_strikethrough.set(false);
                                                                                set_edit_block_color_hex.set(rgb_to_hex(tb_for_click.color));
                                                                                set_edit_block_align.set(if tb_for_click.detected_align.is_empty() {
                                                                                    "left".to_string()
                                                                                } else {
                                                                                    tb_for_click.detected_align.clone()
                                                                                });
                                                                                set_edit_block_align_explicit.set(false);
                                                                                set_edit_block_highlight.set(None);
                                                                                set_edit_block_script.set("normal".to_string());
                                                                                set_edit_block_letter_spacing.set(0.0);
                                                                                set_edit_block_line_height.set(1.2);
                                                                                set_edit_block_pos_override.set(None);
                                                                                set_popover_offset.set((0.0, 0.0));
                                                                                set_selected_text_block.set(Some(tb_for_click.clone()));
                                                                                match edit_dock.get_untracked() {
                                                                                    EditDock::Left => set_left_open.set(true),
                                                                                    EditDock::Right => set_right_tab.set(Some(RightDrawerTab::TextEdit)),
                                                                                    EditDock::Float => {}
                                                                                }
                                                                            }
                                                                        }
                                                                    >
                                                                        <Show when=is_sel>
                                                                            <div
                                                                                class="inline-bbox-drag-handle"
                                                                                on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                                                                                    ev.stop_propagation();
                                                                                    if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                                                                        let _ = el.set_pointer_capture(ev.pointer_id());
                                                                                    }
                                                                                    let (ox, oy) = edit_block_pos_override.get_untracked().unwrap_or((tb_orig_x, tb_orig_y));
                                                                                    set_edit_block_align_explicit.set(false);
                                                                                    bbox_drag.set_value(Some((ev.client_x(), ev.client_y(), ox, oy)));
                                                                                }
                                                                                on:pointermove=move |ev: leptos::ev::PointerEvent| {
                                                                                    if let Some((sx, sy, ox, oy)) = bbox_drag.get_value()
                                                                                        && let Some(stage) = active_stage_el(active_index.get_untracked())
                                                                                    {
                                                                                        let b = stage.get_bounding_client_rect();
                                                                                        if b.width() > 0.0 && b.height() > 0.0 {
                                                                                            let nx = (ox + (ev.client_x() - sx) as f32 / b.width() as f32).clamp(0.0, 0.96);
                                                                                            let ny = (oy + (ev.client_y() - sy) as f32 / b.height() as f32).clamp(0.0, 0.96);
                                                                                            set_edit_block_pos_override.set(Some((nx, ny)));
                                                                                        }
                                                                                    }
                                                                                }
                                                                                on:pointerup=move |_| bbox_drag.set_value(None)
                                                                                on:pointercancel=move |_| bbox_drag.set_value(None)
                                                                            >
                                                                                {move || i18n.t("editor.drag_box", "Move")}
                                                                            </div>
                                                                            <textarea
                                                                                class="inline-bbox-editor"
                                                                                style=move || {
                                                                                    let script_scale = if matches!(edit_block_script.get().as_str(), "sub" | "sup") {
                                                                                        0.62
                                                                                    } else {
                                                                                        1.0
                                                                                    };
                                                                                    let fs_cqh = ((edit_block_font_size.get() * script_scale / page_h_pt) * 100.0).clamp(0.45, 22.0);
                                                                                    let fam = orig_fn_sv.with_value(|name| family_to_css(&edit_block_font_family.get(), name));
                                                                                    let fw = if edit_block_bold.get() { "700" } else { "400" };
                                                                                    let fst = if edit_block_italic.get() { "italic" } else { "normal" };
                                                                                    let dec = match (edit_block_underline.get(), edit_block_strikethrough.get()) {
                                                                                        (true, true) => "underline line-through",
                                                                                        (true, false) => "underline",
                                                                                        (false, true) => "line-through",
                                                                                        (false, false) => "none",
                                                                                    };
                                                                                    let col = edit_block_color_hex.get();
                                                                                    let bg = edit_block_highlight.get().unwrap_or_else(|| "rgba(255,255,255,0.94)".to_string());
                                                                                    let align = edit_block_align.get();
                                                                                    let ls = edit_block_letter_spacing.get();
                                                                                    let lh = edit_block_line_height.get();
                                                                                    format!(
                                                                                        "font-family:{fam};font-size:{fs_cqh:.3}cqh;font-weight:{fw};font-style:{fst};text-decoration:{dec};color:{col};background:{bg};text-align:{align};letter-spacing:{ls:.2}px;line-height:{lh:.2}"
                                                                                    )
                                                                                }
                                                                                prop:value=move || edit_block_value.get()
                                                                                on:input=move |ev| set_edit_block_value.set(event_target_value(&ev))
                                                                                on:click=move |ev: leptos::ev::MouseEvent| ev.stop_propagation()
                                                                                on:pointerdown=move |ev: leptos::ev::PointerEvent| ev.stop_propagation()
                                                                            />
                                                                        </Show>
                                                                    </div>
                                                                }
                                                            }).collect_view();

                                                            view! {
                                                                <div class="pdf-edit-layer">
                                                                    {img_boxes}
                                                                    {txt_boxes}
                                                                </div>
                                                            }.into_any()
                                                        }}

                                                        {move || {
                                                            if edit_dock.get() == EditDock::Float {
                                                                selected_text_block.get().map(|tb| render_word_editor(tb, true)).into_any()
                                                            } else {
                                                                ().into_any()
                                                            }
                                                        }}
                                                    </Show>

                                                    // Freehand vector ink live preview (point-scaled to match PDF stroke width 2.6pt)
                                                    <Show when=move || quick_mode.get() == QuickMode::Draw && !ink_strokes.with(Vec::is_empty)>
                                                        <svg
                                                            viewBox=format!("0 0 {base_w:.2} {base_h:.2}")
                                                            style="position:absolute;inset:0;width:100%;height:100%;pointer-events:none"
                                                        >
                                                            {move || {
                                                                let stroke_col = ink_color.get().css;
                                                                ink_strokes
                                                                    .get()
                                                                    .into_iter()
                                                                    .map(|stroke| {
                                                                        let pts = stroke
                                                                            .into_iter()
                                                                            .map(|p| format!("{:.2},{:.2}", p.x * base_w, p.y * base_h))
                                                                            .collect::<Vec<_>>()
                                                                            .join(" ");
                                                                        view! {
                                                                            <polyline
                                                                                fill="none"
                                                                                stroke=stroke_col
                                                                                stroke-width="2.6"
                                                                                stroke-linecap="round"
                                                                                stroke-linejoin="round"
                                                                                points=pts
                                                                            />
                                                                        }
                                                                    })
                                                                    .collect_view()
                                                            }}
                                                        </svg>
                                                    </Show>

                                                    // Live Add Text preview (draggable + 1:1 anchor parity with annotate.rs)
                                                    <Show when=move || quick_mode.get() == QuickMode::Text>
                                                        <div
                                                            style=move || {
                                                                let p = text_pos.get();
                                                                let col = text_color_hex.get();
                                                                let sc = if matches!(text_script.get().as_str(), "sub" | "sup") { 0.62 } else { 1.0 };
                                                                let sz = text_size.get() * sc * visual_zoom.get();
                                                                let fam = family_to_css(&text_family.get(), "");
                                                                let fw = if text_bold.get() { "700" } else { "400" };
                                                                let fst = if text_italic.get() { "italic" } else { "normal" };
                                                                let dec = match (text_underline.get(), text_strikethrough.get()) {
                                                                    (true, true) => "underline line-through",
                                                                    (true, false) => "underline",
                                                                    (false, true) => "line-through",
                                                                    (false, false) => "none",
                                                                };
                                                                let bg = text_highlight.get().unwrap_or_else(|| "rgba(255,255,255,0.72)".to_string());
                                                                let al = text_align.get();
                                                                let tx = match al.as_str() {
                                                                    "center" => "transform:translateX(-50%);",
                                                                    "right" => "transform:translateX(-100%);",
                                                                    _ => "",
                                                                };
                                                                format!(
                                                                    "position:absolute;left:{}%;top:{}%;{tx}color:{col};font-family:{fam};font-size:{sz:.2}px;font-weight:{fw};font-style:{fst};text-decoration:{dec};text-align:{al};border:1px dashed var(--blue);padding:0;background:{bg};cursor:move;pointer-events:auto;line-height:1.28;white-space:pre;user-select:none",
                                                                    p.x * 100.0,
                                                                    p.y * 100.0,
                                                                )
                                                            }
                                                            on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                                                                ev.stop_propagation();
                                                                if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                                                    let _ = el.set_pointer_capture(ev.pointer_id());
                                                                }
                                                                let cur = text_pos.get_untracked();
                                                                text_drag.set_value(Some((ev.client_x(), ev.client_y(), cur.x, cur.y)));
                                                            }
                                                            on:pointermove=move |ev: leptos::ev::PointerEvent| {
                                                                if let Some((sx, sy, ox, oy)) = text_drag.get_value()
                                                                    && let Some(stage) = active_stage_el(active_index.get_untracked())
                                                                {
                                                                    let b = stage.get_bounding_client_rect();
                                                                    if b.width() > 0.0 && b.height() > 0.0 {
                                                                        let nx = (ox + (ev.client_x() - sx) as f32 / b.width() as f32).clamp(0.0, 0.98);
                                                                        let ny = (oy + (ev.client_y() - sy) as f32 / b.height() as f32).clamp(0.0, 0.98);
                                                                        set_text_pos.set(NormPoint { x: nx, y: ny });
                                                                    }
                                                                }
                                                            }
                                                            on:pointerup=move |_| text_drag.set_value(None)
                                                            on:pointercancel=move |_| text_drag.set_value(None)
                                                        >
                                                            {move || text_draft.get()}
                                                        </div>
                                                    </Show>

                                                    // Live Sticky Note pin preview (scaled to PDF 18pt marker and draggable)
                                                    <Show when=move || quick_mode.get() == QuickMode::Comment>
                                                        <div
                                                            style=move || {
                                                                let p = note_pos.get();
                                                                let vis = visual_zoom.get();
                                                                let side = (18.0 * vis).max(10.0);
                                                                let fpx = (11.0 * vis).max(7.0);
                                                                format!(
                                                                    "position:absolute;left:{}%;top:{}%;width:{side:.1}px;height:{side:.1}px;font-size:{fpx:.1}px;border-radius:3px;background:#facc15;border:1.5px solid #a16207;color:#422006;display:grid;place-items:center;font-weight:900;cursor:move;pointer-events:auto;user-select:none",
                                                                    p.x * 100.0,
                                                                    p.y * 100.0
                                                                )
                                                            }
                                                            on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                                                                ev.stop_propagation();
                                                                if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                                                    let _ = el.set_pointer_capture(ev.pointer_id());
                                                                }
                                                                let cur = note_pos.get_untracked();
                                                                note_drag.set_value(Some((ev.client_x(), ev.client_y(), cur.x, cur.y)));
                                                            }
                                                            on:pointermove=move |ev: leptos::ev::PointerEvent| {
                                                                if let Some((sx, sy, ox, oy)) = note_drag.get_value()
                                                                    && let Some(stage) = active_stage_el(active_index.get_untracked())
                                                                {
                                                                    let b = stage.get_bounding_client_rect();
                                                                    if b.width() > 0.0 && b.height() > 0.0 {
                                                                        let nx = (ox + (ev.client_x() - sx) as f32 / b.width() as f32).clamp(0.0, 0.98);
                                                                        let ny = (oy + (ev.client_y() - sy) as f32 / b.height() as f32).clamp(0.0, 0.98);
                                                                        set_note_pos.set(NormPoint { x: nx, y: ny });
                                                                    }
                                                                }
                                                            }
                                                            on:pointerup=move |_| note_drag.set_value(None)
                                                            on:pointercancel=move |_| note_drag.set_value(None)
                                                        >
                                                            "!"
                                                        </div>
                                                    </Show>

                                                    // Draggable + Corner-Resizable Overlays (Signature, Insert Image, Highlight, Redact, Stamp)
                                                    <Show when=move || {
                                                        let m = quick_mode.get();
                                                        (m == QuickMode::Sign && pending_sig.with(Option::is_some))
                                                            || m == QuickMode::Highlight
                                                            || m == QuickMode::Redact
                                                            || m == QuickMode::Stamp
                                                            || (m == QuickMode::InsertImage && pending_insert_image.with(Option::is_some))
                                                    }>
                                                        <div
                                                            class=move || match quick_mode.get() {
                                                                QuickMode::Sign | QuickMode::InsertImage => "overlay-box selected overlay-sig",
                                                                QuickMode::Highlight => "overlay-box selected overlay-highlight",
                                                                QuickMode::Redact => "overlay-box selected overlay-redact",
                                                                _ => "overlay-box selected overlay-stamp",
                                                            }
                                                            style=move || {
                                                                let r = overlay_rect.get();
                                                                let mut s = format!(
                                                                    "left:{}%;top:{}%;width:{}%;height:{}%;",
                                                                    r.x * 100.0,
                                                                    r.y * 100.0,
                                                                    r.width * 100.0,
                                                                    r.height * 100.0
                                                                );
                                                                if quick_mode.get() == QuickMode::Stamp {
                                                                    let preset = STAMP_PRESETS[stamp_index.get().min(STAMP_PRESETS.len() - 1)];
                                                                    s.push_str(&format!("color:{};border-color:{};", preset.css, preset.css));
                                                                }
                                                                s
                                                            }
                                                            on:pointerdown=move |ev| start_overlay_drag(ev, DragKind::Move)
                                                            on:pointermove=move_overlay_drag
                                                            on:pointerup=end_overlay_drag
                                                        >
                                                            {move || match quick_mode.get() {
                                                                QuickMode::Sign => pending_sig.get().map(|src| {
                                                                    view! { <img src=src alt="Signature" /> }
                                                                }).into_any(),
                                                                QuickMode::Stamp => {
                                                                    let preset = STAMP_PRESETS[stamp_index.get().min(STAMP_PRESETS.len() - 1)];
                                                                    let r = overlay_rect.get();
                                                                    let fpx = (r.height * base_h * visual_zoom.get() * 0.34).clamp(6.5, 34.0);
                                                                    view! { <span style=format!("font-size:{fpx:.1}px;line-height:1;white-space:nowrap;overflow:hidden")>{i18n.t(preset.key, preset.label)}</span> }.into_any()
                                                                }
                                                                QuickMode::InsertImage => {
                                                                    if let Some(src) = pending_insert_image_preview.get() {
                                                                        view! { <img src=src alt="Image preview" /> }.into_any()
                                                                    } else {
                                                                        view! {
                                                                            <div style="display:grid;place-items:center;height:100%;font-size:12px;font-weight:600;color:var(--blue)">
                                                                                {move || i18n.t("studio.image_box", "Image Placement Box")}
                                                                            </div>
                                                                        }.into_any()
                                                                    }
                                                                }
                                                                _ => ().into_any(),
                                                            }}
                                                            <div
                                                                class="resize-handle resize-handle-nw"
                                                                on:pointerdown=move |ev| start_overlay_drag(ev, DragKind::ResizeNW)
                                                                on:pointermove=move_overlay_drag
                                                                on:pointerup=end_overlay_drag
                                                                title=move || i18n.t("ui.drag_resize", "Drag to resize")
                                                            />
                                                            <div
                                                                class="resize-handle resize-handle-ne"
                                                                on:pointerdown=move |ev| start_overlay_drag(ev, DragKind::ResizeNE)
                                                                on:pointermove=move_overlay_drag
                                                                on:pointerup=end_overlay_drag
                                                                title=move || i18n.t("ui.drag_resize", "Drag to resize")
                                                            />
                                                            <div
                                                                class="resize-handle resize-handle-sw"
                                                                on:pointerdown=move |ev| start_overlay_drag(ev, DragKind::ResizeSW)
                                                                on:pointermove=move_overlay_drag
                                                                on:pointerup=end_overlay_drag
                                                                title=move || i18n.t("ui.drag_resize", "Drag to resize")
                                                            />
                                                            <div
                                                                class="resize-handle resize-handle-se"
                                                                on:pointerdown=move |ev| start_overlay_drag(ev, DragKind::ResizeSE)
                                                                on:pointermove=move_overlay_drag
                                                                on:pointerup=end_overlay_drag
                                                                title=move || i18n.t("ui.drag_resize", "Drag to resize")
                                                            />
                                                        </div>
                                                    </Show>
                                                </Show>
                                            </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }
                        }}
                    </div>

                    // Bottom Floating Quick Pill
                    <div class="bottom-pill">
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=move |_| set_right_tab.set(Some(RightDrawerTab::Summary))
                        >
                            {svg_icon(IC_SPARKLES, 14, "#c084fc")}
                            " " {move || i18n.t("studio.quick_summary", "Quick summary")}
                        </button>
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=move |_| {
                                set_left_open.set(true);
                                set_active_tool.set(Some(StudioToolId::Edit));
                                activate_mode(QuickMode::EditContent);
                            }
                        >
                            {svg_icon(IC_EDIT, 14, "#38bdf8")}
                            " " {move || i18n.t("tools.edit.label", "Edit PDF")}
                        </button>
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=move |_| {
                                set_left_open.set(true);
                                set_active_tool.set(Some(StudioToolId::Stamp));
                                activate_mode(QuickMode::Stamp);
                            }
                        >
                            {svg_icon(IC_STAMP, 14, "#4ade80")}
                            " " {move || i18n.t("tools.stamp.label", "Add stamp")}
                        </button>
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=move |_| set_organize_grid_open.set(true)
                        >
                            {svg_icon(IC_GRID, 14, "#60a5fa")}
                            " " {move || i18n.t("studio.tab_organize", "Organize")}
                        </button>
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=handle_compare
                        >
                            {svg_icon(IC_COMPARE, 14, "#f472b6")}
                            " " {move || i18n.t("studio.compare_btn", "Compare")}
                        </button>
                    </div>
                </section>

                <Show when=move || translation_open.get()>
                    <aside class="translation-side-panel" role="region" aria-label=move || i18n.t("translation.title", "Translation")>
                        <div class="drawer-header">
                            <span>{move || i18n.t("translation.title", "Translation")}</span>
                            <button type="button" class="mini-btn" title=move || i18n.t("common.close", "Close") on:click=move |_| {
                                set_translation_open.set(false);
                                tauri_api::storage_set("paperbat.translation.open", "false");
                            }>{svg_icon(IC_X, 15, "currentColor")}</button>
                        </div>
                        <div class="translation-panel-content">
                            <label class="translation-field translation-lang-field">
                                <span>{move || i18n.t("translation.source_language", "Source language")}</span>
                                <select aria-label=move || i18n.t("translation.source_language", "Source language") prop:value=move || translation_source_language.get() on:change=move |ev| {
                                    let value = event_target_value(&ev);
                                    set_translation_source_language.set(value.clone());
                                    tauri_api::storage_set("paperbat.translation.source_language", &value);
                                    clear_translation_response();
                                }>
                                    <option value="Auto detect">{move || i18n.t("translation.auto_detect", "Auto detect")}</option>
                                    <option value="Arabic">"Arabic"</option>
                                    <option value="English">"English"</option>
                                    <option value="French">"French"</option>
                                    <option value="German">"German"</option>
                                    <option value="Spanish">"Spanish"</option>
                                    <option value="Turkish">"Turkish"</option>
                                    <option value="Persian">"Persian"</option>
                                    <option value="Chinese">"Chinese"</option>
                                    <option value="Japanese">"Japanese"</option>
                                    <option value="Hindi">"Hindi"</option>
                                </select>
                            </label>
                            <label class="translation-field translation-source-field">
                                <span class="translation-field-header">
                                    <span>{move || i18n.t("translation.source_text", "Source text")}</span>
                                    <small class="translation-byte-count" dir="ltr">{move || format!("{} / 12,000 bytes", translation_source.with(|s| s.len()))}</small>
                                </span>
                                <textarea
                                    node_ref=translation_source_ref
                                    dir=move || match translation_source_language.get().as_str() {
                                        "Arabic" | "Persian" => "rtl",
                                        "Auto detect" => "auto",
                                        _ => "ltr",
                                    }
                                    prop:value=move || translation_source.get()
                                    placeholder=move || i18n.t("translation.source_placeholder", "Select PDF text, or type or paste text here")
                                    on:input=move |ev| {
                                        set_translation_source.set(event_target_value(&ev));
                                        clear_translation_response();
                                    }
                                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                        if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) {
                                            ev.prevent_default();
                                            start_translation();
                                        }
                                    }
                                ></textarea>
                            </label>
                            <div class="translation-panel-controls">
                                <label class="translation-field">
                                    <span>{move || i18n.t("translation.target_language", "Target language")}</span>
                                    <select aria-label=move || i18n.t("translation.target_language", "Target language") prop:value=move || translation_language.get() on:change=move |ev| {
                                        let value = event_target_value(&ev);
                                        set_translation_language.set(value.clone());
                                        tauri_api::storage_set("paperbat.translation.language", &value);
                                        clear_translation_response();
                                    }>
                                        <option value="Arabic">"Arabic"</option>
                                        <option value="English">"English"</option>
                                        <option value="French">"French"</option>
                                        <option value="German">"German"</option>
                                        <option value="Spanish">"Spanish"</option>
                                        <option value="Turkish">"Turkish"</option>
                                        <option value="Persian">"Persian"</option>
                                        <option value="Chinese">"Chinese"</option>
                                        <option value="Japanese">"Japanese"</option>
                                        <option value="Hindi">"Hindi"</option>
                                    </select>
                                </label>
                                <label class="translation-field">
                                    <span>{move || i18n.t("translation.provider", "Provider")}</span>
                                    <select aria-label=move || i18n.t("translation.provider", "Provider") prop:value=move || translation_provider.get() on:change=move |ev| {
                                        let value = event_target_value(&ev);
                                        set_translation_provider.set(value.clone());
                                        tauri_api::storage_set("paperbat.translation.provider", &value);
                                        clear_translation_response();
                                    }>
                                        <option value="gemini">"Gemini"</option>
                                        <option value="local">"Local"</option>
                                    </select>
                                </label>
                            </div>
                            <div class="translation-panel-actions-row">
                                <div class="translation-panel-actions">
                                    <button type="button" class="btn btn-primary" disabled=move || translation_busy.get() || translation_source.with(|s| s.trim().is_empty()) on:click=move |_| start_translation()>
                                        {move || i18n.t("translation.translate", "Translate")}
                                    </button>
                                    <button type="button" class="btn" on:click=move |_| {
                                        set_translation_source.set(String::new());
                                        clear_translation_response();
                                        if let Some(source) = translation_source_ref.get() {
                                            let _ = source.focus();
                                        }
                                    }>{move || i18n.t("translation.clear", "Clear")}</button>
                                </div>
                                <small class="translation-hint">{move || i18n.t("translation.shortcut", "Ctrl+Enter to translate")}</small>
                            </div>
                            <Show when=move || translation_busy.get()>
                                <p class="translation-panel-status" role="status">{move || i18n.t("translation.loading", "Translating…")}</p>
                            </Show>
                            <Show when=move || translation_error.with(Option::is_some)>
                                <p class="translation-panel-error" role="alert">{move || translation_error.get().unwrap_or_default()}</p>
                            </Show>
                            <div class="translation-panel-result">
                                <div class="translation-result-header">
                                    <strong>{move || i18n.t("translation.result", "Translation")}</strong>
                                    <button type="button" class="btn btn-sm" disabled=move || translation_result.with(Option::is_none) on:click=move |_| {
                                        if let Some(value) = translation_result.get_untracked() {
                                            if !copy_to_clipboard(&value.translation) {
                                                set_translation_error.set(Some(i18n.t("translation.clipboard_error", "Clipboard access is unavailable.")));
                                            }
                                        }
                                    }>{move || i18n.t("translation.copy", "Copy")}</button>
                                </div>
                                <div
                                    class="translation-result-text"
                                    dir=move || match translation_language.get().as_str() {
                                        "Arabic" | "Persian" => "rtl",
                                        _ => "auto",
                                    }
                                    aria-live="polite"
                                >
                                    {move || translation_result.with(|r| r.as_ref().map(|v| v.translation.clone()).unwrap_or_default())}
                                </div>
                                <Show when=move || translation_result.with(Option::is_some)>
                                    <small>{move || translation_result.with(|r| r.as_ref().map(|v| {
                                        let provider = if v.provider_used == "local" { "Local" } else { "Gemini" };
                                        if let Some(reason) = &v.fallback_reason {
                                            format!("{provider} · {reason} {}", i18n.t("translation.fallback", "Using Local instead."))
                                        } else {
                                            provider.to_string()
                                        }
                                    }).unwrap_or_default())}</small>
                                </Show>
                            </div>
                        </div>
                    </aside>
                </Show>

                // 5. Right Expandable Inspector Drawer (resizable)
                <Show when=move || right_tab.with(Option::is_some)>
                    <div
                        class=move || if resizing_right.get() { "sidebar-resizer dragging" } else { "sidebar-resizer" }
                        title=move || i18n.t("ui.resize_panel", "Drag to resize panel · Double-click to reset")
                        on:dblclick=move |_| {
                            set_right_drawer_w.set(288.0);
                            tauri_api::storage_set("paperbat.studio.right_w", "288");
                        }
                        on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                            ev.prevent_default();
                            if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                let _ = el.set_pointer_capture(ev.pointer_id());
                            }
                            set_resizing_right.set(true);
                            resize_anchor.set_value(Some((ev.client_x() as f32, right_drawer_w.get_untracked())));
                        }
                        on:pointermove=move |ev: leptos::ev::PointerEvent| {
                            if !resizing_right.get_untracked() {
                                return;
                            }
                            if let Some((start_x, start_w)) = resize_anchor.get_value() {
                                let next = (start_w + (start_x - ev.client_x() as f32)).clamp(220.0, 680.0);
                                set_right_drawer_w.set(next);
                            }
                        }
                        on:pointerup=move |_| {
                            if resizing_right.get_untracked() {
                                set_resizing_right.set(false);
                                resize_anchor.set_value(None);
                                tauri_api::storage_set("paperbat.studio.right_w", &(right_drawer_w.get_untracked().round() as i32).to_string());
                            }
                        }
                        on:pointercancel=move |_| {
                            set_resizing_right.set(false);
                            resize_anchor.set_value(None);
                        }
                    />
                    <aside
                        class="right-drawer"
                        style=move || format!("width:{}px", right_drawer_w.get().round() as i32)
                    >
                        <div class="drawer-header">
                            <span>
                                {move || match right_tab.get() {
                                    Some(RightDrawerTab::Thumbnails) => i18n.tf("studio.drawer.pages", "Pages ({count})", &[("count", &pages.with(Vec::len).to_string())]),
                                    Some(RightDrawerTab::Bookmarks) => i18n.t("studio.drawer.bookmarks", "Bookmarks"),
                                    Some(RightDrawerTab::Forms) => i18n.t("studio.drawer.forms", "PDF Form Fields"),
                                    Some(RightDrawerTab::Signatures) => i18n.t("studio.drawer.signatures", "Signatures"),
                                    Some(RightDrawerTab::Preflight) => i18n.t("studio.drawer.preflight", "Preflight Audit"),
                                    Some(RightDrawerTab::Metadata) => i18n.t("studio.drawer.metadata", "Document Info"),
                                    Some(RightDrawerTab::Summary) => i18n.t("studio.drawer.summary", "Summary"),
                                    Some(RightDrawerTab::Text) => i18n.t("studio.drawer.text", "Extracted Text"),
                                    Some(RightDrawerTab::Search) => i18n.tf("studio.drawer.search", "Search ({count})", &[("count", &search_hits.with(Vec::len).to_string())]),
                                    Some(RightDrawerTab::TextEdit) => i18n.t("editor.title", "Edit PDF Text In-Place"),
                                    None => String::new(),
                                }}
                            </span>
                            <button
                                type="button"
                                class="mini-btn"
                                on:click=move |_| set_right_tab.set(None)
                            >
                                {svg_icon(IC_X, 14, "currentColor")}
                            </button>
                        </div>

                        {move || match right_tab.get() {
                            Some(RightDrawerTab::Thumbnails) => view! {
                                <div class="thumb-list">
                                    {move || {
                                        let list = pages.get();
                                        let total = list.len();
                                        list.into_iter().enumerate().map(|(idx, p)| {
                                            let src_page = p.source_page;
                                            let rot = p.rotate_delta;
                                            view! {
                                                <div
                                                    class=move || if active_index.get() == idx { "thumb-card active" } else { "thumb-card" }
                                                    on:click=move |_| scroll_to_page(idx)
                                                >
                                                    <div class="thumb-preview">
                                                        {move || {
                                                            if let Some(url) = thumbnails.with(|m| m.get(&src_page).cloned()) {
                                                                view! {
                                                                    <img
                                                                        src=url
                                                                        alt=format!("Page {src_page}")
                                                                        style=format!("transform:rotate({rot}deg)")
                                                                    />
                                                                }.into_any()
                                                            } else {
                                                                view! {
                                                                    <span style="color:#777;font-size:11px">
                                                                        {format!("Page {src_page}")}
                                                                    </span>
                                                                }.into_any()
                                                            }
                                                        }}
                                                    </div>
                                                    <div class="thumb-footer">
                                                        <span>{format!("#{}", idx + 1)}</span>
                                                        <div
                                                            class="thumb-controls"
                                                            on:click=move |ev: leptos::ev::MouseEvent| ev.stop_propagation()
                                                        >
                                                            <button
                                                                type="button"
                                                                class="mini-btn"
                                                                disabled=idx == 0
                                                                on:click=move |_| move_page(idx, -1)
                                                            >
                                                                {svg_icon(IC_CHEVRON_UP, 12, "currentColor")}
                                                            </button>
                                                            <button
                                                                type="button"
                                                                class="mini-btn"
                                                                disabled=idx + 1 >= total
                                                                on:click=move |_| move_page(idx, 1)
                                                            >
                                                                {svg_icon(IC_CHEVRON_DOWN, 12, "currentColor")}
                                                            </button>
                                                            <button
                                                                type="button"
                                                                class="mini-btn"
                                                                on:click=move |_| rotate_page(idx)
                                                            >
                                                                {svg_icon(IC_ROTATE_CW, 12, "currentColor")}
                                                            </button>
                                                            <button
                                                                type="button"
                                                                class="mini-btn"
                                                                disabled=total <= 1
                                                                on:click=move |_| delete_page(idx)
                                                            >
                                                                {svg_icon(IC_TRASH, 12, "currentColor")}
                                                            </button>
                                                        </div>
                                                    </div>
                                                </div>
                                            }
                                        }).collect_view()
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Bookmarks) => view! {
                                <div style="padding:10px;overflow-y:auto;display:flex;flex-direction:column;gap:4px">
                                    {move || match bookmarks.get() {
                                        None => view! {
                                            <p style="color:var(--text-muted);font-size:12px">{move || i18n.t("studio.bookmarks.loading", "Loading bookmarks…")}</p>
                                        }.into_any(),
                                        Some(list) if list.is_empty() => view! {
                                            <p style="color:var(--text-muted);font-size:12px">
                                                {move || i18n.t("studio.bookmarks.empty", "This PDF has no embedded outline bookmarks.")}
                                            </p>
                                        }.into_any(),
                                        Some(list) => list.into_iter().map(|bm| {
                                            let pad_left = 10 + bm.depth * 14;
                                            let page_opt = bm.page_number;
                                            let title = bm.title;
                                            view! {
                                                <button
                                                    type="button"
                                                    class="tool-row"
                                                    style=format!("padding-left:{pad_left}px;font-size:12px")
                                                    on:click=move |_| {
                                                        if let Some(pnum) = page_opt
                                                            && let Some(idx) = pages.with_untracked(|pl| pl.iter().position(|x| x.source_page == pnum))
                                                        {
                                                            scroll_to_page(idx);
                                                        }
                                                    }
                                                >
                                                    {svg_icon(IC_BOOKMARK, 12, "var(--blue)")}
                                                    <span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">
                                                        {title}
                                                    </span>
                                                    {page_opt.map(|pn| view! {
                                                        <span style="color:var(--text-muted);font-size:11px">{format!("p.{pn}")}</span>
                                                    })}
                                                </button>
                                            }
                                        }).collect_view().into_any(),
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Forms) => view! {
                                <div style="padding:12px;overflow-y:auto;display:flex;flex-direction:column;gap:10px">
                                    {move || match form_fields.get() {
                                        None => view! {
                                            <p style="color:var(--text-muted);font-size:12px">{move || i18n.t("studio.forms.scanning", "Scanning AcroForm fields…")}</p>
                                        }.into_any(),
                                        Some(fields) if fields.is_empty() => view! {
                                            <p style="color:var(--text-muted);font-size:12px;line-height:1.45">
                                                {move || i18n.t("studio.forms.empty_before", "No interactive AcroForm fields detected in this PDF. Use")}
                                                " " <strong>{move || i18n.t("studio.forms.add_text_short", "Add Text")}</strong> " "
                                                {move || i18n.t("studio.forms.empty_or", "or")}
                                                " " <strong>{move || i18n.t("home.tile_sign", "Fill & Sign")}</strong> " "
                                                {move || i18n.t("studio.forms.empty_after", "for flat forms.")}
                                            </p>
                                        }.into_any(),
                                        Some(fields) => view! {
                                            <>
                                                {fields.into_iter().map(|f| {
                                                    let fname = f.name.clone();
                                                    let fname_val = f.name.clone();
                                                    let fname_in = f.name.clone();
                                                    let label = format!("{} ({})", f.name, f.field_type);
                                                    let read_only = f.read_only;
                                                    view! {
                                                        <div>
                                                            <label style="font-size:11.5px;color:var(--text-muted);display:block;margin-bottom:4px">
                                                                {label}
                                                            </label>
                                                            <input
                                                                class="input"
                                                                disabled=read_only
                                                                aria-label=fname
                                                                prop:value=move || form_draft.with(|m| m.get(&fname_val).cloned().unwrap_or_default())
                                                                on:input=move |ev| {
                                                                    let val = event_target_value(&ev);
                                                                    let key = fname_in.clone();
                                                                    set_form_draft.update(|m| {
                                                                        m.insert(key, val);
                                                                    });
                                                                }
                                                            />
                                                        </div>
                                                    }
                                                }).collect_view()}
                                                <button
                                                    type="button"
                                                    class="btn btn-primary"
                                                    disabled=move || busy.get()
                                                    on:click=handle_save_forms
                                                >
                                                    {svg_icon(IC_CHECK, 13, "currentColor")}
                                                    " " {move || i18n.t("studio.forms.apply", "Fill Form Live")}
                                                </button>
                                            </>
                                        }.into_any(),
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Signatures) => view! {
                                <div style="padding:12px;overflow-y:auto;display:flex;flex-direction:column;gap:10px">
                                    {move || match signatures_info.get() {
                                        None => view! {
                                            <p style="color:var(--text-muted);font-size:12px">{move || i18n.t("sig.scanning", "Checking signature fields...")}</p>
                                        }.into_any(),
                                        Some(list) if list.is_empty() => view! {
                                            <p style="color:var(--text-muted);font-size:12px;line-height:1.45">
                                                {move || i18n.t("sig.none_found", "No cryptographic digital signature fields found in this PDF. Hand-drawn or typed signatures placed with Fill & Sign are stored as embedded image layers.")}
                                            </p>
                                        }.into_any(),
                                        Some(list) => view! {
                                            <>
                                                {list.into_iter().map(|s| {
                                                    let badge_cls = match s.integrity_status.as_str() {
                                                        "valid_digest" => "sig-badge ok",
                                                        "modified_after_signing" | "corrupt" => "sig-badge warn",
                                                        _ => "sig-badge muted",
                                                    };
                                                    let status_label = match s.integrity_status.as_str() {
                                                        "valid_digest" => i18n.t("sig.status_valid", "Digest Valid"),
                                                        "modified_after_signing" => i18n.t("sig.status_modified", "Modified After Signing"),
                                                        "corrupt" => i18n.t("sig.status_corrupt", "Invalid Structure"),
                                                        "unsigned" => i18n.t("sig.status_unsigned", "Unsigned"),
                                                        _ => i18n.t("sig.status_unverifiable", "Unverifiable Offline"),
                                                    };
                                                    let page_txt = s.page.map(|p| format!("p.{p}")).unwrap_or_else(|| "?".to_string());
                                                    view! {
                                                        <div class="sig-card">
                                                            <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
                                                                <strong>{s.field_name}</strong>
                                                                <span class=badge_cls>{status_label}</span>
                                                            </div>
                                                            <div style="font-size:11px;color:var(--text-muted)">
                                                                {format!("{page_txt} | {}", s.integrity_detail)}
                                                            </div>
                                                            {s.signer_name.map(|v| view! { <div><strong>{i18n.t("sig.signer", "Signer: ")}</strong>{v}</div> })}
                                                            {s.reason.map(|v| view! { <div><strong>{i18n.t("sig.reason", "Reason: ")}</strong>{v}</div> })}
                                                            {s.location.map(|v| view! { <div><strong>{i18n.t("sig.location", "Location: ")}</strong>{v}</div> })}
                                                            {s.signing_time.map(|v| view! { <div><strong>{i18n.t("sig.time", "Signed: ")}</strong>{v}</div> })}
                                                            {s.byte_range.map(|br| view! {
                                                                <div style="font-size:10.5px;color:var(--text-muted);font-family:monospace">
                                                                    {format!("ByteRange [{}, {}, {}, {}]", br[0], br[1], br[2], br[3])}
                                                                </div>
                                                            })}
                                                            {s.certificate.map(|cert| view! {
                                                                <details style="margin-top:4px">
                                                                    <summary style="cursor:pointer;font-weight:600;font-size:11.5px">
                                                                        {i18n.t("sig.cert_details", "Certificate Properties")}
                                                                    </summary>
                                                                    <div style="display:flex;flex-direction:column;gap:3px;font-size:11px;margin-top:5px;word-break:break-word">
                                                                        <div><strong>{move || i18n.t("sig.cert_subject", "Subject: ")}</strong>{cert.subject}</div>
                                                                        <div><strong>{move || i18n.t("sig.cert_issuer", "Issuer: ")}</strong>{cert.issuer}</div>
                                                                        <div><strong>{move || i18n.t("sig.cert_serial", "Serial: ")}</strong>{cert.serial_hex}</div>
                                                                        <div><strong>{move || i18n.t("sig.cert_valid", "Valid: ")}</strong>{format!("{} - {}", cert.not_before, cert.not_after)}</div>
                                                                        <div><strong>{move || i18n.t("sig.cert_digest", "Digest: ")}</strong>{format!("{} / {}", cert.digest_algorithm, cert.signature_algorithm)}</div>
                                                                        <div><strong>{move || i18n.t("sig.cert_self_signed", "Self-signed: ")}</strong>{move || if cert.self_signed { i18n.t("common.yes", "Yes") } else { i18n.t("common.no", "No") }}</div>
                                                                        <div style="font-family:monospace;font-size:10px"><strong>"SHA-256: "</strong>{cert.sha256_fingerprint}</div>
                                                                    </div>
                                                                </details>
                                                            })}
                                                        </div>
                                                    }
                                                }).collect_view()}
                                            </>
                                        }.into_any(),
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Preflight) => view! {
                                <div style="padding:12px;overflow-y:auto;display:flex;flex-direction:column;gap:10px;font-size:12px">
                                    {move || match preflight.get() {
                                        None => view! {
                                            <p style="color:var(--text-muted)">{move || i18n.t("studio.preflight.auditing", "Auditing PDF structure…")}</p>
                                        }.into_any(),
                                        Some(rep) => {
                                            let score_color = if rep.score >= 80 {
                                                "#4ade80"
                                            } else if rep.score >= 50 {
                                                "#f59e0b"
                                            } else {
                                                "#ef4444"
                                            };
                                            let issues = rep.issues;
                                            let has_issues = !issues.is_empty();
                                            let font_count = rep.font_count.to_string();
                                            let unembedded_count = rep.unembedded_fonts.len().to_string();
                                            let img_count = rep.image_count.to_string();
                                            let low_res_count = rep.low_res_images.len().to_string();
                                            let has_meta = rep.has_metadata;
                                            let is_enc = rep.encrypted;
                                            view! {
                                                <>
                                                    <div style="padding:12px;border-radius:8px;background:var(--bg-input);border:1px solid var(--border);text-align:center">
                                                        <div style=format!("font-size:28px;font-weight:800;color:{score_color}")>
                                                            {format!("{}/100", rep.score)}
                                                        </div>
                                                        <div style="font-size:11px;color:var(--text-muted)">
                                                            {move || i18n.t("studio.preflight.readiness", "Print & Archival Readiness")}
                                                        </div>
                                                    </div>
                                                    <div><strong>{move || i18n.t("studio.preflight.fonts", "Fonts: ")}</strong>{move || i18n.tf("studio.preflight.fonts_val", "{count} ({unembedded} unembedded)", &[("count", &font_count), ("unembedded", &unembedded_count)])}</div>
                                                    <div><strong>{move || i18n.t("studio.preflight.images", "Images: ")}</strong>{move || i18n.tf("studio.preflight.images_val", "{count} ({low} low-res)", &[("count", &img_count), ("low", &low_res_count)])}</div>
                                                    <div><strong>{move || i18n.t("studio.preflight.metadata", "Metadata: ")}</strong>{move || if has_meta { i18n.t("studio.preflight.present", "Present") } else { i18n.t("studio.preflight.clean", "Stripped / Clean") }}</div>
                                                    <div><strong>{move || i18n.t("studio.preflight.encrypted", "Encrypted: ")}</strong>{move || if is_enc { i18n.t("common.yes", "Yes") } else { i18n.t("common.no", "No") }}</div>
                                                    {has_issues.then(|| view! {
                                                        <ul style="padding-left:16px;display:flex;flex-direction:column;gap:6px;color:#fbbf24">
                                                            {issues.into_iter().map(|issue| view! { <li>{issue}</li> }).collect_view()}
                                                        </ul>
                                                    })}
                                                </>
                                            }.into_any()
                                        }
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Summary) => view! {
                                <div style="padding:12px;display:flex;flex-direction:column;gap:10px;overflow-y:auto">
                                    {move || match summary.get() {
                                        None => view! {
                                            <p style="color:var(--text-muted);font-size:12px">{move || i18n.t("studio.summary.generating", "Generating summary…")}</p>
                                        }.into_any(),
                                        Some(s) => {
                                            let words_s = s.word_count.to_string();
                                            let mins_s = s.estimated_read_minutes.to_string();
                                            let pages_s = s.page_count.to_string();
                                            view! {
                                            <>
                                                <div style="font-size:12px;color:#4ade80;font-weight:600">
                                                    {move || i18n.tf(
                                                        "studio.summary.meta",
                                                        "{words} words · ~{mins} min read · {pages} pages",
                                                        &[("words", &words_s), ("mins", &mins_s), ("pages", &pages_s)],
                                                    )}
                                                </div>
                                                <ul style="padding-left:16px;display:flex;flex-direction:column;gap:8px;font-size:12.5px;line-height:1.45">
                                                    {s.key_points.into_iter().map(|pt| view! { <li>{pt}</li> }).collect_view()}
                                                </ul>
                                            </>
                                        }.into_any()
                                        }
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Metadata) => view! {
                                <div style="padding:12px;display:flex;flex-direction:column;gap:8px;font-size:12px;overflow-y:auto">
                                    {move || {
                                        let m = tab.get().meta;
                                        view! {
                                            <>
                                                <div><strong>{move || i18n.t("studio.meta.file", "File: ")}</strong>{m.file_name}</div>
                                                <div><strong>{move || i18n.t("studio.meta.size", "Size: ")}</strong>{format_bytes(m.file_size_bytes)}</div>
                                                <div><strong>{move || i18n.t("studio.meta.pages", "Pages: ")}</strong>{m.page_count}</div>
                                                <div><strong>{move || i18n.t("studio.meta.version", "PDF Version: ")}</strong>{m.pdf_version}</div>
                                                <div><strong>{move || i18n.t("studio.preflight.encrypted", "Encrypted: ")}</strong>{move || if m.encrypted { i18n.t("common.yes", "Yes") } else { i18n.t("common.no", "No") }}</div>
                                                {m.creator.map(|v| view! { <div><strong>{move || i18n.t("studio.meta.creator", "Creator: ")}</strong>{v}</div> })}
                                            </>
                                        }
                                    }}
                                    <div style="height:1px;background:var(--border);margin:6px 0" />
                                    <div style="font-weight:600;font-size:12px">{move || i18n.t("studio.meta.edit_title", "Edit Document Properties")}</div>
                                    <label style="font-size:11px;color:var(--text-muted)">{move || i18n.t("studio.meta.title", "Title")}</label>
                                    <input
                                        class="input"
                                        placeholder=move || i18n.t("studio.meta.title_ph", "Document title")
                                        prop:value=move || meta_title.get()
                                        on:input=move |ev| set_meta_title.set(event_target_value(&ev))
                                    />
                                    <label style="font-size:11px;color:var(--text-muted)">{move || i18n.t("studio.meta.author", "Author")}</label>
                                    <input
                                        class="input"
                                        placeholder=move || i18n.t("studio.meta.author_ph", "Author name")
                                        prop:value=move || meta_author.get()
                                        on:input=move |ev| set_meta_author.set(event_target_value(&ev))
                                    />
                                    <label style="font-size:11px;color:var(--text-muted)">{move || i18n.t("studio.meta.subject", "Subject")}</label>
                                    <input
                                        class="input"
                                        placeholder=move || i18n.t("studio.meta.subject_ph", "Subject / topic")
                                        prop:value=move || meta_subject.get()
                                        on:input=move |ev| set_meta_subject.set(event_target_value(&ev))
                                    />
                                    <label style="font-size:11px;color:var(--text-muted)">{move || i18n.t("studio.meta.keywords", "Keywords")}</label>
                                    <input
                                        class="input"
                                        placeholder=move || i18n.t("studio.meta.keywords_ph", "comma, separated, tags")
                                        prop:value=move || meta_keywords.get()
                                        on:input=move |ev| set_meta_keywords.set(event_target_value(&ev))
                                    />
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || busy.get()
                                        on:click=move |_| {
                                            let path = tab.with_untracked(|t| t.meta.file_path.clone());
                                            let t_val = meta_title.get_untracked();
                                            let a_val = meta_author.get_untracked();
                                            let s_val = meta_subject.get_untracked();
                                            let k_val = meta_keywords.get_untracked();
                                            set_busy.set(true);
                                            wasm_bindgen_futures::spawn_local(async move {
                                                match tauri_api::create_temp_output("meta").await {
                                                    Ok(out) => {
                                                        match tauri_api::update_metadata(
                                                            &path,
                                                            Some(&t_val),
                                                            Some(&a_val),
                                                            Some(&s_val),
                                                            Some(&k_val),
                                                            &out,
                                                        )
                                                        .await
                                                        {
                                                            Ok(()) => on_apply_edit.run((
                                                                out,
                                                                i18n.t("studio.status.props_updated", "Updated Document Properties"),
                                                            )),
                                                            Err(err) => on_status.run((StatusKind::Err, err)),
                                                        }
                                                    }
                                                    Err(err) => on_status.run((StatusKind::Err, err)),
                                                }
                                                set_busy.try_set(false);
                                            });
                                        }
                                    >
                                        {svg_icon(IC_CHECK, 13, "currentColor")}
                                        " " {move || i18n.t("studio.meta.save", "Save Properties Live")}
                                    </button>
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Text) => view! {
                                <div style="padding:10px;display:flex;flex-direction:column;gap:8px;flex:1;min-height:0">
                                    <button
                                        type="button"
                                        class="btn btn-square"
                                        on:click=move |_| {
                                            if let Some(txt) = extracted_text.get_untracked() {
                                                if copy_to_clipboard(&txt) {
                                                    on_status.run((StatusKind::Ok, i18n.t("studio.status.copied_text", "Copied extracted text to clipboard.")));
                                                } else {
                                                    on_status.run((StatusKind::Idle, i18n.t("studio.status.clipboard_unavail", "Clipboard API unavailable in this view.")));
                                                }
                                            }
                                        }
                                    >
                                        {svg_icon(IC_COPY, 13, "currentColor")}
                                        " " {move || i18n.t("studio.text.copy_all", "Copy All Text")}
                                    </button>
                                    <pre class="text-preview">
                                        {move || extracted_text.get().unwrap_or_else(|| i18n.t("studio.text.empty", "Click Extract All Text to inspect selectable text."))}
                                    </pre>
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::Search) => view! {
                                <div style="padding:10px;display:flex;flex-direction:column;gap:8px;overflow-y:auto">
                                    {move || {
                                        let hits = search_hits.get();
                                        if hits.is_empty() {
                                            view! {
                                                <p style="color:var(--text-muted);font-size:12px">{move || i18n.t("studio.search.empty", "No search results yet.")}</p>
                                            }.into_any()
                                        } else {
                                            hits.into_iter().map(|h| {
                                                let pnum = h.page_number;
                                                let match_count = h.match_count;
                                                let snip = format!("…{}…", h.snippet);
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="suggested-tile"
                                                        style="align-items:flex-start;text-align:left"
                                                        on:click=move |_| {
                                                            if let Some(idx) = pages.with_untracked(|pl| pl.iter().position(|p| p.source_page == pnum)) {
                                                                scroll_to_page(idx);
                                                            }
                                                        }
                                                    >
                                                        <strong>{move || i18n.tf("common.page_n_hits", "Page {page} ({count})", &[("page", &pnum.to_string()), ("count", &match_count.to_string())])}</strong>
                                                        <span style="font-size:11px;color:var(--text-muted)">{snip}</span>
                                                    </button>
                                                }
                                            }).collect_view().into_any()
                                        }
                                    }}
                                </div>
                            }.into_any(),

                            Some(RightDrawerTab::TextEdit) => view! {
                                <div style="padding:10px;overflow-y:auto;flex:1;min-height:0">
                                    {move || match selected_text_block.get() {
                                        Some(tb) => render_word_editor(tb, false).into_any(),
                                        None => view! {
                                            <p style="color:var(--text-muted);font-size:12px">
                                                {move || i18n.t("studio.edit.hint", "Click any blue text box or violet image box on the page to edit or delete directly.")}
                                            </p>
                                        }.into_any(),
                                    }}
                                </div>
                            }.into_any(),

                            None => ().into_any(),
                        }}
                    </aside>
                </Show>

                // Right Narrow Utility Rail
                <aside class="right-rail">
                    <div class="rail-group">
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Thumbnails) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.thumbnails", "Page Thumbnails")
                            on:click=move |_| set_right_tab.update(|t| *t = if *t == Some(RightDrawerTab::Thumbnails) { None } else { Some(RightDrawerTab::Thumbnails) })
                        >
                            {svg_icon(IC_LAYERS, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Bookmarks) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.bookmarks", "Bookmarks / Outline")
                            on:click=move |_| set_right_tab.update(|t| *t = if *t == Some(RightDrawerTab::Bookmarks) { None } else { Some(RightDrawerTab::Bookmarks) })
                        >
                            {svg_icon(IC_BOOKMARK, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Forms) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.forms", "PDF Form Fields")
                            on:click=move |_| set_right_tab.update(|t| *t = if *t == Some(RightDrawerTab::Forms) { None } else { Some(RightDrawerTab::Forms) })
                        >
                            {svg_icon(IC_CLIPBOARD, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Signatures) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.drawer.signatures", "Signatures")
                            on:click=move |_| set_right_tab.update(|t| {
                                if *t == Some(RightDrawerTab::Signatures) {
                                    *t = None;
                                } else {
                                    set_signatures_info.set(None);
                                    *t = Some(RightDrawerTab::Signatures);
                                }
                            })
                        >
                            {svg_icon(IC_PEN, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Preflight) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.preflight", "Preflight Print Audit")
                            on:click=move |_| set_right_tab.update(|t| *t = if *t == Some(RightDrawerTab::Preflight) { None } else { Some(RightDrawerTab::Preflight) })
                        >
                            {svg_icon(IC_SHIELD, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if right_tab.get() == Some(RightDrawerTab::Metadata) { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.properties", "Document Properties")
                            on:click=move |_| set_right_tab.update(|t| *t = if *t == Some(RightDrawerTab::Metadata) { None } else { Some(RightDrawerTab::Metadata) })
                        >
                            {svg_icon(IC_INFO, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if invert_page_dark.get() { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.dark_mode", "Document Dark Mode (Invert Paper Colors)")
                            on:click=move |_| set_invert_page_dark.update(|v| *v = !*v)
                        >
                            {svg_icon(IC_MOON, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class=move || if presentation_mode.get() { "rail-btn active" } else { "rail-btn" }
                            title=move || i18n.t("studio.rail.fullscreen", "Fullscreen Presentation Mode (F11 / Ctrl+L)")
                            on:click=move |_| {
                                let next = !presentation_mode.get_untracked();
                                set_presentation_mode.set(next);
                                if next {
                                    set_left_open.set(false);
                                    set_right_tab.set(None);
                                } else {
                                    set_left_open.set(true);
                                }
                                wasm_bindgen_futures::spawn_local(async {
                                    let _ = tauri_api::toggle_fullscreen().await;
                                });
                            }
                        >
                            {svg_icon(IC_MAXIMIZE, 15, "currentColor")}
                        </button>
                    </div>

                    <div class="rail-group">
                        <input
                            node_ref=page_jump_ref
                            class="page-pill-input"
                            prop:value=move || (active_index.get() + 1).to_string()
                            on:input=move |ev| {
                                if let Ok(n) = event_target_value(&ev).parse::<usize>() {
                                    let len = pages.with_untracked(Vec::len);
                                    if n >= 1 && n <= len {
                                        scroll_to_page(n - 1);
                                    }
                                }
                            }
                            aria-label=move || i18n.t("studio.rail.current_page", "Current page")
                        />
                        <span style="font-size:11px;color:var(--text-muted)">
                            {move || pages.with(Vec::len)}
                        </span>

                        <button
                            type="button"
                            class="rail-btn"
                            disabled=move || active_index.get() == 0
                            on:click=move |_| {
                                let prev = active_index.get_untracked().saturating_sub(1);
                                scroll_to_page(prev);
                            }
                            title=move || i18n.t("studio.rail.prev_page", "Previous page (PageUp)")
                        >
                            {svg_icon(IC_CHEVRON_UP, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class="rail-btn"
                            disabled=move || { active_index.get() + 1 >= pages.with(Vec::len) }
                            on:click=move |_| {
                                let len = pages.with_untracked(Vec::len);
                                let next = (active_index.get_untracked() + 1).min(len.saturating_sub(1));
                                scroll_to_page(next);
                            }
                            title=move || i18n.t("studio.rail.next_page", "Next page (PageDown)")
                        >
                            {svg_icon(IC_CHEVRON_DOWN, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class="rail-btn"
                            on:click=move |_| rotate_page(active_index.get_untracked())
                            title=move || i18n.t("studio.rail.rotate_page", "Rotate page 90°")
                        >
                            {svg_icon(IC_ROTATE_CW, 15, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class="rail-btn"
                            on:click=move |_| set_zoom.update(|z| {
                                let snapped = (*z * 10.0).round() / 10.0;
                                *z = (snapped + 0.10).clamp(0.3, 4.0);
                            })
                            title=move || i18n.t("studio.rail.zoom_in", "Zoom in +10% (Ctrl+= or Ctrl+Scroll Up)")
                        >
                            {svg_icon(IC_ZOOM_IN, 16, "currentColor")}
                        </button>
                        <button
                            type="button"
                            class="rail-btn"
                            style="font-size:10px;font-weight:600;padding:2px 0"
                            on:click=move |_| set_zoom.set(1.0)
                            title=move || i18n.t("studio.rail.zoom_reset", "Reset zoom to 100% (Ctrl+1)")
                        >
                            {move || format!("{}%", (visual_zoom.get() * 100.0).round() as i32)}
                        </button>
                        <button
                            type="button"
                            class="rail-btn"
                            on:click=move |_| set_zoom.update(|z| {
                                let snapped = (*z * 10.0).round() / 10.0;
                                *z = (snapped - 0.10).clamp(0.3, 4.0);
                            })
                            title=move || i18n.t("studio.rail.zoom_out", "Zoom out -10% (Ctrl+- or Ctrl+Scroll Down)")
                        >
                            {svg_icon(IC_ZOOM_OUT, 16, "currentColor")}
                        </button>
                    </div>
                </aside>
            </div>

            // Full-Screen Drag-and-Drop Organize Pages Grid
            <Show when=move || organize_grid_open.get()>
                <OrganizeGridView
                    pages=pages
                    thumbnails=thumbnails
                    busy=busy
                    on_change_pages=Callback::new(move |next: Vec<OrganizeGridItem>| {
                        set_pages.set(next);
                        set_dirty_order.set(true);
                    })
                    on_insert_blank_after=Callback::new(move |after_page: u32| {
                        handle_insert_blank_page(after_page);
                    })
                    on_insert_from_file_after=Callback::new(move |after_page: u32| {
                        handle_insert_from_file(after_page);
                    })
                    on_scan_page_after=Callback::new(move |after_page: u32| {
                        handle_scan_insert_page(after_page);
                    })
                    on_extract_selected=Callback::new(move |nums: Vec<u32>| {
                        handle_extract_selected(nums);
                    })
                    on_save=Callback::new(move |_| handle_save_organized_live())
                    on_close=Callback::new(move |_| set_organize_grid_open.set(false))
                />
            </Show>

            // Signature Modal (Draw or Type trimmed transparent PNG)
            <Show when=move || sig_modal_open.get()>
                <SignatureModal
                    on_apply=Callback::new(move |(png, px_w, px_h): (String, u32, u32)| {
                        let aspect = (px_w as f32 / px_h.max(1) as f32).clamp(0.25, 12.0);
                        let (page_w, page_h) = active_page_dims_pt();
                        let mut w_pt = (page_w * 0.22).clamp(90.0, 148.0);
                        let mut h_pt = w_pt / aspect;
                        let max_h_pt = (page_h * 0.095).clamp(40.0, 66.0);
                        if h_pt > max_h_pt {
                            h_pt = max_h_pt;
                            w_pt = h_pt * aspect;
                        }
                        let w_norm = (w_pt / page_w).clamp(0.02, 0.55);
                        let h_norm = (h_pt / page_h).clamp(0.012, 0.25);
                        set_pending_sig.set(Some(png));
                        set_pending_sig_aspect.set(Some(aspect));
                        set_overlay_rect.set(NormalizedRect {
                            x: (0.58_f32).clamp(0.0, (1.0 - w_norm).max(0.0)),
                            y: (0.72_f32).clamp(0.0, (1.0 - h_norm).max(0.0)),
                            width: w_norm,
                            height: h_norm,
                        });
                        set_quick_mode.set(QuickMode::Sign);
                        set_sig_modal_open.set(false);
                    })
                    on_close=Callback::new(move |_| set_sig_modal_open.set(false))
                />
            </Show>

            // Print Preview Studio Modal (live sheet preview, layout controls, native spooler + clean fallback)
            <Show when=move || print_modal_open.get()>
                <div class="modal-backdrop" on:click=move |_| set_print_modal_open.set(false)>
                    <div
                        class="modal print-modal"
                        role="dialog"
                        aria-modal="true"
                        aria-label=move || i18n.t("print.title", "Print Document")
                        on:click=move |ev: leptos::ev::MouseEvent| ev.stop_propagation()
                    >
                        <div class="modal-header">
                            <h3>{move || i18n.t("print.title", "Print Document")}</h3>
                            <button
                                type="button"
                                class="mini-btn"
                                on:click=move |_| set_print_modal_open.set(false)
                                aria-label=move || i18n.t("common.close", "Close")
                            >
                                {svg_icon(IC_X, 16, "currentColor")}
                            </button>
                        </div>

                        <div class="print-studio-grid">
                            // Left: live paper sheet preview
                            <div class="print-preview-pane">
                                <div class="print-preview-stage">
                                    <div
                                        class="print-preview-sheet"
                                        style=move || {
                                            let orient = print_orientation.get();
                                            let targets = print_target_pages.get();
                                            let idx = print_preview_idx.get().min(targets.len().saturating_sub(1));
                                            let target_page = targets.get(idx).copied().unwrap_or(1);
                                            let (pw, ph) = tab.with(|t| {
                                                t.meta
                                                    .pages
                                                    .iter()
                                                    .find(|p| p.page_number == target_page)
                                                    .map(|p| (p.width_pt.max(1.0), p.height_pt.max(1.0)))
                                                    .unwrap_or((595.0, 842.0))
                                            });
                                            let (ar_w, ar_h) = match orient.as_str() {
                                                "portrait" => (210.0_f32, 297.0_f32),
                                                "landscape" => (297.0_f32, 210.0_f32),
                                                _ => (pw, ph),
                                            };
                                            let is_land = ar_w > ar_h;
                                            let pad_px = match print_margin_mm.get() {
                                                0 => 0,
                                                1..=8 => 9,
                                                _ => 18,
                                            };
                                            let filter = if print_grayscale.get() { "grayscale(100%)" } else { "none" };
                                            let size_css = if is_land {
                                                "width:100%;max-width:340px;"
                                            } else {
                                                "height:336px;width:auto;"
                                            };
                                            format!("{size_css}aspect-ratio:{ar_w:.1}/{ar_h:.1};padding:{pad_px}px;filter:{filter};")
                                        }
                                    >
                                        {move || {
                                            if print_target_pages.with(Vec::is_empty) {
                                                view! {
                                                    <span style="font-size:12px;color:#666;padding:12px;text-align:center">
                                                        {move || i18n.t("print.no_matching_pages", "No pages match this filter")}
                                                    </span>
                                                }.into_any()
                                            } else if let Some(url) = print_preview_url.get() {
                                                let mode = print_scale_mode.get();
                                                let pct = print_scale_percent.get().clamp(25, 200) as f32 / 100.0;
                                                let img_style = match mode.as_str() {
                                                    "custom" => format!("max-width:100%;max-height:100%;object-fit:contain;transform:scale({pct:.2});"),
                                                    "actual" => "max-width:100%;max-height:100%;object-fit:contain;".to_string(),
                                                    _ => "width:100%;height:100%;object-fit:contain;".to_string(),
                                                };
                                                view! { <img src=url alt="" style=img_style /> }.into_any()
                                            } else {
                                                view! {
                                                    <span style="font-size:12px;color:#666">
                                                        {move || i18n.t("print.preview_loading", "Rendering preview...")}
                                                    </span>
                                                }.into_any()
                                            }
                                        }}
                                    </div>
                                </div>

                                <div class="print-preview-bar">
                                    <button
                                        type="button"
                                        class="btn btn-sm"
                                        disabled=move || print_preview_idx.get() == 0
                                        on:click=move |_| set_print_preview_idx.update(|i| *i = i.saturating_sub(1))
                                    >
                                        {move || i18n.t("print.prev_page", "Prev")}
                                    </button>
                                    <span>
                                        {move || {
                                            let targets = print_target_pages.get();
                                            if targets.is_empty() {
                                                i18n.t("print.no_matching_pages", "No pages match this filter")
                                            } else {
                                                let idx = print_preview_idx.get().min(targets.len() - 1);
                                                let doc_page = targets[idx];
                                                i18n.tf(
                                                    "print.preview_counter",
                                                    "Sheet {pos} of {total} (Page {page})",
                                                    &[
                                                        ("pos", &(idx + 1).to_string()),
                                                        ("total", &targets.len().to_string()),
                                                        ("page", &doc_page.to_string()),
                                                    ],
                                                )
                                            }
                                        }}
                                    </span>
                                    <button
                                        type="button"
                                        class="btn btn-sm"
                                        disabled=move || {
                                            let len = print_target_pages.with(Vec::len);
                                            len == 0 || print_preview_idx.get() + 1 >= len
                                        }
                                        on:click=move |_| {
                                            let len = print_target_pages.with_untracked(Vec::len);
                                            if len > 0 {
                                                set_print_preview_idx.update(|i| *i = (*i + 1).min(len - 1));
                                            }
                                        }
                                    >
                                        {move || i18n.t("print.next_page", "Next")}
                                    </button>
                                </div>
                            </div>

                            // Right: print layout and queue controls
                            <div class="print-form-grid">
                                <label class="print-form-label" for="print-printer-select">
                                    {move || i18n.t("print.printer", "Printer")}
                                </label>
                                <div style="display:flex;gap:6px;align-items:center">
                                    <select
                                        id="print-printer-select"
                                        class="select"
                                        style="flex:1;min-width:0"
                                        prop:value=move || print_selected_printer.get()
                                        on:change=move |ev| set_print_selected_printer.set(event_target_value(&ev))
                                    >
                                        {move || match printers_info.get() {
                                            None => view! {
                                                <option value="">{move || i18n.t("print.loading", "Loading printers...")}</option>
                                            }.into_any(),
                                            Some(info) if info.printers.is_empty() => view! {
                                                <option value="">{move || i18n.t("print.no_printers", "No printers detected")}</option>
                                            }.into_any(),
                                            Some(info) => info.printers.into_iter().map(|p| {
                                                let pv = p.clone();
                                                view! { <option value=pv>{p}</option> }
                                            }).collect_view().into_any(),
                                        }}
                                    </select>
                                    <button
                                        type="button"
                                        class="btn btn-sm"
                                        title=move || i18n.t("print.refresh", "Refresh printers")
                                        on:click=move |_| refresh_printers()
                                    >
                                        {svg_icon(IC_ROTATE_CW, 13, "currentColor")}
                                    </button>
                                </div>

                                <label class="print-form-label" for="print-pages-scope">
                                    {move || i18n.t("print.pages", "Pages")}
                                </label>
                                <div style="display:flex;gap:6px;align-items:center">
                                    <select
                                        id="print-pages-scope"
                                        class="select"
                                        style="flex:1"
                                        prop:value=move || print_page_scope.get()
                                        on:change=move |ev| {
                                            set_print_page_scope.set(event_target_value(&ev));
                                            set_print_preview_idx.set(0);
                                        }
                                    >
                                        <option value="all">{move || i18n.t("print.pages_all", "All pages")}</option>
                                        <option value="current">{move || i18n.t("print.pages_current", "Current page")}</option>
                                        <option value="range">{move || i18n.t("print.pages_range", "Custom range")}</option>
                                    </select>
                                    <Show when=move || print_page_scope.get() == "range">
                                        <input
                                            class="input"
                                            style="width:94px"
                                            placeholder="1-3, 5"
                                            prop:value=move || print_page_range.get()
                                            on:input=move |ev| {
                                                set_print_page_range.set(event_target_value(&ev));
                                                set_print_preview_idx.set(0);
                                            }
                                        />
                                    </Show>
                                </div>

                                <label class="print-form-label" for="print-subset-select">
                                    {move || i18n.t("print.subset", "Subset")}
                                </label>
                                <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
                                    <select
                                        id="print-subset-select"
                                        class="select"
                                        style="flex:1;min-width:110px"
                                        prop:value=move || print_page_subset.get()
                                        on:change=move |ev| {
                                            set_print_page_subset.set(event_target_value(&ev));
                                            set_print_preview_idx.set(0);
                                        }
                                    >
                                        <option value="all">{move || i18n.t("print.subset_all", "All")}</option>
                                        <option value="odd">{move || i18n.t("print.subset_odd", "Odd pages")}</option>
                                        <option value="even">{move || i18n.t("print.subset_even", "Even pages")}</option>
                                    </select>
                                    <label style="display:flex;align-items:center;gap:5px;cursor:pointer;font-size:12px;white-space:nowrap">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || print_reverse_order.get()
                                            on:change=move |ev| {
                                                set_print_reverse_order.set(event_target_checked(&ev));
                                                set_print_preview_idx.set(0);
                                            }
                                        />
                                        <span>{move || i18n.t("print.reverse_order", "Reverse")}</span>
                                    </label>
                                </div>

                                <label class="print-form-label" for="print-copies-input">
                                    {move || i18n.t("print.copies", "Copies")}
                                </label>
                                <input
                                    id="print-copies-input"
                                    type="number"
                                    class="input"
                                    style="width:86px"
                                    min="1"
                                    max="99"
                                    prop:value=move || print_copies.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            set_print_copies.set(v.clamp(1, 99));
                                        }
                                    }
                                />

                                <label class="print-form-label" for="print-orientation-select">
                                    {move || i18n.t("print.orientation", "Orientation")}
                                </label>
                                <select
                                    id="print-orientation-select"
                                    class="select"
                                    prop:value=move || print_orientation.get()
                                    on:change=move |ev| set_print_orientation.set(event_target_value(&ev))
                                >
                                    <option value="auto">{move || i18n.t("print.orient_auto", "Auto")}</option>
                                    <option value="portrait">{move || i18n.t("print.orient_portrait", "Portrait")}</option>
                                    <option value="landscape">{move || i18n.t("print.orient_landscape", "Landscape")}</option>
                                </select>

                                <label class="print-form-label" for="print-scale-select">
                                    {move || i18n.t("print.scaling", "Scaling")}
                                </label>
                                <div style="display:flex;gap:6px;align-items:center">
                                    <select
                                        id="print-scale-select"
                                        class="select"
                                        style="flex:1"
                                        prop:value=move || print_scale_mode.get()
                                        on:change=move |ev| set_print_scale_mode.set(event_target_value(&ev))
                                    >
                                        <option value="fit">{move || i18n.t("print.fit_to_page", "Fit to page")}</option>
                                        <option value="actual">{move || i18n.t("print.scale_actual", "Actual size (100%)")}</option>
                                        <option value="custom">{move || i18n.t("print.scale_custom", "Custom %")}</option>
                                    </select>
                                    <Show when=move || print_scale_mode.get() == "custom">
                                        <input
                                            type="number"
                                            class="input"
                                            style="width:72px"
                                            min="25"
                                            max="200"
                                            prop:value=move || print_scale_percent.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                                    set_print_scale_percent.set(v.clamp(25, 200));
                                                }
                                            }
                                        />
                                    </Show>
                                </div>

                                <label class="print-form-label" for="print-margin-select">
                                    {move || i18n.t("print.margins", "Margins")}
                                </label>
                                <select
                                    id="print-margin-select"
                                    class="select"
                                    prop:value=move || print_margin_mm.get().to_string()
                                    on:change=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            set_print_margin_mm.set(v);
                                        }
                                    }
                                >
                                    <option value="0">{move || i18n.t("print.margin_none", "None (0 mm)")}</option>
                                    <option value="6">{move || i18n.t("print.margin_narrow", "Narrow (6 mm)")}</option>
                                    <option value="12">{move || i18n.t("print.margin_default", "Default (12 mm)")}</option>
                                </select>

                                <label class="print-form-label" for="print-color-select">
                                    {move || i18n.t("print.color_mode", "Color")}
                                </label>
                                <select
                                    id="print-color-select"
                                    class="select"
                                    prop:value=move || if print_grayscale.get() { "gray" } else { "color" }
                                    on:change=move |ev| set_print_grayscale.set(event_target_value(&ev) == "gray")
                                >
                                    <option value="color">{move || i18n.t("print.color_full", "Color")}</option>
                                    <option value="gray">{move || i18n.t("print.color_gray", "Grayscale")}</option>
                                </select>

                                <label class="print-form-label" for="print-dpi-select">
                                    {move || i18n.t("print.quality", "Quality")}
                                </label>
                                <select
                                    id="print-dpi-select"
                                    class="select"
                                    prop:value=move || print_dpi.get().to_string()
                                    on:change=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            set_print_dpi.set(v);
                                        }
                                    }
                                >
                                    <option value="200">{move || i18n.t("print.quality_standard", "Standard (200 DPI)")}</option>
                                    <option value="300">{move || i18n.t("print.quality_high", "High (300 DPI)")}</option>
                                </select>
                            </div>
                        </div>

                        {move || printers_error.get().map(|err| view! {
                            <p style="font-size:11.5px;color:var(--danger)">{err}</p>
                        })}

                        <Show when=move || printers_info.with(|i| i.as_ref().is_some_and(|v| v.printers.is_empty()))>
                            <p style="font-size:11.5px;color:var(--text-muted)">
                                {move || i18n.t("print.no_printers_hint", "No OS printer queue was found. You can still use the system print dialog below.")}
                            </p>
                        </Show>

                        <div class="modal-actions" style="justify-content:space-between;flex-wrap:wrap">
                            <button
                                type="button"
                                class="btn"
                                disabled=move || printing_busy.get() || print_target_pages.with(Vec::is_empty)
                                on:click=move |_| {
                                    let path = tab.with_untracked(|t| t.meta.file_path.clone());
                                    let target_pages = print_target_pages.get_untracked();
                                    set_printing_busy.set(true);
                                    wasm_bindgen_futures::spawn_local(async move {
                                        let mut urls = Vec::with_capacity(target_pages.len());
                                        for p in target_pages {
                                            if let Ok(r) = tauri_api::render_page(&path, p, 2.0).await {
                                                urls.push(r.data_url);
                                            }
                                        }
                                        set_print_sheet_pages.try_set(urls);
                                        set_print_modal_open.try_set(false);
                                        set_printing_busy.try_set(false);
                                        if let Some(w) = web_sys::window() {
                                            let once_opts = web_sys::AddEventListenerOptions::new();
                                            once_opts.set_once(true);
                                            let cleanup_cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                                                set_print_sheet_pages.try_set(Vec::new());
                                            });
                                            let _ = w.add_event_listener_with_callback_and_add_event_listener_options(
                                                "afterprint",
                                                cleanup_cb.as_ref().unchecked_ref(),
                                                &once_opts,
                                            );
                                            let fire_cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                                                if let Some(win) = web_sys::window() {
                                                    let _ = win.print();
                                                }
                                            });
                                            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                                                fire_cb.as_ref().unchecked_ref(),
                                                80,
                                            );
                                        }
                                    });
                                }
                            >
                                {move || i18n.t("print.system_dialog", "System Print Dialog...")}
                            </button>

                            <div style="display:flex;gap:8px">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| set_print_modal_open.set(false)
                                >
                                    {move || i18n.t("common.cancel", "Cancel")}
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    disabled=move || {
                                        printing_busy.get()
                                            || print_target_pages.with(Vec::is_empty)
                                            || printers_info.with(|i| i.as_ref().is_none_or(|v| v.printers.is_empty()))
                                    }
                                    on:click=move |_| {
                                        let path = tab.with_untracked(|t| t.meta.file_path.clone());
                                        let scope = print_page_scope.get_untracked();
                                        let pages_spec = match scope.as_str() {
                                            "current" => Some(current_source_page.get_untracked().to_string()),
                                            "range" => {
                                                let s = print_page_range.get_untracked().trim().to_string();
                                                if s.is_empty() { None } else { Some(s) }
                                            }
                                            _ => None,
                                        };
                                        let printer_val = print_selected_printer.get_untracked();
                                        let scale_mode = print_scale_mode.get_untracked();
                                        let opts = tauri_api::PrintJobOptions {
                                            path,
                                            printer: (!printer_val.trim().is_empty()).then_some(printer_val),
                                            pages: pages_spec,
                                            copies: print_copies.get_untracked(),
                                            orientation: print_orientation.get_untracked(),
                                            fit_to_page: scale_mode == "fit",
                                            dpi: Some(print_dpi.get_untracked()),
                                            scale_mode,
                                            scale_percent: Some(print_scale_percent.get_untracked()),
                                            margin_mm: Some(print_margin_mm.get_untracked() as f32),
                                            grayscale: print_grayscale.get_untracked(),
                                            page_subset: Some(print_page_subset.get_untracked()),
                                            reverse_order: print_reverse_order.get_untracked(),
                                        };
                                        set_printing_busy.set(true);
                                        wasm_bindgen_futures::spawn_local(async move {
                                            match tauri_api::print_pdf(&opts).await {
                                                Ok(count) => {
                                                    set_print_modal_open.try_set(false);
                                                    on_status.run((
                                                        StatusKind::Ok,
                                                        i18n.tf(
                                                            "print.sent",
                                                            "Sent {count} page(s) to printer.",
                                                            &[("count", &count.to_string())],
                                                        ),
                                                    ));
                                                }
                                                Err(err) => {
                                                    on_status.run((
                                                        StatusKind::Err,
                                                        i18n.tf(
                                                            "print.failed",
                                                            "Print failed: {err}",
                                                            &[("err", &err)],
                                                        ),
                                                    ));
                                                }
                                            }
                                            set_printing_busy.try_set(false);
                                        });
                                    }
                                >
                                    {svg_icon(IC_PRINT, 13, "currentColor")}
                                    " "
                                    {move || if printing_busy.get() {
                                        i18n.t("print.sending", "Printing...")
                                    } else {
                                        i18n.t("print.submit", "Print")
                                    }}
                                </button>
                            </div>
                        </div>
                    </div>
                </div>
            </Show>

            // Hidden clean multi-page sheet used only by System Print Dialog fallback
            <div
                id="paperbat-print-sheet"
                class="print-sheet"
                style=move || {
                    let m = print_margin_mm.get();
                    let f = if print_grayscale.get() { "grayscale(100%)" } else { "none" };
                    format!("--print-margin:{m}mm;--print-filter:{f};")
                }
            >
                {move || print_sheet_pages.get().into_iter().map(|url| view! {
                    <img class="print-sheet-page" src=url alt="" />
                }).collect_view()}
            </div>

            // Visual Compare Diff Modal
            {move || compare_report.get().map(|rep| {
                let heading = i18n.tf(
                    "studio.compare.heading",
                    "Visual Compare - Page {page} ({pct}% pixel diff)",
                    &[
                        ("page", &rep.page_number.to_string()),
                        ("pct", &format!("{:.2}", rep.diff_pixel_percent)),
                    ],
                );
                let sub = i18n.tf(
                    "studio.compare.sub",
                    "Magenta pixels highlight visual differences between Document A ({a}p) and Document B ({b}p).",
                    &[("a", &rep.pages_a.to_string()), ("b", &rep.pages_b.to_string())],
                );
                let added_title = i18n.tf("studio.compare.added", "Added Lines ({count})", &[("count", &rep.added_lines.len().to_string())]);
                let added_body = if rep.added_lines.is_empty() {
                    i18n.t("studio.compare.none", "(None)")
                } else {
                    rep.added_lines.join("\n")
                };
                let removed_title = i18n.tf("studio.compare.removed", "Removed Lines ({count})", &[("count", &rep.removed_lines.len().to_string())]);
                let removed_body = if rep.removed_lines.is_empty() {
                    i18n.t("studio.compare.none", "(None)")
                } else {
                    rep.removed_lines.join("\n")
                };
                view! {
                    <div class="modal-backdrop" on:click=move |_| set_compare_report.set(None)>
                        <div
                            class="modal"
                            style="width:780px;max-height:88vh"
                            on:click=move |ev: leptos::ev::MouseEvent| ev.stop_propagation()
                        >
                            <div class="modal-header">
                                <h3>{heading}</h3>
                                <button
                                    type="button"
                                    class="mini-btn"
                                    on:click=move |_| set_compare_report.set(None)
                                >
                                    {svg_icon(IC_X, 16, "currentColor")}
                                </button>
                            </div>
                            <p style="font-size:12px;color:var(--text-muted)">{sub}</p>
                            <div style="display:grid;grid-template-columns:1.3fr 1fr;gap:12px;overflow:auto">
                                <div style="background:#fff;border-radius:6px;overflow:hidden">
                                    <img
                                        src=rep.diff_data_url
                                        alt="Visual diff"
                                        style="width:100%;display:block"
                                    />
                                </div>
                                <div style="display:flex;flex-direction:column;gap:8px;font-size:12px">
                                    <strong style="color:#4ade80">{added_title}</strong>
                                    <pre class="text-preview" style="max-height:160px">{added_body}</pre>
                                    <strong style="color:#f87171">{removed_title}</strong>
                                    <pre class="text-preview" style="max-height:160px">{removed_body}</pre>
                                </div>
                            </div>
                            <div class="modal-actions">
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    on:click=move |_| set_compare_report.set(None)
                                >
                                    {move || i18n.t("common.close", "Close")}
                                </button>
                            </div>
                        </div>
                    </div>
                }
            })}
        </>
    }
}
