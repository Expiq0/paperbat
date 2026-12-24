use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI_INTERNALS__"], catch)]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI_INTERNALS__"])]
    fn transformCallback(callback: &Closure<dyn FnMut(JsValue)>, once: bool) -> u32;
}

pub async fn tauri_invoke<T: DeserializeOwned, A: Serialize>(
    cmd: &str,
    args: &A,
) -> Result<T, String> {
    let js_args = serde_wasm_bindgen::to_value(args).map_err(|e| e.to_string())?;
    let val = invoke(cmd, js_args)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(val).map_err(|e| e.to_string())
}

pub async fn tauri_invoke_unit<A: Serialize>(cmd: &str, args: &A) -> Result<(), String> {
    let js_args = serde_wasm_bindgen::to_value(args).map_err(|e| e.to_string())?;
    invoke(cmd, js_args)
        .await
        .map(|_| ())
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))
}

/// Subscribe to a Tauri event (e.g. `"open-file"`, `"tray-action"`, `"tauri://drag-drop"`).
/// Leaks the closure for app lifetime so listeners stay active while Paperbat runs.
pub fn listen_tauri_event<F>(event: &'static str, handler: F)
where
    F: FnMut(serde_json::Value) + 'static,
{
    wasm_bindgen_futures::spawn_local(async move {
        listen_tauri_event_ready(event, handler).await;
    });
}

pub async fn listen_tauri_event_ready<F>(event: &'static str, mut handler: F)
where
    F: FnMut(serde_json::Value) + 'static,
{
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        if let Ok(val) = serde_wasm_bindgen::from_value::<serde_json::Value>(ev) {
            let payload = val.get("payload").cloned().unwrap_or(val);
            handler(payload);
        }
    });
    let cb_id = transformCallback(&cb, false);
    cb.forget();
    let args = serde_json::json!({
        "event": event,
        "target": { "kind": "Any" },
        "handler": cb_id,
    });
    let _ = tauri_invoke_unit("plugin:event|listen", &args).await;
}

