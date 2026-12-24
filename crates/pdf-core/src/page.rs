//! Helpers shared by every operation that copies pages or draws on top of them.

use crate::Result;
use crate::edit_in_place::{encode_winansi_bytes, page_rotation, page_visible_box, resolve_obj};
use lopdf::{
    Dictionary, Document, Object, ObjectId, StringFormat,
    content::{Content, Operation},
};

/// Attributes a page may inherit from its ancestors in the page tree.
const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Copy of a page dictionary with its inherited attributes written into it, so that it can be
/// moved under a different parent.
pub(crate) fn standalone_page(doc: &Document, page_id: ObjectId) -> Result<Dictionary> {
    let mut page = doc.get_dictionary(page_id)?.clone();
    for key in INHERITABLE {
        let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
        for _ in 0..64 {
            if page.has(key) {
                break;
            }
            let Some(Ok(node)) = parent.map(|id| doc.get_dictionary(id)) else {
                break;
            };
            if let Ok(value) = node.get(key) {
                page.set(key, value.clone());
            }
            parent = node.get(b"Parent").and_then(Object::as_reference).ok();
        }
    }
    Ok(page)
}

/// String operand for text shown with a `WinAnsiEncoding` font (accents included).
pub(crate) fn winansi(text: impl AsRef<str>) -> Object {
    Object::String(encode_winansi_bytes(text.as_ref()), StringFormat::Literal)
}

/// Size of the page as displayed: cropped and rotated.
pub(crate) fn displayed_size(doc: &Document, page_id: ObjectId) -> (f32, f32) {
    let b = page_visible_box(doc, page_id);
    let (w, h) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
    match page_rotation(doc, page_id) {
        90 | 270 => (h, w),
        _ => (w, h),
    }
}

/// Matrix from displayed page space (origin at the visible bottom-left corner, y up) to PDF user
/// space.
pub(crate) fn displayed_to_user(doc: &Document, page_id: ObjectId) -> [f32; 6] {
    let b = page_visible_box(doc, page_id);
    match page_rotation(doc, page_id) {
        90 => [0.0, 1.0, -1.0, 0.0, b[2], b[1]],
        180 => [-1.0, 0.0, 0.0, -1.0, b[2], b[3]],
        270 => [0.0, -1.0, 1.0, 0.0, b[0], b[3]],
        _ => [1.0, 0.0, 0.0, 1.0, b[0], b[1]],
    }
}

/// Page content ready to be drawn on: the original is isolated, a `q` is open and coordinates
/// are in displayed page space. The caller appends its operations and one closing `Q`.
pub(crate) fn begin_overlay(doc: &Document, page_id: ObjectId) -> Result<Content<Vec<Operation>>> {
    let original = doc.get_and_decode_page_content(page_id)?.operations;
    let mut operations = Vec::with_capacity(original.len() + 8);
    operations.push(Operation::new("q", vec![]));
    let mut depth = 0usize;
    for op in original {
        match op.operator.as_str() {
            "q" => depth += 1,
            // Unbalanced `Q`: it would close the isolating `q`.
            "Q" if depth == 0 => continue,
            "Q" => depth -= 1,
            _ => {}
        }
        operations.push(op);
    }
    operations.extend((0..=depth).map(|_| Operation::new("Q", vec![])));
    operations.push(Operation::new("q", vec![]));
    let matrix = displayed_to_user(doc, page_id);
    operations.push(Operation::new(
        "cm",
        matrix.iter().map(|v| (*v).into()).collect(),
    ));
    Ok(Content { operations })
}

/// Names of the appearance states of a widget other than `Off`.
pub(crate) fn on_states(doc: &Document, widget: &Dictionary) -> Vec<Vec<u8>> {
    let dict = |d: &Dictionary, key: &[u8]| {
        d.get(key)
            .ok()
            .and_then(|o| resolve_obj(doc, o))
            .and_then(|o| o.as_dict().ok())
            .cloned()
    };
    dict(widget, b"AP")
        .and_then(|ap| dict(&ap, b"N"))
        .map(|normal| {
            normal
                .iter()
                .map(|(name, _)| name.clone())
                .filter(|name| name != b"Off")
                .collect()
        })
        .unwrap_or_default()
}
