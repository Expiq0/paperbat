use crate::{PdfError, Result};
use lopdf::{Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageInfo {
    pub page_number: u32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

fn read_info_string(doc: &Document, info_dict: &lopdf::Dictionary, key: &[u8]) -> Option<String> {
    let obj = info_dict.get(key).ok()?;
    let resolved = match obj {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    match resolved {
        Object::String(bytes, _) => {
            if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
                let u16s: Vec<u16> = bytes[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                Some(String::from_utf16_lossy(&u16s).trim().to_string())
            } else {
                let s = String::from_utf8_lossy(bytes).trim().to_string();
                if s.is_empty() { None } else { Some(s) }
            }
        }
        _ => None,
    }
}

fn extract_media_box(doc: &Document, page_id: ObjectId) -> (f32, f32) {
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
                    return ((nums[2] - nums[0]).abs(), (nums[3] - nums[1]).abs());
                }
            }
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    (595.0, 842.0) // A4 fallback in points
}

fn extract_rotation(doc: &Document, page_id: ObjectId) -> i64 {
    let Ok(Object::Dictionary(dict)) = doc.get_object(page_id) else {
        return 0;
    };
    dict.get(b"Rotate")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .map(|r| r.rem_euclid(360))
        .unwrap_or(0)
}

pub fn inspect_pdf(path: &Path) -> Result<PdfMetadata> {
    let meta = std::fs::metadata(path)?;
    let doc = Document::load(path)?;
    let encrypted = doc.is_encrypted();

    let (title, author, subject, creator) = doc
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|o| o.as_reference().ok())
        .and_then(|id| doc.get_object(id).ok())
        .and_then(|o| o.as_dict().ok())
        .map(|dict| {
            (
                read_info_string(&doc, dict, b"Title"),
                read_info_string(&doc, dict, b"Author"),
                read_info_string(&doc, dict, b"Subject"),
                read_info_string(&doc, dict, b"Creator"),
            )
        })
        .unwrap_or((None, None, None, None));

    let page_map = doc.get_pages();
    let mut pages = Vec::with_capacity(page_map.len());
    for (page_num, page_id) in page_map {
        let (w, h) = extract_media_box(&doc, page_id);
        let rot = extract_rotation(&doc, page_id);
        let (eff_w, eff_h) = if rot == 90 || rot == 270 {
            (h, w)
        } else {
            (w, h)
        };
        pages.push(PageInfo {
            page_number: page_num,
            width_pt: eff_w,
            height_pt: eff_h,
            rotation: rot,
        });
    }

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "document.pdf".to_string());

    Ok(PdfMetadata {
        file_name,
        file_path: path.to_string_lossy().to_string(),
        file_size_bytes: meta.len(),
        pdf_version: doc.version.clone(),
        page_count: pages.len() as u32,
        encrypted,
        title,
        author,
        subject,
        creator,
        pages,
    })
}

pub fn extract_text(path: &Path, pages: Option<&[u32]>) -> Result<String> {
    let doc = Document::load(path)?;
    let total = doc.get_pages().len() as u32;
    let selected: Vec<u32> = match pages {
        Some(list) if !list.is_empty() => {
            for &p in list {
                if p == 0 || p > total {
                    return Err(PdfError::PageOutOfRange { page: p, total });
                }
            }
            list.to_vec()
        }
        _ => (1..=total).collect(),
    };
    let text = doc.extract_text(&selected)?;
    Ok(text)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub page_number: u32,
    pub snippet: String,
    pub match_count: usize,
}

pub fn search_text(path: &Path, query: &str) -> Result<Vec<SearchHit>> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let doc = Document::load(path)?;
    let total = doc.get_pages().len() as u32;
    let mut hits = Vec::new();
    for p in 1..=total {
        let Ok(page_text) = doc.extract_text(&[p]) else {
            continue;
        };
        let lower = page_text.to_lowercase();
        let count = lower.matches(&q).count();
        if count > 0 {
            let pos = lower.find(&q).unwrap_or(0);
            let start = page_text.floor_char_boundary(pos.saturating_sub(45));
            let end = page_text.ceil_char_boundary((pos + q.len() + 65).min(page_text.len()));
            let snippet = page_text[start..end].replace(['\r', '\n'], " ");
            hits.push(SearchHit {
                page_number: p,
                snippet,
                match_count: count,
            });
        }
    }
    Ok(hits)
}

pub fn unlock_pdf(input: &Path, password: &str, output: &Path) -> Result<()> {
    let mut doc = Document::load_with_password(input, password)?;
    if doc.is_encrypted() {
        doc.decrypt(password)?;
    }
    doc.encryption_state = None;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}