// ---------------------------------------------------------------------------
// Shared Data Models (1:1 with crates/pdf-core & apps/desktop/src-tauri)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageInfo {
    pub page_number: u32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfMetadata {
    pub file_name: String,
    pub file_path: String,
    pub file_size_bytes: u64,
    pub pdf_version: String,
    pub page_count: u32,
    pub encrypted: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub creator: Option<String>,
    pub pages: Vec<PageInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderedPage {
    pub page_number: u32,
    pub width: u32,
    pub height: u32,
    pub data_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageTransform {
    pub source_page: u32,
    pub rotate_delta: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompressionReport {
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub saved_bytes: u64,
    pub reduction_percent: f32,
    pub images_recompressed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub page_number: u32,
    pub snippet: String,
    pub match_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropMargins {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeaderFooterConfig {
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub include_page_numbers: bool,
    pub bates_prefix: Option<String>,
    pub bates_start: u32,
    pub font_size: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareReport {
    pub page_number: u32,
    pub pages_a: u32,
    pub pages_b: u32,
    pub diff_pixel_percent: f32,
    pub diff_data_url: String,
    pub added_lines: Vec<String>,
    pub removed_lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfSummary {
    pub word_count: usize,
    pub estimated_read_minutes: u32,
    pub page_count: u32,
    pub key_points: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditableTextBlock {
    pub op_index: usize,
    #[serde(default)]
    pub op_indices: Vec<usize>,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub pdf_x: f32,
    pub pdf_y: f32,
    pub font_name: String,
    pub font_size: f32,
    #[serde(default)]
    pub font_family: String,
    #[serde(default)]
    pub is_bold: bool,
    #[serde(default)]
    pub is_italic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditableImageBlock {
    pub op_index: usize,
    pub xobject_name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageEditableContent {
    pub page_number: u32,
    #[serde(default)]
    pub page_width_pt: f32,
    #[serde(default)]
    pub page_height_pt: f32,
    pub text_blocks: Vec<EditableTextBlock>,
    pub image_blocks: Vec<EditableImageBlock>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub title: String,
    pub page_number: Option<u32>,
    pub depth: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormFieldInfo {
    pub name: String,
    pub field_type: String,
    pub value: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreflightReport {
    pub pdf_version: String,
    pub page_count: u32,
    pub file_size_bytes: u64,
    pub encrypted: bool,
    pub font_count: usize,
    pub unembedded_fonts: Vec<String>,
    pub image_count: usize,
    pub low_res_images: Vec<String>,
    pub has_metadata: bool,
    pub issues: Vec<String>,
    pub score: u8,
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

// ---------------------------------------------------------------------------
// Native Tauri Dialog Helpers (`plugin:dialog|open` & `plugin:dialog|save`)
// ---------------------------------------------------------------------------

pub async fn pick_open_pdf() -> Option<String> {
    let args = serde_json::json!({
        "options": {
            "multiple": false,
            "directory": false,
            "filters": [
                { "name": "Documents (PDF, Word)", "extensions": ["pdf", "docx"] },
                { "name": "PDF Documents", "extensions": ["pdf"] },
                { "name": "Word Documents (.docx)", "extensions": ["docx"] }
            ]
        }
    });
    let val: serde_json::Value = tauri_invoke("plugin:dialog|open", &args).await.ok()?;
    val.as_str().map(ToString::to_string)
}

pub async fn pick_multiple_pdfs() -> Vec<String> {
    let args = serde_json::json!({
        "options": {
            "multiple": true,
            "directory": false,
            "filters": [{ "name": "PDF Documents", "extensions": ["pdf"] }]
        }
    });
    let Ok(val) = tauri_invoke::<serde_json::Value, _>("plugin:dialog|open", &args).await else {
        return Vec::new();
    };
    if let Some(arr) = val.as_array() {
        arr.iter()
            .filter_map(|v| v.as_str().map(ToString::to_string))
            .collect()
    } else if let Some(s) = val.as_str() {
        vec![s.to_string()]
    } else {
        Vec::new()
    }
}

pub async fn pick_images() -> Vec<String> {
    let args = serde_json::json!({
        "options": {
            "multiple": true,
            "directory": false,
            "filters": [{ "name": "Images", "extensions": ["png", "jpg", "jpeg", "webp", "bmp"] }]
        }
    });
    let Ok(val) = tauri_invoke::<serde_json::Value, _>("plugin:dialog|open", &args).await else {
        return Vec::new();
    };
    if let Some(arr) = val.as_array() {
        arr.iter()
            .filter_map(|v| v.as_str().map(ToString::to_string))
            .collect()
    } else if let Some(s) = val.as_str() {
        vec![s.to_string()]
    } else {
        Vec::new()
    }
}

pub async fn pick_single_image() -> Option<String> {
    let args = serde_json::json!({
        "options": {
            "multiple": false,
            "directory": false,
            "filters": [{ "name": "Images", "extensions": ["png", "jpg", "jpeg", "webp", "bmp"] }]
        }
    });
    let val: serde_json::Value = tauri_invoke("plugin:dialog|open", &args).await.ok()?;
    val.as_str().map(ToString::to_string)
}

pub async fn pick_output_dir() -> Option<String> {
    let args = serde_json::json!({
        "options": {
            "multiple": false,
            "directory": true
        }
    });
    let val: serde_json::Value = tauri_invoke("plugin:dialog|open", &args).await.ok()?;
    val.as_str().map(ToString::to_string)
}

pub async fn pick_save_pdf(default_name: &str) -> Option<String> {
    pick_save_with_ext(default_name, "PDF Document", "pdf").await
}

pub async fn pick_save_with_ext(
    default_name: &str,
    filter_name: &str,
    ext: &str,
) -> Option<String> {
    let args = serde_json::json!({
        "options": {
            "defaultPath": default_name,
            "filters": [{ "name": filter_name, "extensions": [ext] }]
        }
    });
    let val: serde_json::Value = tauri_invoke("plugin:dialog|save", &args).await.ok()?;
    val.as_str().map(ToString::to_string)
}

// ---------------------------------------------------------------------------
// Complete Paperbat Tauri Backend API (46 Commands)
// ---------------------------------------------------------------------------

pub async fn get_startup_files() -> Result<Vec<String>, String> {
    tauri_invoke("cmd_get_startup_files", &serde_json::json!({})).await
}

pub async fn quit_app() -> Result<(), String> {
    tauri_invoke_unit("cmd_quit_app", &serde_json::json!({})).await
}

pub async fn toggle_fullscreen() -> Result<bool, String> {
    tauri_invoke("cmd_toggle_fullscreen", &serde_json::json!({})).await
}

pub async fn update_metadata(
    input: &str,
    title: Option<&str>,
    author: Option<&str>,
    subject: Option<&str>,
    keywords: Option<&str>,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_update_metadata",
        &serde_json::json!({
            "input": input,
            "title": title,
            "author": author,
            "subject": subject,
            "keywords": keywords,
            "output": output
        }),
    )
    .await
}

pub async fn create_temp_output(prefix: &str) -> Result<String, String> {
    tauri_invoke(
        "cmd_create_temp_output",
        &serde_json::json!({ "prefix": prefix }),
    )
    .await
}

pub async fn copy_file(from: &str, to: &str) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_copy_file",
        &serde_json::json!({ "from": from, "to": to }),
    )
    .await
}

pub async fn inspect_pdf(path: &str) -> Result<PdfMetadata, String> {
    tauri_invoke("cmd_inspect_pdf", &serde_json::json!({ "path": path })).await
}

pub async fn render_page(path: &str, page: u32, scale: f32) -> Result<RenderedPage, String> {
    tauri_invoke(
        "cmd_render_page",
        &serde_json::json!({ "path": path, "page": page, "scale": scale }),
    )
    .await
}

pub async fn extract_text(path: &str, pages: Option<&str>) -> Result<String, String> {
    tauri_invoke(
        "cmd_extract_text",
        &serde_json::json!({ "path": path, "pages": pages }),
    )
    .await
}

pub async fn search_text(path: &str, query: &str) -> Result<Vec<SearchHit>, String> {
    tauri_invoke(
        "cmd_search_text",
        &serde_json::json!({ "path": path, "query": query }),
    )
    .await
}

pub async fn merge_pdfs(inputs: &[String], output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_merge_pdfs",
        &serde_json::json!({ "inputs": inputs, "output": output }),
    )
    .await
}

pub async fn split_pdf(input: &str, pages: &str, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_split_pdf",
        &serde_json::json!({ "input": input, "pages": pages, "output": output }),
    )
    .await
}

pub async fn save_organized(
    input: &str,
    transforms: &[PageTransform],
    output: &str,
) -> Result<u32, String> {
    tauri_invoke(
        "cmd_save_organized",
        &serde_json::json!({ "input": input, "transforms": transforms, "output": output }),
    )
    .await
}

pub async fn compress_pdf(
    input: &str,
    preset: &str,
    output: &str,
) -> Result<CompressionReport, String> {
    tauri_invoke(
        "cmd_compress_pdf",
        &serde_json::json!({ "input": input, "preset": preset, "output": output }),
    )
    .await
}

pub async fn stamp_signature(
    input: &str,
    page: u32,
    signature_png_base64: &str,
    rect: NormalizedRect,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_stamp_signature",
        &serde_json::json!({
            "input": input,
            "page": page,
            "signaturePngBase64": signature_png_base64,
            "rect": rect,
            "output": output
        }),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn add_text(
    input: &str,
    page: u32,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: RgbColor,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_text",
        &serde_json::json!({
            "input": input,
            "page": page,
            "text": text,
            "x": x,
            "y": y,
            "fontSize": font_size,
            "color": color,
            "output": output
        }),
    )
    .await
}

pub async fn add_highlight(
    input: &str,
    page: u32,
    rect: NormalizedRect,
    color: RgbColor,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_highlight",
        &serde_json::json!({
            "input": input,
            "page": page,
            "rect": rect,
            "color": color,
            "output": output
        }),
    )
    .await
}

pub async fn add_redact(
    input: &str,
    page: u32,
    rect: NormalizedRect,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_redact",
        &serde_json::json!({ "input": input, "page": page, "rect": rect, "output": output }),
    )
    .await
}

pub async fn add_stamp(
    input: &str,
    page: u32,
    label: &str,
    rect: NormalizedRect,
    color: RgbColor,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_stamp",
        &serde_json::json!({
            "input": input,
            "page": page,
            "label": label,
            "rect": rect,
            "color": color,
            "output": output
        }),
    )
    .await
}

pub async fn add_watermark(
    input: &str,
    text: &str,
    opacity: f32,
    font_size: f32,
    output: &str,
) -> Result<u32, String> {
    tauri_invoke(
        "cmd_add_watermark",
        &serde_json::json!({
            "input": input,
            "text": text,
            "opacity": opacity,
            "fontSize": font_size,
            "output": output
        }),
    )
    .await
}

pub async fn protect_pdf(input: &str, password: &str, output: &str) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_protect_pdf",
        &serde_json::json!({ "input": input, "password": password, "output": output }),
    )
    .await
}

pub async fn unlock_pdf(input: &str, password: &str, output: &str) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_unlock_pdf",
        &serde_json::json!({ "input": input, "password": password, "output": output }),
    )
    .await
}

pub async fn images_to_pdf(images: &[String], output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_images_to_pdf",
        &serde_json::json!({ "images": images, "output": output }),
    )
    .await
}

