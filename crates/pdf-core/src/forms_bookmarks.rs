use crate::page::{begin_overlay, displayed_size, on_states, standalone_page, winansi};
use crate::{NormalizedRect, PdfError, Result, split_pdf};
use flate2::{Compression, write::ZlibEncoder};
use image::{ColorType, codecs::jpeg::JpegEncoder};
use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream,
    content::{Content, Operation},
    dictionary,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub title: String,
    pub page_number: Option<u32>,
    pub depth: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormFieldInfo {
    pub name: String,
    pub field_type: String,
    pub value: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s).trim().to_string();
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s).trim().to_string();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim().to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| b as char)
            .collect::<String>()
            .trim()
            .to_string(),
    }
}

fn resolve_obj<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Object> {
    match obj {
        Object::Reference(id) => doc.get_object(*id).ok(),
        other => Some(other),
    }
}

fn resolve_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Dictionary> {
    resolve_obj(doc, obj).and_then(|o| o.as_dict().ok())
}

fn resolve_array<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Vec<Object>> {
    resolve_obj(doc, obj).and_then(|o| o.as_array().ok())
}

fn catalog_dict(doc: &Document) -> Option<&Dictionary> {
    let root_id = doc.trailer.get(b"Root").ok()?.as_reference().ok()?;
    doc.get_object(root_id).ok()?.as_dict().ok()
}

fn num_from_obj(o: &Object) -> Option<f32> {
    match o {
        Object::Real(f) => Some(*f as f32),
        Object::Integer(i) => Some(*i as f32),
        _ => None,
    }
}

