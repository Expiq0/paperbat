#![forbid(unsafe_code)]

pub mod annotate;
pub mod compress;
pub mod convert;
pub mod edit_in_place;
pub mod export_docs;
pub mod fonts;
pub mod forms_bookmarks;
pub mod inspect;
pub mod organize;
mod page;
pub mod pro_tools;
pub mod protect;
pub mod redact;
pub mod render;
pub mod sign;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("PDF structure error: {0}")]
    Lopdf(#[from] lopdf::Error),

    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("Archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("PDF render error: {0}")]
    Render(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Page {page} out of range (document has {total} pages)")]
    PageOutOfRange { page: u32, total: u32 },

    #[error("Password required to open encrypted PDF")]
    PasswordRequired,
}

pub type Result<T> = std::result::Result<T, PdfError>;

static ATOMIC_SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Save a `lopdf::Document` atomically via a sibling temporary file + rename so an I/O error
/// or in-place overwrite (`input == output`) can never truncate or corrupt the target PDF.
pub(crate) fn save_doc_atomic(doc: &mut lopdf::Document, output: &std::path::Path) -> Result<()> {
    write_atomic(output, |file| Ok(doc.save_to(file)?))
}

/// Write a file through a sibling temporary file that replaces it only on success.
pub(crate) fn write_atomic(
    output: &std::path::Path,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<()> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let seq = ATOMIC_SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = parent.join(format!(".paperbat-write-{}-{seq}.tmp", std::process::id()));

    let write_res = (|| -> Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        write(&mut file)?;
        std::io::Write::flush(&mut file)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }

    if let Err(err) = std::fs::rename(&tmp, output) {
        let _ = std::fs::remove_file(&tmp);
        return Err(PdfError::Io(err));
    }
    Ok(())
}

pub use annotate::{
    AddTextOptions, RgbColor, add_highlight_rect, add_stamp, add_text_annotation,
    add_text_annotation_rich, add_text_annotation_styled, add_watermark,
};
pub use compress::{CompressOptions, CompressPreset, CompressionReport, compress_pdf};
pub use convert::{create_sample_pdf, docx_to_pdf, images_to_pdf};
pub use edit_in_place::{
    EditableImageBlock, EditableTextBlock, PageEditableContent, TextEditStyle, delete_pdf_image,
    edit_text_block_in_place, edit_text_block_styled, find_and_replace_text, inspect_page_elements,
    inspect_page_translation_blocks,
    replace_pdf_image,
};
pub use export_docs::{export_to_docx, export_to_html, export_to_markdown};
pub use fonts::{SystemFontFamily, list_system_fonts};
pub use forms_bookmarks::{
    BookmarkItem, FormFieldInfo, PreflightReport, burst_pdf, fill_form_fields, insert_blank_page,
    insert_image_on_page, list_bookmarks, list_form_fields, preflight_audit,
    read_image_preview_png,
};
pub use inspect::{
    PageInfo, PdfMetadata, SearchHit, extract_text, inspect_pdf, requires_password, search_text,
    unlock_pdf,
};
pub use organize::{
    PageTransform, insert_file_pages_after, merge_pdfs, parse_page_ranges, reorder_and_transform,
    rotate_pages, split_pdf,
};
pub use pro_tools::{
    CompareReport, CropMargins, HeaderFooterConfig, NormPoint, PdfSummary, TemplateKind,
    add_freehand_ink, add_header_footer_bates, add_sticky_note, compare_pdfs, create_template_pdf,
    crop_pages, sanitize_metadata, summarize_pdf, update_metadata,
};
pub use protect::protect_pdf;
pub use redact::add_redact_rect;
pub use render::{
    ImageExportFormat, PdfRenderCache, RenderCacheStats, RenderedPage, export_pages_to_images,
    render_page_png, render_page_png_from_bytes,
};
pub use sign::{
    NormalizedRect, SignatureCertInfo, SignatureInfo, inspect_signatures, stamp_signature_png,
    stamp_signature_png_pages,
};