pub async fn export_images(
    input: &str,
    output_dir: &str,
    format: &str,
    dpi: f32,
    pages: Option<&str>,
) -> Result<Vec<String>, String> {
    tauri_invoke(
        "cmd_export_images",
        &serde_json::json!({
            "input": input,
            "outputDir": output_dir,
            "format": format,
            "dpi": dpi,
            "pages": pages
        }),
    )
    .await
}

pub async fn docx_to_pdf(input: &str, output: &str) -> Result<u32, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        input: &'a str,
        output: &'a str,
    }
    tauri_invoke("cmd_docx_to_pdf", &Args { input, output }).await
}

pub async fn create_sample_pdf() -> Result<String, String> {
    tauri_invoke("cmd_create_sample_pdf", &serde_json::json!({})).await
}

pub async fn add_sticky_note(
    input: &str,
    page: u32,
    author: &str,
    comment: &str,
    x: f32,
    y: f32,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_sticky_note",
        &serde_json::json!({
            "input": input,
            "page": page,
            "author": author,
            "comment": comment,
            "x": x,
            "y": y,
            "output": output
        }),
    )
    .await
}

pub async fn add_freehand_ink(
    input: &str,
    page: u32,
    strokes: &[Vec<NormPoint>],
    stroke_width: f32,
    color: RgbColor,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_add_freehand_ink",
        &serde_json::json!({
            "input": input,
            "page": page,
            "strokes": strokes,
            "strokeWidth": stroke_width,
            "color": color,
            "output": output
        }),
    )
    .await
}