fn page_box(doc: &Document, page_id: ObjectId) -> [f32; 4] {
    let mut current = Some(page_id);
    for _ in 0..16 {
        let Some(id) = current else { break };
        let Ok(Object::Dictionary(dict)) = doc.get_object(id) else {
            break;
        };
        if let Ok(mb) = dict.get(b"MediaBox")
            && let Some(arr) = resolve_array(doc, mb)
            && arr.len() == 4
        {
            let nums: Vec<f32> = arr.iter().filter_map(num_from_obj).collect();
            if nums.len() == 4 {
                return [nums[0], nums[1], nums[2], nums[3]];
            }
        }
        current = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    [0.0, 0.0, 595.0, 842.0]
}

fn collect_named_dests(doc: &Document) -> HashMap<String, Object> {
    let mut map = HashMap::new();
    let Some(cat) = catalog_dict(doc) else {
        return map;
    };

    // Legacy /Dests dictionary on Catalog
    if let Ok(dests_obj) = cat.get(b"Dests")
        && let Some(dests_dict) = resolve_dict(doc, dests_obj)
    {
        for (k, v) in dests_dict.iter() {
            map.insert(String::from_utf8_lossy(k).to_string(), v.clone());
        }
    }

    // PDF 1.2+ /Names -> /Dests name tree
    if let Ok(names_obj) = cat.get(b"Names")
        && let Some(names_dict) = resolve_dict(doc, names_obj)
        && let Ok(dests_tree_obj) = names_dict.get(b"Dests")
    {
        let mut visited = HashSet::new();
        walk_name_tree(doc, dests_tree_obj, &mut visited, &mut map, 0);
    }

    map
}

fn walk_name_tree(
    doc: &Document,
    node_obj: &Object,
    visited: &mut HashSet<ObjectId>,
    out: &mut HashMap<String, Object>,
    depth: u32,
) {
    if depth > 32 {
        return;
    }
    if let Object::Reference(id) = node_obj
        && !visited.insert(*id)
    {
        return;
    }
    let Some(dict) = resolve_dict(doc, node_obj) else {
        return;
    };
    if let Ok(names_obj) = dict.get(b"Names")
        && let Some(arr) = resolve_array(doc, names_obj)
    {
        for pair in arr.as_chunks::<2>().0 {
            let key = match &pair[0] {
                Object::String(b, _) => decode_pdf_string(b),
                Object::Name(n) => String::from_utf8_lossy(n).to_string(),
                _ => continue,
            };
            out.insert(key, pair[1].clone());
        }
    }
    if let Ok(kids_obj) = dict.get(b"Kids")
        && let Some(kids) = resolve_array(doc, kids_obj)
    {
        for kid in kids {
            walk_name_tree(doc, kid, visited, out, depth + 1);
        }
    }
}

fn resolve_dest_page(
    doc: &Document,
    dest_obj: &Object,
    page_lookup: &HashMap<ObjectId, u32>,
    named_dests: &HashMap<String, Object>,
    total_pages: u32,
) -> Option<u32> {
    let resolved = resolve_obj(doc, dest_obj)?;
    match resolved {
        Object::Array(arr) => {
            let first = arr.first()?;
            match first {
                Object::Reference(pid) => page_lookup.get(pid).copied(),
                Object::Integer(idx) if *idx >= 0 && (*idx as u32) < total_pages => {
                    Some((*idx as u32) + 1)
                }
                _ => None,
            }
        }
        Object::Dictionary(d) => {
            let inner = d.get(b"D").ok()?;
            resolve_dest_page(doc, inner, page_lookup, named_dests, total_pages)
        }
        Object::String(bytes, _) => {
            let key = decode_pdf_string(bytes);
            let target = named_dests.get(&key)?;
            resolve_dest_page(doc, target, page_lookup, named_dests, total_pages)
        }
        Object::Name(name) => {
            let key = String::from_utf8_lossy(name).to_string();
            let target = named_dests.get(&key)?;
            resolve_dest_page(doc, target, page_lookup, named_dests, total_pages)
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_outline_node(
    doc: &Document,
    first_id: ObjectId,
    depth: u32,
    page_lookup: &HashMap<ObjectId, u32>,
    named_dests: &HashMap<String, Object>,
    total_pages: u32,
    visited: &mut HashSet<ObjectId>,
    items: &mut Vec<BookmarkItem>,
) {
    if depth > 32 || items.len() >= 10_000 {
        return;
    }
    let mut current = Some(first_id);
    while let Some(node_id) = current {
        if !visited.insert(node_id) || items.len() >= 10_000 {
            break;
        }
        let Ok(Object::Dictionary(dict)) = doc.get_object(node_id) else {
            break;
        };

        let title = dict
            .get(b"Title")
            .ok()
            .and_then(|o| resolve_obj(doc, o))
            .and_then(|o| match o {
                Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
                _ => None,
            })
            .unwrap_or_else(|| "(Untitled)".to_string());

        let page_number = dict
            .get(b"Dest")
            .ok()
            .and_then(|d| resolve_dest_page(doc, d, page_lookup, named_dests, total_pages))
            .or_else(|| {
                let action = dict.get(b"A").ok().and_then(|a| resolve_dict(doc, a))?;
                let d_obj = action.get(b"D").ok()?;
                resolve_dest_page(doc, d_obj, page_lookup, named_dests, total_pages)
            });

        items.push(BookmarkItem {
            title,
            page_number,
            depth,
        });

        if let Ok(child_ref) = dict.get(b"First").and_then(Object::as_reference) {
            walk_outline_node(
                doc,
                child_ref,
                depth + 1,
                page_lookup,
                named_dests,
                total_pages,
                visited,
                items,
            );
        }

        current = dict.get(b"Next").ok().and_then(|n| n.as_reference().ok());
    }
}

/// List all bookmarks / outline items from a PDF's `/Outlines` tree with cycle protection.
pub fn list_bookmarks(path: &Path) -> Result<Vec<BookmarkItem>> {
    let doc = Document::load(path)?;
    let pages = doc.get_pages();
    let total_pages = pages.len() as u32;
    let page_lookup: HashMap<ObjectId, u32> =
        pages.into_iter().map(|(num, id)| (id, num)).collect();

    let Some(cat) = catalog_dict(&doc) else {
        return Ok(Vec::new());
    };
    let Ok(outlines_obj) = cat.get(b"Outlines") else {
        return Ok(Vec::new());
    };
    let Some(outlines_dict) = resolve_dict(&doc, outlines_obj) else {
        return Ok(Vec::new());
    };
    let Ok(first_id) = outlines_dict.get(b"First").and_then(Object::as_reference) else {
        return Ok(Vec::new());
    };

    let named_dests = collect_named_dests(&doc);
    let mut visited = HashSet::new();
    let mut items = Vec::new();
    walk_outline_node(
        &doc,
        first_id,
        0,
        &page_lookup,
        &named_dests,
        total_pages,
        &mut visited,
        &mut items,
    );
    Ok(items)
}

#[derive(Debug, Clone)]
struct DiscoveredField {
    object_id: Option<ObjectId>,
    widget_kid_ids: Vec<ObjectId>,
    full_name: String,
    partial_name: String,
    raw_ft: String,
    ff: i64,
    field_type: String,
    value: String,
    read_only: bool,
}

fn field_type_label(raw_ft: &str) -> String {
    match raw_ft {
        "Tx" => "text".to_string(),
        "Btn" => "button".to_string(),
        "Ch" => "choice".to_string(),
        "Sig" => "signature".to_string(),
        "" => "unknown".to_string(),
        other => other.to_lowercase(),
    }
}

fn read_field_value(doc: &Document, dict: &Dictionary) -> String {
    let Ok(val_obj) = dict.get(b"V") else {
        return String::new();
    };
    let Some(resolved) = resolve_obj(doc, val_obj) else {
        return String::new();
    };
    match resolved {
        Object::String(bytes, _) => decode_pdf_string(bytes),
        Object::Name(name) => String::from_utf8_lossy(name).to_string(),
        Object::Array(arr) => arr
            .iter()
            .filter_map(|item| match resolve_obj(doc, item)? {
                Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
                Object::Name(name) => Some(String::from_utf8_lossy(name).to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_form_field(
    doc: &Document,
    field_obj: &Object,
    parent_name: &str,
    inherited_ft: &str,
    inherited_ff: i64,
    depth: u32,
    visited: &mut HashSet<ObjectId>,
    out: &mut Vec<DiscoveredField>,
) {
    if depth > 32 || out.len() >= 10_000 {
        return;
    }
    let obj_id = field_obj.as_reference().ok();
    if let Some(id) = obj_id
        && !visited.insert(id)
    {
        return;
    }
    let Some(dict) = resolve_dict(doc, field_obj) else {
        return;
    };

    let partial = dict
        .get(b"T")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| match o {
            Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
            _ => None,
        })
        .unwrap_or_default();

    let full_name = if parent_name.is_empty() {
        partial.clone()
    } else if partial.is_empty() {
        parent_name.to_string()
    } else {
        format!("{parent_name}.{partial}")
    };

    let raw_ft = dict
        .get(b"FT")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).to_string())
        .unwrap_or_else(|| inherited_ft.to_string());

    let ff = dict
        .get(b"Ff")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(inherited_ff);

    let kids = dict.get(b"Kids").ok().and_then(|k| resolve_array(doc, k));

    if let Some(kid_arr) = kids {
        let has_named_subfields = kid_arr
            .iter()
            .any(|k| resolve_dict(doc, k).is_some_and(|kd| kd.has(b"T") || kd.has(b"Kids")));
        if has_named_subfields {
            for kid in kid_arr {
                walk_form_field(doc, kid, &full_name, &raw_ft, ff, depth + 1, visited, out);
            }
            return;
        }
    }

    if full_name.is_empty() && raw_ft.is_empty() {
        return;
    }

    let widget_kid_ids: Vec<ObjectId> = kids
        .map(|arr| arr.iter().filter_map(|k| k.as_reference().ok()).collect())
        .unwrap_or_default();

    let value = read_field_value(doc, dict);
    let read_only = (ff & 1) != 0;

    out.push(DiscoveredField {
        object_id: obj_id,
        widget_kid_ids,
        full_name,
        partial_name: partial,
        field_type: field_type_label(&raw_ft),
        raw_ft,
        ff,
        value,
        read_only,
    });
}

fn discover_form_fields(doc: &Document) -> Vec<DiscoveredField> {
    let Some(cat) = catalog_dict(doc) else {
        return Vec::new();
    };
    let Ok(acro_obj) = cat.get(b"AcroForm") else {
        return Vec::new();
    };
    let Some(acro_dict) = resolve_dict(doc, acro_obj) else {
        return Vec::new();
    };
    let Ok(fields_obj) = acro_dict.get(b"Fields") else {
        return Vec::new();
    };
    let Some(fields_arr) = resolve_array(doc, fields_obj) else {
        return Vec::new();
    };

    let mut visited = HashSet::new();
    let mut out = Vec::new();
    for field_obj in fields_arr {
        walk_form_field(doc, field_obj, "", "", 0, 0, &mut visited, &mut out);
    }
    out
}

/// List all interactive `/AcroForm` fields in a PDF.
pub fn list_form_fields(path: &Path) -> Result<Vec<FormFieldInfo>> {
    let doc = Document::load(path)?;
    let discovered = discover_form_fields(&doc);
    Ok(discovered
        .into_iter()
        .map(|f| FormFieldInfo {
            name: f.full_name,
            field_type: f.field_type,
            value: f.value,
            read_only: f.read_only,
        })
        .collect())
}

fn parse_da_font_size(da: &str) -> Option<f32> {
    let tokens: Vec<&str> = da.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[1] == "Tf"
            && let Ok(sz) = pair[0].parse::<f32>()
        {
            return Some(sz);
        }
    }
    None
}

fn wrap_field_lines(text: &str, max_width: f32, font_size: f32) -> Vec<String> {
    let approx_char_w = (font_size * 0.52).max(1.0);
    let max_chars = (max_width / approx_char_w).floor().max(1.0) as usize;
    let mut out = Vec::new();
    for para in text.replace('\r', "").split('\n') {
        if para.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in para.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                out.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn build_text_field_appearance(
    doc: &mut Document,
    widget_w: f32,
    widget_h: f32,
    value: &str,
    da_size: Option<f32>,
    multiline: bool,
) -> Result<ObjectId> {
    let font_size = match da_size {
        Some(sz) if sz > 0.5 => sz.clamp(5.0, 24.0),
        _ if multiline => (widget_h * 0.5).clamp(6.0, 10.0),
        _ => (widget_h * 0.62).clamp(7.0, 12.0),
    };
    let font_dict = dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    };
    let font_id = doc.add_object(font_dict);
    let resources = dictionary! {
        "Font" => dictionary! { "Helv" => font_id },
    };

    let mut ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "re",
            vec![0.into(), 0.into(), widget_w.into(), widget_h.into()],
        ),
        Operation::new("W", vec![]),
        Operation::new("n", vec![]),
        Operation::new("BT", vec![]),
        Operation::new("rg", vec![0.08.into(), 0.08.into(), 0.1.into()]),
        Operation::new("Tf", vec![Object::Name(b"Helv".to_vec()), font_size.into()]),
    ];

    if multiline {
        let leading = font_size * 1.22;
        let lines = wrap_field_lines(value, (widget_w - 4.0).max(10.0), font_size);
        let start_y = (widget_h - font_size - 2.0).max(2.0);
        ops.push(Operation::new("TL", vec![leading.into()]));
        ops.push(Operation::new("Td", vec![2.0.into(), start_y.into()]));
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                ops.push(Operation::new("T*", vec![]));
            }
            ops.push(Operation::new("Tj", vec![winansi(line)]));
        }
    } else {
        let clean = value.replace(['\r', '\n'], " ");
        let y = ((widget_h - font_size * 0.72) * 0.5).max(1.5);
        ops.push(Operation::new("Td", vec![2.0.into(), y.into()]));
        ops.push(Operation::new("Tj", vec![winansi(clean)]));
    }

    ops.push(Operation::new("ET", vec![]));
    ops.push(Operation::new("Q", vec![]));

    let encoded = Content { operations: ops }.encode()?;
    let stream_dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "FormType" => 1,
        "BBox" => vec![0.into(), 0.into(), widget_w.into(), widget_h.into()],
        "Resources" => resources,
    };
    Ok(doc.add_object(Stream::new(stream_dict, encoded)))
}

fn widget_rect_dims(doc: &Document, id: ObjectId) -> Option<(f32, f32)> {
    let dict = doc.get_dictionary(id).ok()?;
    let arr = dict.get(b"Rect").ok().and_then(|o| resolve_array(doc, o))?;
    if arr.len() != 4 {
        return None;
    }
    let nums: Vec<f32> = arr
        .iter()
        .filter_map(|o| resolve_obj(doc, o).and_then(num_from_obj))
        .collect();
    if nums.len() != 4 {
        return None;
    }
    let w = (nums[2] - nums[0]).abs();
    let h = (nums[3] - nums[1]).abs();
    (w >= 2.0 && h >= 2.0).then_some((w, h))
}

/// Fill matching `/AcroForm` fields (text, choice, button) and set `/NeedAppearances true`
/// so PDF viewers render updated field values cleanly. Returns the count of updated fields.
pub fn fill_form_fields(
    input: &Path,
    values: &HashMap<String, String>,
    output: &Path,
) -> Result<usize> {
    let mut doc = Document::load(input)?;
    let discovered = discover_form_fields(&doc);
    let mut updated = 0usize;

    for field in &discovered {
        if field.read_only {
            continue;
        }
        let Some(new_val) = values
            .get(&field.full_name)
            .or_else(|| values.get(&field.partial_name))
        else {
            continue;
        };

        let Some(field_id) = field.object_id else {
            continue;
        };

        if field.raw_ft == "Btn" {
            let wanted = new_val.trim().trim_start_matches('/');
            // Every widget names its own "on" state (`Yes`, `On`, `1`, `Si`...).
            let widgets: Vec<(ObjectId, Vec<Vec<u8>>)> = std::iter::once(&field_id)
                .chain(&field.widget_kid_ids)
                .filter_map(|id| Some((*id, on_states(&doc, doc.get_dictionary(*id).ok()?))))
                .collect();
            let mut states = widgets.iter().flat_map(|(_, states)| states);
            let lower = wanted.to_lowercase();
            let named = states
                .clone()
                .find(|s| String::from_utf8_lossy(s).to_lowercase() == lower);
            let state_name = match (named, lower.as_str()) {
                (Some(state), _) => state.clone(),
                (None, "false" | "no" | "off" | "0" | "") => b"Off".to_vec(),
                (None, "true" | "yes" | "on" | "1" | "checked") => {
                    states.next().cloned().unwrap_or_else(|| b"Yes".to_vec())
                }
                (None, _) => wanted.as_bytes().to_vec(),
            };

            if let Ok(dict) = doc.get_object_mut(field_id).and_then(Object::as_dict_mut) {
                dict.set("V", Object::Name(state_name.clone()));
                updated += 1;
            }
            for (id, states) in widgets {
                if id == field_id && !field.widget_kid_ids.is_empty() {
                    continue;
                }
                let on = states.is_empty() || states.contains(&state_name);
                let shown = if on {
                    state_name.clone()
                } else {
                    b"Off".to_vec()
                };
                if let Ok(dict) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
                    dict.set("AS", Object::Name(shown));
                }
            }
        } else {
            let field_da = doc
                .get_dictionary(field_id)
                .ok()
                .and_then(|d| d.get(b"DA").ok())
                .and_then(|o| resolve_obj(&doc, o))
                .and_then(|o| match o {
                    Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
                    _ => None,
                });
            let multiline = (field.ff & (1 << 12)) != 0;
            let synthesize_ap = matches!(field.raw_ft.as_str(), "Tx" | "Ch") && !new_val.is_empty();

            if let Ok(dict) = doc.get_object_mut(field_id).and_then(Object::as_dict_mut) {
                dict.set("V", lopdf::text_string(new_val));
                dict.remove(b"AP");
                updated += 1;
            }
            for &kid_id in &field.widget_kid_ids {
                if let Ok(kdict) = doc.get_object_mut(kid_id).and_then(Object::as_dict_mut) {
                    kdict.remove(b"AP");
                }
            }

            if synthesize_ap {
                let mut widget_ids: Vec<ObjectId> = Vec::new();
                if widget_rect_dims(&doc, field_id).is_some() {
                    widget_ids.push(field_id);
                }
                for &kid_id in &field.widget_kid_ids {
                    if !widget_ids.contains(&kid_id) && widget_rect_dims(&doc, kid_id).is_some() {
                        widget_ids.push(kid_id);
                    }
                }
                for wid in widget_ids {
                    let Some((w, h)) = widget_rect_dims(&doc, wid) else {
                        continue;
                    };
                    let da_size = doc
                        .get_dictionary(wid)
                        .ok()
                        .and_then(|d| d.get(b"DA").ok())
                        .and_then(|o| resolve_obj(&doc, o))
                        .and_then(|o| match o {
                            Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
                            _ => None,
                        })
                        .or_else(|| field_da.clone())
                        .and_then(|da| parse_da_font_size(&da));
                    if let Ok(ap_id) =
                        build_text_field_appearance(&mut doc, w, h, new_val, da_size, multiline)
                        && let Ok(wdict) = doc.get_object_mut(wid).and_then(Object::as_dict_mut)
                    {
                        wdict.set("AP", Object::Dictionary(dictionary! { "N" => ap_id }));
                    }
                }
            }
        }
    }

    // Set /NeedAppearances true on /AcroForm so viewers refresh visual field appearances
    if let Ok(root_id) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
        let acro_ref = doc
            .get_object(root_id)
            .ok()
            .and_then(|o| o.as_dict().ok())
            .and_then(|cat| cat.get(b"AcroForm").ok())
            .and_then(|o| o.as_reference().ok());

        if let Some(acro_id) = acro_ref {
            if let Ok(acro_dict) = doc.get_object_mut(acro_id).and_then(Object::as_dict_mut) {
                acro_dict.set("NeedAppearances", Object::Boolean(true));
            }
        } else if let Ok(cat_dict) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut)
            && let Ok(acro_dict) = cat_dict.get_mut(b"AcroForm").and_then(Object::as_dict_mut)
        {
            acro_dict.set("NeedAppearances", Object::Boolean(true));
        }
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(updated)
}

