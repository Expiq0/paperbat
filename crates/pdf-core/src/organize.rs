use crate::page::standalone_page;
use crate::{PdfError, Result};
use lopdf::{Document, Object, ObjectId, dictionary};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static INSERT_TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempCleanup(Vec<PathBuf>);

impl Drop for TempCleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageTransform {
    /// 1-based page number from the source document
    pub source_page: u32,
    /// Additional rotation delta in degrees (multiple of 90: 0, 90, 180, 270)
    pub rotate_delta: i32,
}

/// Parse human page specifications like "1-3, 5, 8-10" into an ordered list of 1-based pages.
pub fn parse_page_ranges(spec: &str, total_pages: u32) -> Result<Vec<u32>> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(PdfError::InvalidInput("Page range cannot be empty".into()));
    }

    let mut result = Vec::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((start_s, end_s)) = token.split_once('-') {
            let start: u32 = start_s
                .trim()
                .parse()
                .map_err(|_| PdfError::InvalidInput(format!("Invalid page number: {start_s}")))?;
            let end: u32 = end_s
                .trim()
                .parse()
                .map_err(|_| PdfError::InvalidInput(format!("Invalid page number: {end_s}")))?;
            if start == 0 || end == 0 || start > total_pages || end > total_pages {
                return Err(PdfError::PageOutOfRange {
                    page: start.max(end),
                    total: total_pages,
                });
            }
            if start <= end {
                result.extend(start..=end);
            } else {
                result.extend((end..=start).rev());
            }
        } else {
            let page: u32 = token
                .parse()
                .map_err(|_| PdfError::InvalidInput(format!("Invalid page number: {token}")))?;
            if page == 0 || page > total_pages {
                return Err(PdfError::PageOutOfRange {
                    page,
                    total: total_pages,
                });
            }
            result.push(page);
        }
    }

    if result.is_empty() {
        return Err(PdfError::InvalidInput("No valid pages specified".into()));
    }
    Ok(result)
}

/// Merge multiple PDF files into a single PDF while renumbering all objects safely.
pub fn merge_pdfs(inputs: &[PathBuf], output: &Path) -> Result<u32> {
    if inputs.is_empty() {
        return Err(PdfError::InvalidInput(
            "Provide at least one PDF file to merge".into(),
        ));
    }

    let mut documents_pages: Vec<(ObjectId, Object)> = Vec::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged = Document::with_version("1.5");
    // Reserved first so that no object of the inputs can take these ids.
    let pages_id = merged.new_object_id();
    let catalog_id = merged.new_object_id();
    let mut max_id = merged.max_id + 1;

    for path in inputs {
        let mut doc = Document::load(path)?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for page_id in page_ids {
            let page = standalone_page(&doc, page_id)?;
            documents_pages.push((page_id, Object::Dictionary(page)));
        }
        documents_objects.extend(doc.objects);
    }

    // Insert all non-root objects first, skipping old Catalog / Pages nodes
    let mut kids = Vec::with_capacity(documents_pages.len());
    for (object_id, object) in documents_objects {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" | b"Pages" => {}
            b"Page" => {}
            _ => {
                merged.objects.insert(object_id, object);
            }
        }
    }

    for (page_id, mut page_obj) in documents_pages {
        if let Ok(dict) = page_obj.as_dict_mut() {
            dict.set("Parent", pages_id);
        }
        merged.objects.insert(page_id, page_obj);
        kids.push(Object::Reference(page_id));
    }

    let page_count = kids.len() as u32;
    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Count" => page_count as i64,
        "Kids" => kids,
    };
    merged
        .objects
        .insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_dict = dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    };
    merged
        .objects
        .insert(catalog_id, Object::Dictionary(catalog_dict));
    merged.trailer.set("Root", catalog_id);

    merged.max_id = merged.objects.keys().map(|(id, _)| *id).max().unwrap_or(1);
    merged.prune_objects();
    merged.renumber_objects();
    merged.compress();

    crate::save_doc_atomic(&mut merged, output)?;
    Ok(page_count)
}

/// Extract specific pages (preserving requested order) into a new PDF.
pub fn split_pdf(input: &Path, page_spec: &str, output: &Path) -> Result<u32> {
    let doc = Document::load(input)?;
    let total = doc.get_pages().len() as u32;
    let pages = parse_page_ranges(page_spec, total)?;
    let transforms: Vec<PageTransform> = pages
        .into_iter()
        .map(|p| PageTransform {
            source_page: p,
            rotate_delta: 0,
        })
        .collect();
    reorder_and_transform(input, &transforms, output)
}

