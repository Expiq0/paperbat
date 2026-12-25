#![forbid(unsafe_code)]

mod printing;
mod scanner;
mod translation;
mod updater;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use pdf_core::{
    AddTextOptions, BookmarkItem, CompressOptions, CompressPreset, CompressionReport, CropMargins,
    FormFieldInfo, HeaderFooterConfig, ImageExportFormat, NormPoint, NormalizedRect,
    PageEditableContent, PageTransform, PdfError, PdfMetadata, PdfRenderCache, PdfSummary,
    PreflightReport, RgbColor, SearchHit, SignatureInfo, SystemFontFamily, TemplateKind,
    TextEditStyle, add_freehand_ink, add_header_footer_bates, add_highlight_rect, add_redact_rect,
    add_stamp, add_sticky_note, add_text_annotation_rich, add_watermark, burst_pdf, compare_pdfs,
    compress_pdf, create_sample_pdf, create_template_pdf, crop_pages, delete_pdf_image,
    docx_to_pdf, edit_text_block_styled, export_pages_to_images, export_to_docx, export_to_html,
    export_to_markdown, extract_text, fill_form_fields, find_and_replace_text, images_to_pdf,
    insert_blank_page, insert_file_pages_after, insert_image_on_page, inspect_page_elements,
    inspect_page_translation_blocks, inspect_pdf, inspect_signatures, list_bookmarks,
    list_form_fields, list_system_fonts,
    merge_pdfs, parse_page_ranges, preflight_audit, protect_pdf, read_image_preview_png,
    reorder_and_transform, replace_pdf_image, requires_password, sanitize_metadata, search_text,
    split_pdf, stamp_signature_png_pages, summarize_pdf, unlock_pdf, update_metadata,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{Emitter, Manager, WindowEvent};
#[cfg(not(target_os = "android"))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);
static FRONTEND_READY: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_os = "android"))]
static TRAY_ACTIVE: AtomicBool = AtomicBool::new(false);

struct StartupFiles(Mutex<Vec<String>>);

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_pdf_args(args: &[String], base_dir: Option<&std::path::Path>) -> Vec<String> {
    let cwd = base_dir
        .map(std::path::Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok());

    args.iter()
        .skip(1)
        .filter_map(|raw| {
            let trimmed = raw.trim().trim_matches('"');
            if trimmed.is_empty() || trimmed.starts_with('-') {
                return None;
            }
            let normalized = if cfg!(windows) {
                if let Some(rest) = trimmed.strip_prefix("file:///") {
                    percent_decode(rest).replace('/', std::path::MAIN_SEPARATOR_STR)
                } else {
                    trimmed.to_string()
                }
            } else if let Some(rest) = trimmed.strip_prefix("file://") {
                percent_decode(rest)
            } else {
                trimmed.to_string()
            };
            let lo = normalized.to_ascii_lowercase();
            if !(lo.ends_with(".pdf") || lo.ends_with(".docx")) {
                return None;
            }
            let path = PathBuf::from(&normalized);
            let resolved = if path.is_relative() {
                cwd.as_ref().map(|d| d.join(&path)).unwrap_or(path)
            } else {
                path
            };
            resolved
                .exists()
                .then(|| resolved.to_string_lossy().into_owned())
        })
        .collect()
}

#[cfg(not(target_os = "android"))]
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn cmd_get_startup_files(state: tauri::State<'_, StartupFiles>) -> Vec<String> {
    FRONTEND_READY.store(true, Ordering::SeqCst);
    state
        .0
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default()
}

pub(crate) fn session_temp_dir() -> PathBuf {
    std::env::temp_dir().join(format!("paperbat-session-{}", std::process::id()))
}