pub async fn crop_pages(input: &str, margins: CropMargins, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_crop_pages",
        &serde_json::json!({ "input": input, "margins": margins, "output": output }),
    )
    .await
}

pub async fn add_header_footer_bates(
    input: &str,
    config: &HeaderFooterConfig,
    output: &str,
) -> Result<u32, String> {
    tauri_invoke(
        "cmd_add_header_footer_bates",
        &serde_json::json!({ "input": input, "config": config, "output": output }),
    )
    .await
}

pub async fn sanitize_metadata(input: &str, output: &str) -> Result<usize, String> {
    tauri_invoke(
        "cmd_sanitize_metadata",
        &serde_json::json!({ "input": input, "output": output }),
    )
    .await
}

pub async fn compare_pdfs(path_a: &str, path_b: &str, page: u32) -> Result<CompareReport, String> {
    tauri_invoke(
        "cmd_compare_pdfs",
        &serde_json::json!({ "pathA": path_a, "pathB": path_b, "page": page }),
    )
    .await
}

pub async fn summarize_pdf(path: &str, max_points: usize) -> Result<PdfSummary, String> {
    tauri_invoke(
        "cmd_summarize_pdf",
        &serde_json::json!({ "path": path, "maxPoints": max_points }),
    )
    .await
}

pub async fn create_template_pdf(kind: &str) -> Result<String, String> {
    tauri_invoke(
        "cmd_create_template_pdf",
        &serde_json::json!({ "kind": kind }),
    )
    .await
}

pub async fn inspect_page_elements(path: &str, page: u32) -> Result<PageEditableContent, String> {
    tauri_invoke(
        "cmd_inspect_page_elements",
        &serde_json::json!({ "path": path, "page": page }),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn edit_text_block(
    input: &str,
    page: u32,
    op_index: usize,
    new_text: &str,
    new_font_size: Option<f32>,
    new_x_norm: Option<f32>,
    new_y_norm: Option<f32>,
    new_color: Option<RgbColor>,
    bold: bool,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_edit_text_block",
        &serde_json::json!({
            "input": input,
            "page": page,
            "opIndex": op_index,
            "newText": new_text,
            "newFontSize": new_font_size,
            "newXNorm": new_x_norm,
            "newYNorm": new_y_norm,
            "newColor": new_color,
            "bold": bold,
            "output": output
        }),
    )
    .await
}

pub async fn export_docx(input: &str, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_export_docx",
        &serde_json::json!({ "input": input, "output": output }),
    )
    .await
}