fn font_descriptor_has_program(doc: &Document, desc_obj: &Object) -> bool {
    let Some(desc) = resolve_dict(doc, desc_obj) else {
        return false;
    };
    desc.has(b"FontFile") || desc.has(b"FontFile2") || desc.has(b"FontFile3")
}

fn is_font_embedded(doc: &Document, font_dict: &Dictionary) -> bool {
    let subtype = font_dict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .unwrap_or(b"");

    if subtype == b"Type3" {
        return true;
    }

    if let Ok(fd) = font_dict.get(b"FontDescriptor")
        && font_descriptor_has_program(doc, fd)
    {
        return true;
    }

    if subtype == b"Type0"
        && let Ok(desc_fonts) = font_dict.get(b"DescendantFonts")
        && let Some(arr) = resolve_array(doc, desc_fonts)
    {
        for df in arr {
            if let Some(df_dict) = resolve_dict(doc, df)
                && let Ok(fd) = df_dict.get(b"FontDescriptor")
                && font_descriptor_has_program(doc, fd)
            {
                return true;
            }
        }
    }

    false
}

fn mat_mul(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
    [
        m1[0] * m2[0] + m1[2] * m2[1],
        m1[1] * m2[0] + m1[3] * m2[1],
        m1[0] * m2[2] + m1[2] * m2[3],
        m1[1] * m2[2] + m1[3] * m2[3],
        m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
        m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
    ]
}