/// Reorder, delete, duplicate, and rotate pages atomically in one save pass.
pub fn reorder_and_transform(
    input: &Path,
    transforms: &[PageTransform],
    output: &Path,
) -> Result<u32> {
    if transforms.is_empty() {
        return Err(PdfError::InvalidInput(
            "Output document must keep at least one page".into(),
        ));
    }

    let mut doc = Document::load(input)?;
    let source_pages = doc.get_pages();
    let total = source_pages.len() as u32;

    for t in transforms {
        if t.source_page == 0 || t.source_page > total {
            return Err(PdfError::PageOutOfRange {
                page: t.source_page,
                total,
            });
        }
        if t.rotate_delta % 90 != 0 {
            return Err(PdfError::InvalidInput(format!(
                "Rotation must be a multiple of 90 degrees, got {}",
                t.rotate_delta
            )));
        }
    }

    // Clone page dictionaries into fresh IDs so duplicates and different rotations work cleanly
    let pages_root_id = doc.new_object_id();
    let mut new_kids = Vec::with_capacity(transforms.len());

    for t in transforms {
        let orig_id = source_pages[&t.source_page];
        let mut dict = standalone_page(&doc, orig_id)?;

        let current_rot = dict
            .get(b"Rotate")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let new_rot = (current_rot + t.rotate_delta as i64).rem_euclid(360);
        if new_rot != 0 {
            dict.set("Rotate", Object::Integer(new_rot));
        } else {
            dict.remove(b"Rotate");
        }

        dict.set("Parent", pages_root_id);
        let new_page_id = doc.add_object(Object::Dictionary(dict));
        new_kids.push(Object::Reference(new_page_id));
    }

    let count = new_kids.len() as u32;
    let new_pages_dict = dictionary! {
        "Type" => "Pages",
        "Count" => count as i64,
        "Kids" => new_kids,
    };
    doc.objects
        .insert(pages_root_id, Object::Dictionary(new_pages_dict));

    let catalog_id = doc.trailer.get(b"Root")?.as_reference()?;
    if let Ok(catalog_dict) = doc.get_object_mut(catalog_id).and_then(|o| o.as_dict_mut()) {
        catalog_dict.set("Pages", pages_root_id);
    }

    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(count)
}

/// Insert all pages from a PDF, Word (.docx), or image (PNG/JPG/WebP/BMP) after the given
/// 1-based page number (`0` prepends before page 1; values `>= total` append at the end).
pub fn insert_file_pages_after(
    base_pdf: &Path,
    insert_path: &Path,
    after_page_1based: u32,
    output: &Path,
) -> Result<u32> {
    let mut cleanup = TempCleanup(Vec::new());
    let ext = insert_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let next_tmp = |label: &str| {
        let seq = INSERT_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("paperbat-{label}-{}-{seq}.pdf", std::process::id()))
    };

    let src_pdf: PathBuf = match ext.as_str() {
        "pdf" => insert_path.to_path_buf(),
        "docx" => {
            let tmp = next_tmp("insert-docx");
            cleanup.0.push(tmp.clone());
            crate::convert::docx_to_pdf(insert_path, &tmp)?;
            tmp
        }
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => {
            let tmp = next_tmp("insert-img");
            cleanup.0.push(tmp.clone());
            crate::convert::images_to_pdf(&[insert_path.to_path_buf()], &tmp)?;
            tmp
        }
        _ => {
            return Err(PdfError::InvalidInput(
                "Unsupported file type. Choose a PDF, Word (.docx), or image (PNG, JPG, WebP, BMP)."
                    .into(),
            ));
        }
    };

    let base_pages = Document::load(base_pdf)?.get_pages().len() as u32;
    let ins_pages = Document::load(&src_pdf)?.get_pages().len() as u32;
    if ins_pages == 0 {
        return Err(PdfError::InvalidInput(
            "Selected file contains no pages to insert.".into(),
        ));
    }

    let insert_after = after_page_1based.min(base_pages);
    if insert_after == base_pages {
        merge_pdfs(&[base_pdf.to_path_buf(), src_pdf], output)?;
    } else {
        let tmp_merged = next_tmp("insert-merged");
        cleanup.0.push(tmp_merged.clone());
        merge_pdfs(&[base_pdf.to_path_buf(), src_pdf], &tmp_merged)?;

        let mut transforms = Vec::with_capacity((base_pages + ins_pages) as usize);
        for p in 1..=insert_after {
            transforms.push(PageTransform {
                source_page: p,
                rotate_delta: 0,
            });
        }
        for p in (base_pages + 1)..=(base_pages + ins_pages) {
            transforms.push(PageTransform {
                source_page: p,
                rotate_delta: 0,
            });
        }
        for p in (insert_after + 1)..=base_pages {
            transforms.push(PageTransform {
                source_page: p,
                rotate_delta: 0,
            });
        }
        reorder_and_transform(&tmp_merged, &transforms, output)?;
    }

    Ok(ins_pages)
}

pub fn rotate_pages(
    input: &Path,
    pages: Option<&[u32]>,
    degrees: i32,
    output: &Path,
) -> Result<u32> {
    if degrees % 90 != 0 {
        return Err(PdfError::InvalidInput(
            "Rotation degrees must be a multiple of 90".into(),
        ));
    }
    let doc = Document::load(input)?;
    let total = doc.get_pages().len() as u32;
    let target_set: Option<std::collections::HashSet<u32>> = pages
        .filter(|p| !p.is_empty())
        .map(|p| p.iter().copied().collect());

    let transforms: Vec<PageTransform> = (1..=total)
        .map(|p| {
            let apply = target_set.as_ref().is_none_or(|s| s.contains(&p));
            PageTransform {
                source_page: p,
                rotate_delta: if apply { degrees } else { 0 },
            }
        })
        .collect();
    reorder_and_transform(input, &transforms, output)
}