pub(crate) fn next_temp_seq() -> u64 {
    TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn cleanup_session_temp() {
    let dir = session_temp_dir();
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tauri::command]
fn cmd_toggle_fullscreen(app: tauri::AppHandle) -> Result<bool, String> {
    #[cfg(not(target_os = "android"))]
    {
        if let Some(window) = app.get_webview_window("main") {
            let cur = window.is_fullscreen().unwrap_or(false);
            window.set_fullscreen(!cur).map_err(|e| e.to_string())?;
            return Ok(!cur);
        }
    }
    let _ = app;
    Ok(false)
}

#[tauri::command]
async fn cmd_update_metadata(
    input: String,
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    keywords: Option<String>,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        update_metadata(
            &PathBuf::from(input),
            title.as_deref(),
            author.as_deref(),
            subject.as_deref(),
            keywords.as_deref(),
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn cmd_quit_app(app: tauri::AppHandle) {
    cleanup_session_temp();
    app.exit(0);
}

#[derive(Serialize)]
struct RenderedPageDto {
    page_number: u32,
    width: u32,
    height: u32,
    data_url: String,
}

#[derive(Serialize)]
struct CompareReportDto {
    page_number: u32,
    pages_a: u32,
    pages_b: u32,
    diff_pixel_percent: f32,
    diff_data_url: String,
    added_lines: Vec<String>,
    removed_lines: Vec<String>,
}

#[tauri::command]
fn cmd_create_temp_output(prefix: String) -> Result<String, String> {
    let dir = session_temp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let safe_prefix: String = prefix
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(24)
        .collect();
    let name = format!(
        "{}_{}_{}.pdf",
        if safe_prefix.is_empty() {
            "edit"
        } else {
            &safe_prefix
        },
        std::process::id(),
        seq
    );
    Ok(dir.join(name).to_string_lossy().to_string())
}

#[tauri::command]
async fn cmd_copy_file(from: String, to: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&from);
        let dst = PathBuf::from(&to);
        if src == dst {
            return Ok(());
        }
        let is_pdf = |p: &std::path::Path| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        };
        if !is_pdf(&src) || !is_pdf(&dst) {
            return Err("Only .pdf files may be saved through cmd_copy_file".to_string());
        }
        let parent = dst
            .parent()
            .ok_or_else(|| "Destination path has no parent directory".to_string())?;
        let tmp = parent.join(format!(
            ".paperbat-save-{}-{}.tmp",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::copy(&src, &tmp).map_err(|e| e.to_string())?;
        if let Err(err) = std::fs::rename(&tmp, &dst) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_inspect_pdf(path: String) -> Result<PdfMetadata, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = PathBuf::from(path);
        if requires_password(&pb)? {
            return Err(PdfError::PasswordRequired);
        }
        inspect_pdf(&pb)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| match e {
        PdfError::PasswordRequired => "PASSWORD_REQUIRED".to_string(),
        other => other.to_string(),
    })
}

#[tauri::command]
async fn cmd_render_page(
    cache: tauri::State<'_, PdfRenderCache>,
    path: String,
    page: u32,
    scale: f32,
) -> Result<RenderedPageDto, String> {
    let cache = cache.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let rendered = cache.render_page_png(&PathBuf::from(path), page, scale)?;
        let data_url = format!(
            "data:image/png;base64,{}",
            STANDARD.encode(&rendered.png_bytes)
        );
        Ok::<_, pdf_core::PdfError>(RenderedPageDto {
            page_number: rendered.page_number,
            width: rendered.width,
            height: rendered.height,
            data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_extract_text(path: String, pages: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = PathBuf::from(&path);
        let selected = match pages {
            Some(spec) if !spec.trim().is_empty() => {
                let meta = inspect_pdf(&pb)?;
                Some(parse_page_ranges(&spec, meta.page_count)?)
            }
            _ => None,
        };
        extract_text(&pb, selected.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_search_text(path: String, query: String) -> Result<Vec<SearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || search_text(&PathBuf::from(path), &query))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_merge_pdfs(inputs: Vec<String>, output: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
        merge_pdfs(&paths, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_split_pdf(input: String, pages: String, output: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        split_pdf(&PathBuf::from(input), &pages, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_save_organized(
    input: String,
    transforms: Vec<PageTransform>,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        reorder_and_transform(&PathBuf::from(input), &transforms, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_compress_pdf(
    input: String,
    preset: CompressPreset,
    output: String,
) -> Result<CompressionReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        compress_pdf(
            &PathBuf::from(input),
            CompressOptions::from_preset(preset),
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_stamp_signature(
    input: String,
    page: u32,
    pages: Option<Vec<u32>>,
    signature_png_base64: String,
    rect: NormalizedRect,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let raw_b64 = signature_png_base64
            .split_once(',')
            .map(|(_, b)| b)
            .unwrap_or(&signature_png_base64);
        let png_bytes = STANDARD
            .decode(raw_b64)
            .map_err(|e| pdf_core::PdfError::InvalidInput(format!("Invalid PNG base64: {e}")))?;
        let target_pages = pages
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| vec![page]);
        stamp_signature_png_pages(
            &PathBuf::from(input),
            &target_pages,
            &png_bytes,
            rect,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_inspect_signatures(path: String) -> Result<Vec<SignatureInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_signatures(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn cmd_add_text(
    input: String,
    page: u32,
    text: String,
    x: f32,
    y: f32,
    font_size: f32,
    font_family: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
    color: RgbColor,
    align: Option<String>,
    highlight_color: Option<RgbColor>,
    script: Option<String>,
    letter_spacing: Option<f32>,
    line_height: Option<f32>,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_text_annotation_rich(
            &PathBuf::from(input),
            page,
            &text,
            x,
            y,
            font_size,
            font_family.as_deref().unwrap_or("sans"),
            bold.unwrap_or(false),
            italic.unwrap_or(false),
            underline.unwrap_or(false),
            strikethrough.unwrap_or(false),
            color,
            &AddTextOptions {
                align,
                highlight_color,
                script,
                letter_spacing: letter_spacing.unwrap_or(0.0),
                line_height: line_height.unwrap_or(1.28),
            },
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_highlight(
    input: String,
    page: u32,
    rect: NormalizedRect,
    color: RgbColor,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_highlight_rect(
            &PathBuf::from(input),
            page,
            rect,
            color,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_redact(
    input: String,
    page: u32,
    rect: NormalizedRect,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_redact_rect(&PathBuf::from(input), page, rect, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_stamp(
    input: String,
    page: u32,
    label: String,
    rect: NormalizedRect,
    color: RgbColor,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_stamp(
            &PathBuf::from(input),
            page,
            &label,
            rect,
            color,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_watermark(
    input: String,
    text: String,
    opacity: f32,
    font_size: f32,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_watermark(
            &PathBuf::from(input),
            &text,
            opacity,
            font_size,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn cmd_add_sticky_note(
    input: String,
    page: u32,
    author: String,
    comment: String,
    x: f32,
    y: f32,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_sticky_note(
            &PathBuf::from(input),
            page,
            &author,
            &comment,
            x,
            y,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_freehand_ink(
    input: String,
    page: u32,
    strokes: Vec<Vec<NormPoint>>,
    stroke_width: f32,
    color: RgbColor,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_freehand_ink(
            &PathBuf::from(input),
            page,
            &strokes,
            stroke_width,
            color,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_crop_pages(
    input: String,
    margins: CropMargins,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crop_pages(&PathBuf::from(input), margins, None, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_header_footer_bates(
    input: String,
    config: HeaderFooterConfig,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        add_header_footer_bates(&PathBuf::from(input), &config, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_sanitize_metadata(input: String, output: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        sanitize_metadata(&PathBuf::from(input), &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_compare_pdfs(
    path_a: String,
    path_b: String,
    page: u32,
) -> Result<CompareReportDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let rep = compare_pdfs(&PathBuf::from(path_a), &PathBuf::from(path_b), page)?;
        Ok::<_, pdf_core::PdfError>(CompareReportDto {
            page_number: rep.page_number,
            pages_a: rep.pages_a,
            pages_b: rep.pages_b,
            diff_pixel_percent: rep.diff_pixel_percent,
            diff_data_url: format!(
                "data:image/png;base64,{}",
                STANDARD.encode(&rep.diff_png_bytes)
            ),
            added_lines: rep.added_lines,
            removed_lines: rep.removed_lines,
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_summarize_pdf(path: String, max_points: usize) -> Result<PdfSummary, String> {
    tauri::async_runtime::spawn_blocking(move || summarize_pdf(&PathBuf::from(path), max_points))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_create_template_pdf(kind: TemplateKind) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let slug = match kind {
            TemplateKind::Invoice => "invoice",
            TemplateKind::Resume => "resume",
            TemplateKind::MeetingNotes => "meeting-notes",
            TemplateKind::Flyer => "flyer",
            TemplateKind::CoverLetter => "cover-letter",
            TemplateKind::Proposal => "proposal",
            TemplateKind::Contract => "contract",
            TemplateKind::Certificate => "certificate",
        };
        let out = std::env::temp_dir().join(format!("paperbat-template-{slug}.pdf"));
        create_template_pdf(kind, &out)?;
        Ok::<_, pdf_core::PdfError>(out.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_protect_pdf(input: String, password: String, output: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        protect_pdf(
            &PathBuf::from(input),
            &password,
            None,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_unlock_pdf(input: String, password: String, output: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        unlock_pdf(&PathBuf::from(input), &password, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_images_to_pdf(images: Vec<String>, output: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = images.into_iter().map(PathBuf::from).collect();
        images_to_pdf(&paths, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_export_images(
    input: String,
    output_dir: String,
    format: ImageExportFormat,
    dpi: f32,
    pages: Option<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = PathBuf::from(&input);
        let selected = match pages {
            Some(spec) if !spec.trim().is_empty() => {
                let meta = inspect_pdf(&pb)?;
                Some(parse_page_ranges(&spec, meta.page_count)?)
            }
            _ => None,
        };
        let written = export_pages_to_images(
            &pb,
            &PathBuf::from(output_dir),
            format,
            dpi,
            selected.as_deref(),
        )?;
        Ok::<_, pdf_core::PdfError>(
            written
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_export_docx(input: String, output: String) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        export_to_docx(&PathBuf::from(input), &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_export_markdown(input: String, output: String) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        export_to_markdown(&PathBuf::from(input), &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_export_html(input: String, output: String) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        export_to_html(&PathBuf::from(input), &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_list_bookmarks(path: String) -> Result<Vec<BookmarkItem>, String> {
    tauri::async_runtime::spawn_blocking(move || list_bookmarks(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_list_form_fields(path: String) -> Result<Vec<FormFieldInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || list_form_fields(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_fill_form_fields(
    input: String,
    values: HashMap<String, String>,
    output: String,
) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        fill_form_fields(&PathBuf::from(input), &values, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_preflight_audit(path: String) -> Result<PreflightReport, String> {
    tauri::async_runtime::spawn_blocking(move || preflight_audit(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_insert_blank_page(
    input: String,
    after_page: u32,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        insert_blank_page(&PathBuf::from(input), after_page, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_insert_file_pages(
    input: String,
    insert_path: String,
    after_page: u32,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        insert_file_pages_after(
            &PathBuf::from(input),
            &PathBuf::from(insert_path),
            after_page,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_burst_pdf(
    input: String,
    pages_per_chunk: u32,
    output_dir: String,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = burst_pdf(
            &PathBuf::from(input),
            pages_per_chunk,
            &PathBuf::from(output_dir),
        )?;
        Ok::<_, pdf_core::PdfError>(
            files
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_insert_image_on_page(
    input: String,
    page: u32,
    image_path: String,
    rect: NormalizedRect,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        insert_image_on_page(
            &PathBuf::from(input),
            page,
            &PathBuf::from(image_path),
            rect,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_inspect_page_elements(path: String, page: u32) -> Result<PageEditableContent, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_page_elements(&PathBuf::from(path), page))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_inspect_page_translation_blocks(path: String, page: u32) -> Result<PageEditableContent, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_page_translation_blocks(&PathBuf::from(path), page))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn cmd_edit_text_block(
    input: String,
    page: u32,
    op_index: usize,
    new_text: String,
    new_font_size: Option<f32>,
    font_family: Option<String>,
    new_x_norm: Option<f32>,
    new_y_norm: Option<f32>,
    new_color: Option<RgbColor>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
    align: Option<String>,
    highlight_color: Option<RgbColor>,
    script: Option<String>,
    letter_spacing: Option<f32>,
    line_height: Option<f32>,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        edit_text_block_styled(
            &PathBuf::from(input),
            page,
            op_index,
            &new_text,
            &TextEditStyle {
                font_size: new_font_size,
                font_family,
                color: new_color,
                bold,
                italic,
                underline: underline.unwrap_or(false),
                strikethrough: strikethrough.unwrap_or(false),
                new_x_norm,
                new_y_norm,
                align,
                highlight_color,
                script,
                letter_spacing: letter_spacing.unwrap_or(0.0),
                line_height: line_height.unwrap_or(1.2),
            },
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_list_system_fonts() -> Result<Vec<SystemFontFamily>, String> {
    tauri::async_runtime::spawn_blocking(list_system_fonts)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_check_default_pdf_app() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let out = std::process::Command::new("reg.exe")
                .args([
                    "query",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice",
                    "/v",
                    "ProgId",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            if let Ok(o) = out
                && o.status.success()
            {
                let stdout = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
                return stdout.contains("paperbat.pdf");
            }
            false
        }
        #[cfg(target_os = "linux")]
        {
            let out = std::process::Command::new("xdg-mime")
                .args(["query", "default", "application/pdf"])
                .output();
            if let Ok(o) = out
                && o.status.success()
            {
                let stdout = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
                return stdout.contains("paperbat");
            }
            false
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            false
        }
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
async fn cmd_set_default_pdf_app() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe_s = exe.to_string_lossy().to_string();
            let exe_name = exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "paperbat-desktop.exe".to_string());
            let open_cmd = format!("\"{exe_s}\" \"%1\"");
            let icon_val = format!("{exe_s},0");
            let app_key = format!(r"HKCU\Software\Classes\Applications\{exe_name}");

            let app_types_key = format!(r"{app_key}\SupportedTypes");
            let app_cmd_key = format!(r"{app_key}\shell\open\command");

            let entries: Vec<(&str, Option<&str>, &str)> = vec![
                (
                    r"HKCU\Software\Classes\Paperbat.PDF",
                    None,
                    "Paperbat PDF Document",
                ),
                (
                    r"HKCU\Software\Classes\Paperbat.PDF",
                    Some("FriendlyTypeName"),
                    "Paperbat PDF Document",
                ),
                (
                    r"HKCU\Software\Classes\Paperbat.PDF\DefaultIcon",
                    None,
                    &icon_val,
                ),
                (
                    r"HKCU\Software\Classes\Paperbat.PDF\shell\open\command",
                    None,
                    &open_cmd,
                ),
                (
                    r"HKCU\Software\Classes\.pdf\OpenWithProgids",
                    Some("Paperbat.PDF"),
                    "",
                ),
                (&app_types_key, Some(".pdf"), ""),
                (&app_cmd_key, None, &open_cmd),
                (
                    r"HKCU\Software\Paperbat\Capabilities",
                    Some("ApplicationName"),
                    "Paperbat",
                ),
                (
                    r"HKCU\Software\Paperbat\Capabilities",
                    Some("ApplicationDescription"),
                    "Free offline PDF viewer and editor",
                ),
                (
                    r"HKCU\Software\Paperbat\Capabilities\FileAssociations",
                    Some(".pdf"),
                    "Paperbat.PDF",
                ),
                (
                    r"HKCU\Software\RegisteredApplications",
                    Some("Paperbat"),
                    r"Software\Paperbat\Capabilities",
                ),
            ];
            for (key, value_name, data) in entries {
                let mut cmd = std::process::Command::new("reg.exe");
                cmd.arg("add").arg(key);
                if let Some(vn) = value_name {
                    cmd.arg("/v").arg(vn);
                } else {
                    cmd.arg("/ve");
                }
                cmd.args(["/t", "REG_SZ", "/d", data, "/f"])
                    .creation_flags(CREATE_NO_WINDOW);
                let _ = cmd.output();
            }
            let _ = std::process::Command::new("explorer.exe")
                .arg("ms-settings:defaultapps?registeredAppUser=Paperbat")
                .spawn();
            Ok("opened_windows_settings".to_string())
        }
        #[cfg(target_os = "linux")]
        {
            let status = std::process::Command::new("xdg-mime")
                .args(["default", "dev.paperbat.pdf.desktop", "application/pdf"])
                .status()
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok("set_linux_default".to_string())
            } else {
                Err("xdg-mime failed to register default PDF viewer".to_string())
            }
        }
        #[cfg(target_os = "macos")]
        {
            Ok("macos_finder_guide".to_string())
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            Ok("mobile_default_guide".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_find_replace_text(
    input: String,
    find: String,
    replace: String,
    page: Option<u32>,
    output: String,
) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        find_and_replace_text(
            &PathBuf::from(input),
            &find,
            &replace,
            page,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ImagePreviewDto {
    data_url: String,
    width: u32,
    height: u32,
}

#[tauri::command]
async fn cmd_read_image_preview(path: String) -> Result<ImagePreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (png_bytes, width, height) = read_image_preview_png(&PathBuf::from(path), 640)?;
        let data_url = format!("data:image/png;base64,{}", STANDARD.encode(png_bytes));
        Ok::<_, PdfError>(ImagePreviewDto {
            data_url,
            width,
            height,
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_replace_pdf_image(
    input: String,
    page: u32,
    xobject_name: String,
    new_image_path: String,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        replace_pdf_image(
            &PathBuf::from(input),
            page,
            &xobject_name,
            &PathBuf::from(new_image_path),
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_delete_pdf_image(
    input: String,
    page: u32,
    op_index: usize,
    output: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        delete_pdf_image(
            &PathBuf::from(input),
            page,
            op_index,
            &PathBuf::from(output),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_docx_to_pdf(input: String, output: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        docx_to_pdf(&PathBuf::from(input), &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_create_sample_pdf() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out = std::env::temp_dir().join("paperbat-sample-document.pdf");
        create_sample_pdf(&out, 4)?;
        Ok::<_, pdf_core::PdfError>(out.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    updater::cleanup_old_portable_binary();
    let initial_args: Vec<String> = std::env::args().collect();
    let initial_pdfs = extract_pdf_args(&initial_args, None);

    let builder = tauri::Builder::default()
        .manage(StartupFiles(Mutex::new(initial_pdfs)))
        .manage(PdfRenderCache::new())
        .plugin(tauri_plugin_dialog::init());

    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        show_main_window(app);
        let files = extract_pdf_args(&argv, Some(std::path::Path::new(&cwd)));
        if FRONTEND_READY.load(Ordering::SeqCst) {
            for pdf in files {
                let _ = app.emit("open-file", pdf);
            }
        } else if let Ok(mut guard) = app.state::<StartupFiles>().0.lock() {
            guard.extend(files);
        }
    }));

    builder
        .setup(|app| {
            #[cfg(not(target_os = "android"))]
            {
                let show_item =
                    MenuItem::with_id(app, "show", "Open Paperbat", true, None::<&str>)?;
                let open_item =
                    MenuItem::with_id(app, "open_pdf", "Open PDF…", true, None::<&str>)?;
                let combine_item =
                    MenuItem::with_id(app, "combine_pdfs", "Combine PDFs…", true, None::<&str>)?;
                let images_item =
                    MenuItem::with_id(app, "images_to_pdf", "Images → PDF…", true, None::<&str>)?;
                let scan_item = MenuItem::with_id(
                    app,
                    "scan_to_pdf",
                    "Create from Scan...",
                    true,
                    None::<&str>,
                )?;
                let sep = PredefinedMenuItem::separator(app)?;
                let quit_item =
                    MenuItem::with_id(app, "quit", "Quit Paperbat", true, None::<&str>)?;
                let tray_menu = Menu::with_items(
                    app,
                    &[
                        &show_item,
                        &sep,
                        &open_item,
                        &combine_item,
                        &images_item,
                        &scan_item,
                        &sep,
                        &quit_item,
                    ],
                )?;

                let mut tray_builder = TrayIconBuilder::new()
                    .tooltip("Paperbat - Free Offline PDF Studio (Click to open)")
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id().as_ref() {
                        "show" => show_main_window(app),
                        "open_pdf" => {
                            show_main_window(app);
                            let _ = app.emit("tray-action", "open_pdf");
                        }
                        "combine_pdfs" => {
                            show_main_window(app);
                            let _ = app.emit("tray-action", "combine_pdfs");
                        }
                        "images_to_pdf" => {
                            show_main_window(app);
                            let _ = app.emit("tray-action", "images_to_pdf");
                        }
                        "scan_to_pdf" => {
                            show_main_window(app);
                            let _ = app.emit("tray-action", "scan_to_pdf");
                        }
                        "quit" => {
                            cleanup_session_temp();
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            show_main_window(tray.app_handle());
                        }
                    });

                if let Ok(app_icon) =
                    tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))
                {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.set_icon(app_icon.clone());
                    }
                    tray_builder = tray_builder.icon(app_icon);
                } else if let Some(icon) = app.default_window_icon() {
                    tray_builder = tray_builder.icon(icon.clone());
                }
                if tray_builder.build(app).is_ok() {
                    TRAY_ACTIVE.store(true, Ordering::SeqCst);
                }
            }
            let _ = app;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                #[cfg(not(target_os = "android"))]
                if cfg!(target_os = "windows") && TRAY_ACTIVE.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
                let _ = (window, api);
                cleanup_session_temp();
            }
        })
        .invoke_handler(tauri::generate_handler![
            cmd_get_startup_files,
            translation::cmd_translate_selection,
            translation::cmd_get_translation_settings,
            translation::cmd_save_translation_settings,
            translation::list_local_translation_models,
            translation::cmd_translate_blocks,
            translation::cmd_cancel_translation_job,
            translation::cmd_finish_translation_job,
            cmd_toggle_fullscreen,
            cmd_update_metadata,
            cmd_quit_app,
            cmd_create_temp_output,
            cmd_copy_file,
            cmd_inspect_pdf,
            cmd_render_page,
            cmd_extract_text,
            cmd_search_text,
            cmd_merge_pdfs,
            cmd_split_pdf,
            cmd_save_organized,
            cmd_compress_pdf,
            cmd_stamp_signature,
            cmd_inspect_signatures,
            cmd_add_text,
            cmd_add_highlight,
            cmd_add_redact,
            cmd_add_stamp,
            cmd_add_watermark,
            cmd_add_sticky_note,
            cmd_add_freehand_ink,
            cmd_crop_pages,
            cmd_add_header_footer_bates,
            cmd_sanitize_metadata,
            cmd_compare_pdfs,
            cmd_summarize_pdf,
            cmd_create_template_pdf,
            cmd_protect_pdf,
            cmd_unlock_pdf,
            cmd_images_to_pdf,
            cmd_export_images,
            cmd_export_docx,
            cmd_export_markdown,
            cmd_export_html,
            cmd_list_bookmarks,
            cmd_list_form_fields,
            cmd_fill_form_fields,
            cmd_preflight_audit,
            cmd_insert_blank_page,
            cmd_insert_file_pages,
            scanner::cmd_scan_to_pdf,
            scanner::cmd_scan_insert_page,
            cmd_burst_pdf,
            cmd_insert_image_on_page,
            cmd_read_image_preview,
            cmd_inspect_page_elements,
            cmd_inspect_page_translation_blocks,
            cmd_edit_text_block,
            cmd_list_system_fonts,
            cmd_check_default_pdf_app,
            cmd_set_default_pdf_app,
            cmd_find_replace_text,
            cmd_replace_pdf_image,
            cmd_delete_pdf_image,
            cmd_docx_to_pdf,
            cmd_create_sample_pdf,
            updater::cmd_check_for_updates,
            updater::cmd_download_and_install_update,
            updater::cmd_open_external_url,
            printing::cmd_list_printers,
            printing::cmd_print_pdf,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Paperbat desktop application")
        .run(|app, event| {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            if let tauri::RunEvent::Opened { urls } = event {
                let files: Vec<String> = urls
                    .into_iter()
                    .filter_map(|u| {
                        let s = u.as_str();
                        s.strip_prefix("file://").map(|p| percent_decode(p))
                    })
                    .filter(|p| {
                        let lo = p.to_ascii_lowercase();
                        lo.ends_with(".pdf") || lo.ends_with(".docx")
                    })
                    .collect();
                if !files.is_empty() {
                    show_main_window(app);
                    if FRONTEND_READY.load(Ordering::SeqCst) {
                        for f in files {
                            let _ = app.emit("open-file", f);
                        }
                    } else if let Ok(mut guard) = app.state::<StartupFiles>().0.lock() {
                        guard.extend(files);
                    }
                }
            }
            let _ = (app, event);
        });
}