fn collect_image_draw_sizes_pt(doc: &Document, page_id: ObjectId) -> HashMap<String, (f32, f32)> {
    let mut drawn: HashMap<String, (f32, f32)> = HashMap::new();
    let content_bytes = doc.get_page_content(page_id);
    let Ok(content) = Content::decode(&content_bytes) else {
        return drawn;
    };

    let mut ctm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut stack: Vec<[f32; 6]> = Vec::new();
    for op in &content.operations {
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => {
                if let Some(prev) = stack.pop() {
                    ctm = prev;
                }
            }
            "cm" => {
                if op.operands.len() == 6 {
                    let vals: Vec<f32> = op.operands.iter().filter_map(num_from_obj).collect();
                    if vals.len() == 6 {
                        ctm = mat_mul(ctm, [vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]]);
                    }
                }
            }
            "Do" => {
                if let Some(Ok(name)) = op.operands.first().map(Object::as_name) {
                    let key = String::from_utf8_lossy(name).to_string();
                    let w_pt = ctm[0].hypot(ctm[1]).max(1.0);
                    let h_pt = ctm[2].hypot(ctm[3]).max(1.0);
                    drawn
                        .entry(key)
                        .and_modify(|(ew, eh)| {
                            *ew = ew.max(w_pt);
                            *eh = eh.max(h_pt);
                        })
                        .or_insert((w_pt, h_pt));
                }
            }
            _ => {}
        }
    }
    drawn
}