pub async fn export_markdown(input: &str, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_export_markdown",
        &serde_json::json!({ "input": input, "output": output }),
    )
    .await
}

pub async fn export_html(input: &str, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_export_html",
        &serde_json::json!({ "input": input, "output": output }),
    )
    .await
}

pub async fn list_bookmarks(path: &str) -> Result<Vec<BookmarkItem>, String> {
    tauri_invoke("cmd_list_bookmarks", &serde_json::json!({ "path": path })).await
}

pub async fn list_form_fields(path: &str) -> Result<Vec<FormFieldInfo>, String> {
    tauri_invoke("cmd_list_form_fields", &serde_json::json!({ "path": path })).await
}

pub async fn fill_form_fields(
    input: &str,
    values: &HashMap<String, String>,
    output: &str,
) -> Result<usize, String> {
    tauri_invoke(
        "cmd_fill_form_fields",
        &serde_json::json!({ "input": input, "values": values, "output": output }),
    )
    .await
}

pub async fn preflight_audit(path: &str) -> Result<PreflightReport, String> {
    tauri_invoke("cmd_preflight_audit", &serde_json::json!({ "path": path })).await
}

pub async fn insert_blank_page(input: &str, after_page: u32, output: &str) -> Result<u32, String> {
    tauri_invoke(
        "cmd_insert_blank_page",
        &serde_json::json!({ "input": input, "afterPage": after_page, "output": output }),
    )
    .await
}

pub async fn burst_pdf(
    input: &str,
    pages_per_chunk: u32,
    output_dir: &str,
) -> Result<Vec<String>, String> {
    tauri_invoke(
        "cmd_burst_pdf",
        &serde_json::json!({
            "input": input,
            "pagesPerChunk": pages_per_chunk,
            "outputDir": output_dir
        }),
    )
    .await
}

pub async fn insert_image_on_page(
    input: &str,
    page: u32,
    image_path: &str,
    rect: NormalizedRect,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_insert_image_on_page",
        &serde_json::json!({
            "input": input,
            "page": page,
            "imagePath": image_path,
            "rect": rect,
            "output": output
        }),
    )
    .await
}

pub async fn find_replace_text(
    input: &str,
    find: &str,
    replace: &str,
    page: Option<u32>,
    output: &str,
) -> Result<usize, String> {
    tauri_invoke(
        "cmd_find_replace_text",
        &serde_json::json!({
            "input": input,
            "find": find,
            "replace": replace,
            "page": page,
            "output": output
        }),
    )
    .await
}

pub async fn replace_pdf_image(
    input: &str,
    page: u32,
    xobject_name: &str,
    new_image_path: &str,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_replace_pdf_image",
        &serde_json::json!({
            "input": input,
            "page": page,
            "xobjectName": xobject_name,
            "newImagePath": new_image_path,
            "output": output
        }),
    )
    .await
}

pub async fn delete_pdf_image(
    input: &str,
    page: u32,
    op_index: usize,
    output: &str,
) -> Result<(), String> {
    tauri_invoke_unit(
        "cmd_delete_pdf_image",
        &serde_json::json!({
            "input": input,
            "page": page,
            "opIndex": op_index,
            "output": output
        }),
    )
    .await
}

// ---------------------------------------------------------------------------
// Browser localStorage Helpers (Recent files, Themes, Spaces, Crash Recovery)
// ---------------------------------------------------------------------------

pub fn storage_get(key: &str) -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()??
        .get_item(key)
        .ok()?
}

pub fn storage_set(key: &str, value: &str) {
    if let Some(Some(storage)) = web_sys::window().and_then(|w| w.local_storage().ok()) {
        let _ = storage.set_item(key, value);
    }
}

pub fn storage_remove(key: &str) {
    if let Some(Some(storage)) = web_sys::window().and_then(|w| w.local_storage().ok()) {
        let _ = storage.remove_item(key);
    }
}

pub fn set_document_theme(theme: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("data-theme", theme);
    }
}

pub fn now_hhmm() -> String {
    let d = js_sys::Date::new_0();
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}