/// Run an Acrobat-style print & archival preflight audit checking font embedding, image resolution,
/// document metadata, encryption, and page size consistency, returning a 0-100 quality score.
pub fn preflight_audit(path: &Path) -> Result<PreflightReport> {
    let file_size_bytes = std::fs::metadata(path)?.len();
    let doc = Document::load(path)?;
    let pdf_version = doc.version.clone();
    let encrypted = doc.is_encrypted();
    let pages = doc.get_pages();
    let page_count = pages.len() as u32;

    let has_info = doc
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|o| resolve_dict(&doc, o))
        .is_some_and(|d| !d.is_empty());
    let has_xmp = catalog_dict(&doc).is_some_and(|cat| cat.has(b"Metadata"));
    let has_metadata = has_info || has_xmp;

    let mut seen_fonts: BTreeSet<String> = BTreeSet::new();
    let mut unembedded_set: BTreeSet<String> = BTreeSet::new();
    let mut image_count: usize = 0;
    let mut low_res_images: Vec<String> = Vec::new();
    let mut page_sizes: BTreeSet<(i32, i32)> = BTreeSet::new();

    for (page_num, page_id) in &pages {
        let mb = page_box(&doc, *page_id);
        let pw = (mb[2] - mb[0]).abs().round() as i32;
        let ph = (mb[3] - mb[1]).abs().round() as i32;
        page_sizes.insert((pw, ph));

        if let Ok(fonts) = doc.get_page_fonts(*page_id) {
            for (res_name, font_dict) in fonts {
                let base_font = font_dict
                    .get(b"BaseFont")
                    .ok()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).to_string())
                    .unwrap_or_else(|| String::from_utf8_lossy(&res_name).to_string());
                seen_fonts.insert(base_font.clone());
                if !is_font_embedded(&doc, font_dict) {
                    unembedded_set.insert(base_font);
                }
            }
        }

        let drawn_sizes = collect_image_draw_sizes_pt(&doc, *page_id);
        if let Ok((res_opt, res_ids)) = doc.get_page_resources(*page_id) {
            let mut res_dicts: Vec<&Dictionary> = Vec::new();
            if let Some(d) = res_opt {
                res_dicts.push(d);
            }
            for rid in res_ids {
                if let Ok(d) = doc.get_object(rid).and_then(Object::as_dict) {
                    res_dicts.push(d);
                }
            }
            for res_dict in res_dicts {
                let Ok(xobj_entry) = res_dict.get(b"XObject") else {
                    continue;
                };
                let Some(xdict) = resolve_dict(&doc, xobj_entry) else {
                    continue;
                };
                for (k, v) in xdict.iter() {
                    let Some(stream) = resolve_obj(&doc, v).and_then(|o| o.as_stream().ok()) else {
                        continue;
                    };
                    let is_img = stream
                        .dict
                        .get(b"Subtype")
                        .ok()
                        .and_then(|o| o.as_name().ok())
                        .is_some_and(|n| n == b"Image");
                    if !is_img {
                        continue;
                    }
                    image_count += 1;
                    let xname = String::from_utf8_lossy(k).to_string();
                    let px_w = stream
                        .dict
                        .get(b"Width")
                        .ok()
                        .and_then(|o| o.as_i64().ok())
                        .unwrap_or(0);
                    let px_h = stream
                        .dict
                        .get(b"Height")
                        .ok()
                        .and_then(|o| o.as_i64().ok())
                        .unwrap_or(0);

                    if let Some(&(w_pt, h_pt)) = drawn_sizes.get(&xname) {
                        let dpi_x = (px_w as f32) / (w_pt / 72.0).max(0.01);
                        let dpi_y = (px_h as f32) / (h_pt / 72.0).max(0.01);
                        let eff_dpi = dpi_x.min(dpi_y);
                        if eff_dpi < 150.0 {
                            low_res_images.push(format!(
                                "Page {page_num}: {xname} ({px_w}x{px_h} px, ~{:.0} DPI)",
                                eff_dpi
                            ));
                        }
                    } else if px_w < 300 || px_h < 300 {
                        low_res_images.push(format!("Page {page_num}: {xname} ({px_w}x{px_h} px)"));
                    }
                }
            }
        }
    }

    let unembedded_fonts: Vec<String> = unembedded_set.into_iter().collect();
    let mut issues: Vec<String> = Vec::new();
    let mut score: i32 = 100;

    if page_count == 0 {
        issues.push("Document has 0 pages.".to_string());
        score -= 50;
    }
    if encrypted {
        issues.push(
            "Document is encrypted; archival or automated print pipelines may reject it."
                .to_string(),
        );
        score -= 10;
    }
    if !has_metadata {
        issues.push("Missing document metadata (/Info dictionary or XMP /Metadata).".to_string());
        score -= 10;
    }
    if !unembedded_fonts.is_empty() {
        issues.push(format!(
            "{} unembedded font(s): {}",
            unembedded_fonts.len(),
            unembedded_fonts.join(", ")
        ));
        let penalty = (unembedded_fonts.len() as i32 * 5).min(25);
        score -= penalty;
    }
    if !low_res_images.is_empty() {
        issues.push(format!(
            "{} low-resolution image(s) below 150 DPI print threshold.",
            low_res_images.len()
        ));
        let penalty = (low_res_images.len() as i32 * 5).min(20);
        score -= penalty;
    }
    if page_sizes.len() > 1 {
        issues.push(format!(
            "Inconsistent page sizes across document ({} distinct dimensions).",
            page_sizes.len()
        ));
        score -= 5;
    }

    Ok(PreflightReport {
        pdf_version,
        page_count,
        file_size_bytes,
        encrypted,
        font_count: seen_fonts.len(),
        unembedded_fonts,
        image_count,
        low_res_images,
        has_metadata,
        issues,
        score: score.clamp(0, 100) as u8,
    })
}

/// Insert a clean A4 blank page after `after_page_1based` (or at the very beginning when `0`).
/// Returns the new total page count.
pub fn insert_blank_page(input: &Path, after_page_1based: u32, output: &Path) -> Result<u32> {
    let mut doc = Document::load(input)?;
    let source_pages = doc.get_pages();
    let total = source_pages.len() as u32;

    if after_page_1based > total {
        return Err(PdfError::PageOutOfRange {
            page: after_page_1based,
            total,
        });
    }

    let pages_root_id = doc.new_object_id();
    let mut new_kids: Vec<Object> = Vec::with_capacity((total + 1) as usize);

    let blank_content_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    let blank_resources_id = doc.add_object(dictionary! {});
    let blank_page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_root_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => blank_resources_id,
        "Contents" => blank_content_id,
    });

    if after_page_1based == 0 {
        new_kids.push(Object::Reference(blank_page_id));
    }

    for (page_num, orig_id) in source_pages {
        let mut dict = standalone_page(&doc, orig_id)?;
        dict.set("Parent", pages_root_id);
        let cloned_id = doc.add_object(Object::Dictionary(dict));
        new_kids.push(Object::Reference(cloned_id));

        if page_num == after_page_1based {
            new_kids.push(Object::Reference(blank_page_id));
        }
    }

    let new_count = new_kids.len() as u32;
    doc.objects.insert(
        pages_root_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => new_count as i64,
            "Kids" => new_kids,
        }),
    );

    let catalog_id = doc.trailer.get(b"Root")?.as_reference()?;
    if let Ok(cat) = doc.get_object_mut(catalog_id).and_then(Object::as_dict_mut) {
        cat.set("Pages", pages_root_id);
    }

    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(new_count)
}

/// Split a PDF into consecutive chunk files of `pages_per_chunk` pages each inside `output_dir`.
/// Returns the paths of all generated PDF chunks in order.
pub fn burst_pdf(input: &Path, pages_per_chunk: u32, output_dir: &Path) -> Result<Vec<PathBuf>> {
    if pages_per_chunk == 0 {
        return Err(PdfError::InvalidInput(
            "pages_per_chunk must be at least 1".into(),
        ));
    }

    let doc = Document::load(input)?;
    let total = doc.get_pages().len() as u32;
    if total == 0 {
        return Err(PdfError::InvalidInput("Input PDF has no pages".into()));
    }

    std::fs::create_dir_all(output_dir)?;
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "document".to_string());

    let mut outputs = Vec::new();
    let mut start = 1u32;
    let mut chunk_idx = 1u32;
    while start <= total {
        let end = (start + pages_per_chunk - 1).min(total);
        let spec = if start == end {
            format!("{start}")
        } else {
            format!("{start}-{end}")
        };
        let filename = if start == end {
            format!("{stem}_part_{chunk_idx:03}_p{start}.pdf")
        } else {
            format!("{stem}_part_{chunk_idx:03}_p{start}-{end}.pdf")
        };
        let out_path = output_dir.join(filename);
        split_pdf(input, &spec, &out_path)?;
        outputs.push(out_path);
        start = end + 1;
        chunk_idx += 1;
    }

    Ok(outputs)
}

fn zlib_compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

/// Insert any PNG, JPEG, or WebP image onto a PDF page at normalized top-left coordinates.
/// Automatically embeds an alpha `/SMask` soft-mask stream when the image contains transparent pixels.
pub fn insert_image_on_page(
    input: &Path,
    page_1based: u32,
    image_path: &Path,
    rect: NormalizedRect,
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

    let dyn_img = image::open(image_path)?;
    let rgba = dyn_img.to_rgba8();
    let img_w = rgba.width();
    let img_h = rgba.height();
    if img_w == 0 || img_h == 0 {
        return Err(PdfError::InvalidInput("Image has zero dimensions".into()));
    }

    let has_transparency = dyn_img.color().has_alpha() && rgba.pixels().any(|px| px[3] < 255);

    let img_id = if has_transparency {
        let mut rgb_raw = Vec::with_capacity((img_w * img_h * 3) as usize);
        let mut alpha_raw = Vec::with_capacity((img_w * img_h) as usize);
        for px in rgba.pixels() {
            rgb_raw.extend_from_slice(&[px[0], px[1], px[2]]);
            alpha_raw.push(px[3]);
        }
        let rgb_compressed = zlib_compress(&rgb_raw)?;
        let alpha_compressed = zlib_compress(&alpha_raw)?;

        let smask_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img_w as i64,
            "Height" => img_h as i64,
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 8,
            "Filter" => "FlateDecode",
        };
        let smask_id = doc.add_object(Stream::new(smask_dict, alpha_compressed));

        let img_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img_w as i64,
            "Height" => img_h as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "FlateDecode",
            "SMask" => smask_id,
        };
        doc.add_object(Stream::new(img_dict, rgb_compressed))
    } else {
        let rgb = dyn_img.to_rgb8();
        let mut jpeg_bytes = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut jpeg_bytes, 90);
        enc.encode(&rgb, img_w, img_h, ColorType::Rgb8.into())?;

        let img_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img_w as i64,
            "Height" => img_h as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        };
        doc.add_object(Stream::new(img_dict, jpeg_bytes))
    };

    let img_name = format!("PBImg{}", img_id.0);
    let mut resources = crate::edit_in_place::page_resources(&doc, page_id);
    let mut xobjects = match resources.get(b"XObject").ok() {
        Some(Object::Reference(r)) => doc
            .get_object(*r)
            .ok()
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default(),
        Some(Object::Dictionary(d)) => d.clone(),
        _ => Dictionary::new(),
    };
    xobjects.set(img_name.as_bytes(), Object::Reference(img_id));
    resources.set("XObject", Object::Dictionary(xobjects));
    if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        pd.set("Resources", Object::Dictionary(resources));
    }

    let (page_w, page_h) = displayed_size(&doc, page_id);

    let box_w = rect.width.clamp(0.005, 1.0) * page_w;
    let box_h = rect.height.clamp(0.005, 1.0) * page_h;
    let box_x = rect.x.clamp(0.0, 1.0) * page_w;
    let box_y = (page_h - rect.y.clamp(0.0, 1.0) * page_h - box_h).max(0.0);
    let scale = (box_w / img_w as f32).min(box_h / img_h as f32);
    let w_pt = (img_w as f32 * scale).max(1.0);
    let h_pt = (img_h as f32 * scale).max(1.0);
    let x_pt = box_x + (box_w - w_pt) * 0.5;
    let y_pt = box_y + (box_h - h_pt) * 0.5;

    let mut content = begin_overlay(&doc, page_id)?;
    content.operations.push(Operation::new(
        "cm",
        vec![
            w_pt.into(),
            0.into(),
            0.into(),
            h_pt.into(),
            x_pt.into(),
            y_pt.into(),
        ],
    ));
    content.operations.push(Operation::new(
        "Do",
        vec![Object::Name(img_name.into_bytes())],
    ));
    content.operations.push(Operation::new("Q", vec![]));

    doc.change_page_content(page_id, content.encode()?)?;
    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Decode an image file and encode a bounded PNG preview for live placement overlays.
pub fn read_image_preview_png(path: &Path, max_dim: u32) -> Result<(Vec<u8>, u32, u32)> {
    let img = image::open(path)?;
    let (orig_w, orig_h) = (img.width(), img.height());
    if orig_w == 0 || orig_h == 0 {
        return Err(PdfError::InvalidInput("Image has zero dimensions".into()));
    }
    let cap = max_dim.max(32);
    let preview = if orig_w > cap || orig_h > cap {
        img.thumbnail(cap, cap)
    } else {
        img
    };
    let mut png_bytes = Vec::new();
    preview.write_to(
        &mut std::io::Cursor::new(&mut png_bytes),
        image::ImageFormat::Png,
    )?;
    Ok((png_bytes, orig_w, orig_h))
}
