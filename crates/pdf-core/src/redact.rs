//! Permanent redaction.
//!
//! Drawing a black box is the easy part; what matters is that nothing underneath survives in the
//! saved file. This module rewrites the page content stream (and any Form XObject it draws),
//! drops whatever intersects the region, and removes the orphaned objects. When something cannot
//! be analysed it is removed or an error is returned: a box is never drawn over intact content.
//!
//! Known limits: a vector path is only removed when it lies fully inside the region, and content
//! painted through a tiling pattern is covered but not rewritten. Text and images are removed
//! per drawing operator, so a partially covered text run or image disappears entirely.

use crate::edit_in_place::{
    FontMetrics, mat_mul, mat_point, measure_and_decode_text_op, norm_rect_to_pdf, num_from_obj,
    page_resources, page_rotation, page_visible_box, resolve_obj,
};
use crate::{NormalizedRect, PdfError, Result};
use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream,
    content::{Content, Operation},
};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const MAX_FORM_DEPTH: usize = 16;
/// Dictionary keys that carry a textual copy of the content they describe.
const TEXT_COPY_KEYS: [&[u8]; 3] = [b"ActualText", b"Alt", b"E"];

/// Axis-aligned rectangle `[x0, y0, x1, y1]` in PDF user space.
type Rect = [f32; 4];

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

fn contains(outer: Rect, inner: Rect) -> bool {
    inner[0] >= outer[0] && inner[1] >= outer[1] && inner[2] <= outer[2] && inner[3] <= outer[3]
}

/// Bounding box of `rect` after transforming its four corners (correct for rotation and skew).
fn transformed_bbox(m: [f32; 6], rect: Rect) -> Rect {
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in [
        (rect[0], rect[1]),
        (rect[2], rect[1]),
        (rect[2], rect[3]),
        (rect[0], rect[3]),
    ] {
        grow(&mut out, mat_point(m, x, y));
    }
    out
}

fn grow(bbox: &mut Rect, (x, y): (f32, f32)) {
    bbox[0] = bbox[0].min(x);
    bbox[1] = bbox[1].min(y);
    bbox[2] = bbox[2].max(x);
    bbox[3] = bbox[3].max(y);
}

fn numbers(doc: &Document, operands: &[Object]) -> Vec<f32> {
    operands
        .iter()
        .filter_map(|o| resolve_obj(doc, o).and_then(num_from_obj))
        .collect()
}

fn rect_entry(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<Rect> {
    let arr = resolve_obj(doc, dict.get(key).ok()?)?.as_array().ok()?;
    let n = numbers(doc, arr);
    (arr.len() == 4 && n.len() == 4).then(|| {
        [
            n[0].min(n[2]),
            n[1].min(n[3]),
            n[0].max(n[2]),
            n[1].max(n[3]),
        ]
    })
}

fn matrix_entry(doc: &Document, dict: &Dictionary) -> [f32; 6] {
    dict.get(b"Matrix")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_array().ok())
        .map(|a| numbers(doc, a))
        .and_then(|n| <[f32; 6]>::try_from(n).ok())
        .unwrap_or(IDENTITY)
}

fn sub_dict(doc: &Document, dict: &Dictionary, key: &[u8]) -> Dictionary {
    dict.get(key)
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_dict().ok())
        .cloned()
        .unwrap_or_default()
}

/// Decoded stream bytes. Unlike `Document::get_page_content`, an undecodable stream is an error
/// instead of being silently passed through as raw bytes.
fn decoded_stream(stream: &Stream) -> Result<Vec<u8>> {
    if stream.dict.has(b"Filter") {
        Ok(stream.decompressed_content()?)
    } else {
        Ok(stream.content.clone())
    }
}

fn page_operations(doc: &Document, page_id: ObjectId) -> Result<Vec<Operation>> {
    let mut bytes = Vec::new();
    for id in doc.get_page_contents(page_id) {
        if let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) {
            bytes.extend(decoded_stream(stream)?);
            bytes.push(b'\n');
        }
    }
    Ok(Content::decode(&bytes)?.operations)
}

fn is_form(dict: &Dictionary) -> bool {
    matches!(dict.get(b"Subtype").and_then(Object::as_name), Ok(b"Form"))
}

#[derive(Clone)]
struct State {
    ctm: [f32; 6],
    tc: f32,
    tw: f32,
    tz: f32,
    ts: f32,
    leading: f32,
    font: Vec<u8>,
    size: f32,
}

impl State {
    fn new() -> Self {
        Self {
            ctm: IDENTITY,
            tc: 0.0,
            tw: 0.0,
            tz: 1.0,
            ts: 0.0,
            leading: 0.0,
            font: Vec::new(),
            size: 12.0,
        }
    }
}

struct Scrubber<'a> {
    doc: &'a Document,
    region: Rect,
    next_id: u32,
    new_objects: Vec<(ObjectId, Object)>,
    /// XObjects at least one of whose drawings was dropped or rewritten.
    replaced: HashSet<ObjectId>,
}

impl Scrubber<'_> {
    /// Filter a content stream. Returns the operations to keep and whether anything was removed.
    fn scrub(
        &mut self,
        ops: Vec<Operation>,
        resources: &mut Dictionary,
        initial: State,
        depth: usize,
    ) -> Result<(Vec<Operation>, bool)> {
        let doc = self.doc;
        let mut fonts: BTreeMap<Vec<u8>, FontMetrics> = BTreeMap::new();
        let mut encodings = BTreeMap::new();
        let font_dict = sub_dict(doc, resources, b"Font");
        for (name, value) in font_dict.iter() {
            if let Some(Ok(dict)) = resolve_obj(doc, value).map(Object::as_dict) {
                let key = String::from_utf8_lossy(name);
                fonts.insert(name.clone(), FontMetrics::from_dict(doc, dict, &key));
                if let Ok(enc) = dict.get_font_encoding(doc) {
                    encodings.insert(name.clone(), enc);
                }
            }
        }
        let default_font = FontMetrics::default();
        let graphics_states = sub_dict(doc, resources, b"ExtGState");
        let mut xobjects = sub_dict(doc, resources, b"XObject");
        let mut dropped_names: HashSet<Vec<u8>> = HashSet::new();

        let mut out: Vec<Operation> = Vec::with_capacity(ops.len() + 8);
        let mut changed = false;
        let mut st = initial;
        let mut stack: Vec<State> = Vec::new();
        let mut tm = IDENTITY;
        let mut tlm = IDENTITY;
        let mut in_text = false;
        // Current path: index of its first operator in `out`, bounding box, used as a clip.
        let mut path: Option<(usize, Rect)> = None;
        let mut clip = false;

        for mut op in ops {
            let n = numbers(doc, &op.operands);
            match op.operator.as_str() {
                "q" => stack.push(st.clone()),
                "Q" => match stack.pop() {
                    Some(prev) => st = prev,
                    // Unbalanced: would pop the state saved around the original content.
                    None => continue,
                },
                "cm" => {
                    if let Ok(m) = <[f32; 6]>::try_from(n) {
                        st.ctm = mat_mul(st.ctm, m);
                    }
                }
                "BT" => {
                    in_text = true;
                    tm = IDENTITY;
                    tlm = IDENTITY;
                }
                "ET" => in_text = false,
                "Tf" => {
                    if let Some(Ok(name)) = op.operands.first().map(Object::as_name) {
                        st.font = name.to_vec();
                    }
                    if let Some(size) = n.last() {
                        st.size = *size;
                    }
                }
                // An ExtGState may select the font by reference, bypassing /Font names.
                "gs" => {
                    let state = op.operands.first().and_then(|o| o.as_name().ok());
                    if let Some(name) = state
                        && let Some(Ok(font)) = sub_dict(doc, &graphics_states, name)
                            .get(b"Font")
                            .ok()
                            .and_then(|o| resolve_obj(doc, o))
                            .map(Object::as_array)
                        && let [font, size] = font.as_slice()
                        && let Some(Ok(dict)) = resolve_obj(doc, font).map(Object::as_dict)
                    {
                        st.font = [b"\0gs ", name].concat();
                        st.size = num_from_obj(size).unwrap_or(st.size);
                        fonts.insert(st.font.clone(), FontMetrics::from_dict(doc, dict, "gs"));
                    }
                }
                "Tc" => st.tc = n.first().copied().unwrap_or(st.tc),
                "Tw" => st.tw = n.first().copied().unwrap_or(st.tw),
                "Tz" => st.tz = n.first().map_or(st.tz, |v| v / 100.0),
                "Ts" => st.ts = n.first().copied().unwrap_or(st.ts),
                "TL" => st.leading = n.first().copied().unwrap_or(st.leading),
                "Tm" => {
                    if let Ok(m) = <[f32; 6]>::try_from(n) {
                        tm = m;
                        tlm = m;
                    }
                }
                "Td" | "TD" if n.len() == 2 => {
                    if op.operator == "TD" {
                        st.leading = -n[1];
                    }
                    tlm = mat_mul(tlm, [1.0, 0.0, 0.0, 1.0, n[0], n[1]]);
                    tm = tlm;
                }
                "T*" => {
                    tlm = mat_mul(tlm, [1.0, 0.0, 0.0, 1.0, 0.0, -st.leading]);
                    tm = tlm;
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    if op.operator == "\"" && n.len() >= 2 {
                        st.tw = n[0];
                        st.tc = n[1];
                    }
                    if op.operator == "'" || op.operator == "\"" {
                        tlm = mat_mul(tlm, [1.0, 0.0, 0.0, 1.0, 0.0, -st.leading]);
                        tm = tlm;
                    }
                    let metrics = fonts.get(&st.font).unwrap_or(&default_font);
                    let (bbox, advance) = text_extent(&op, encodings.get(&st.font), metrics, &st);
                    let hit = overlaps(transformed_bbox(mat_mul(st.ctm, tm), bbox), self.region);
                    tm = mat_mul(tm, [1.0, 0.0, 0.0, 1.0, advance, 0.0]);
                    if hit {
                        changed = true;
                        push_blank_text(&mut out, &op, advance, &st);
                        continue;
                    }
                }
                "BI" => {
                    let bbox = transformed_bbox(st.ctm, [0.0, 0.0, 1.0, 1.0]);
                    if overlaps(bbox, self.region) {
                        changed = true;
                        continue;
                    }
                }
                "Do" => {
                    let name = op
                        .operands
                        .first()
                        .and_then(|o| o.as_name().ok())
                        .unwrap_or_default()
                        .to_vec();
                    if let Ok(id) = xobjects.get(&name).and_then(Object::as_reference)
                        && let Ok(stream) = doc.get_object(id).and_then(Object::as_stream)
                    {
                        if is_form(&stream.dict) {
                            match self.scrub_form(stream, resources, &st, depth) {
                                FormResult::Untouched => {}
                                FormResult::Drop => {
                                    changed = true;
                                    self.replaced.insert(id);
                                    dropped_names.insert(name);
                                    continue;
                                }
                                FormResult::Rewritten(new_id) => {
                                    changed = true;
                                    self.replaced.insert(id);
                                    dropped_names.insert(name);
                                    let new_name = format!("PBRedact{}", new_id.0).into_bytes();
                                    xobjects.set(new_name.clone(), Object::Reference(new_id));
                                    op.operands = vec![Object::Name(new_name)];
                                }
                            }
                        } else if overlaps(
                            transformed_bbox(st.ctm, [0.0, 0.0, 1.0, 1.0]),
                            self.region,
                        ) {
                            changed = true;
                            self.replaced.insert(id);
                            dropped_names.insert(name);
                            continue;
                        }
                    }
                }
                "BDC" | "DP" => {
                    if let Some(Object::Dictionary(props)) = op.operands.get_mut(1) {
                        for key in TEXT_COPY_KEYS {
                            changed |= props.remove(key).is_some();
                        }
                    }
                }
                "m" | "l" | "c" | "v" | "y" | "re" => {
                    let (_, bbox) =
                        path.get_or_insert((out.len(), [f32::MAX, f32::MAX, f32::MIN, f32::MIN]));
                    if op.operator == "re" && n.len() == 4 {
                        for (x, y) in [
                            (n[0], n[1]),
                            (n[0] + n[2], n[1]),
                            (n[0], n[1] + n[3]),
                            (n[0] + n[2], n[1] + n[3]),
                        ] {
                            grow(bbox, mat_point(st.ctm, x, y));
                        }
                    } else {
                        for p in n.as_chunks::<2>().0 {
                            grow(bbox, mat_point(st.ctm, p[0], p[1]));
                        }
                    }
                }
                "W" | "W*" => clip = true,
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                    let current = path.take();
                    let clips = std::mem::take(&mut clip);
                    if let Some((start, bbox)) = current
                        && !clips
                        && op.operator != "n"
                        && contains(self.region, bbox)
                    {
                        changed = true;
                        out.truncate(start);
                        continue;
                    }
                }
                _ => {}
            }
            out.push(op);
        }

        if in_text {
            out.push(Operation::new("ET", vec![]));
        }
        out.extend(stack.iter().map(|_| Operation::new("Q", vec![])));

        if !dropped_names.is_empty() {
            for op in out.iter().filter(|op| op.operator == "Do") {
                if let Some(Ok(name)) = op.operands.first().map(Object::as_name) {
                    dropped_names.remove(name);
                }
            }
            for name in &dropped_names {
                xobjects.remove(name);
            }
            resources.set("XObject", Object::Dictionary(xobjects));
        }
        Ok((out, changed))
    }

    fn scrub_form(
        &mut self,
        stream: &Stream,
        parent_resources: &Dictionary,
        st: &State,
        depth: usize,
    ) -> FormResult {
        let mut inner = st.clone();
        inner.ctm = mat_mul(st.ctm, matrix_entry(self.doc, &stream.dict));
        if let Some(bbox) = rect_entry(self.doc, &stream.dict, b"BBox")
            && !overlaps(transformed_bbox(inner.ctm, bbox), self.region)
        {
            return FormResult::Untouched;
        }
        // Too deep (or self-referencing), or not decodable: it cannot be proven clean.
        if depth >= MAX_FORM_DEPTH {
            return FormResult::Drop;
        }
        let Ok(ops) = decoded_stream(stream).and_then(|b| Ok(Content::decode(&b)?.operations))
        else {
            return FormResult::Drop;
        };
        let mut resources = if stream.dict.has(b"Resources") {
            sub_dict(self.doc, &stream.dict, b"Resources")
        } else {
            parent_resources.clone()
        };
        let Ok((ops, changed)) = self.scrub(ops, &mut resources, inner, depth + 1) else {
            return FormResult::Drop;
        };
        if !changed {
            return FormResult::Untouched;
        }
        let Ok(bytes) = (Content { operations: ops }).encode() else {
            return FormResult::Drop;
        };
        let mut dict = stream.dict.clone();
        for key in [
            b"Filter".as_slice(),
            b"DecodeParms",
            b"Length",
            b"PieceInfo",
            b"Metadata",
        ] {
            dict.remove(key);
        }
        dict.set("Resources", Object::Dictionary(resources));
        let mut rewritten = Stream::new(dict, bytes);
        let _ = rewritten.compress();
        let id = (self.next_id, 0);
        self.next_id += 1;
        self.new_objects.push((id, Object::Stream(rewritten)));
        FormResult::Rewritten(id)
    }
}

enum FormResult {
    Untouched,
    Drop,
    Rewritten(ObjectId),
}

/// Conservative text-space bounding box of a text operator, plus its horizontal advance.
fn text_extent(
    op: &Operation,
    encoding: Option<&lopdf::Encoding<'_>>,
    metrics: &FontMetrics,
    st: &State,
) -> (Rect, f32) {
    let operand = if op.operator == "\"" { 2 } else { 0 };
    let single;
    let items = match op.operands.get(operand) {
        Some(Object::Array(items)) => items.as_slice(),
        Some(other) => {
            single = [other.clone()];
            &single
        }
        None => &[],
    };
    let (mut cursor, mut min_x, mut max_x) = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut bytes = 0usize;
    for item in items {
        if let Object::String(s, _) = item {
            bytes += s.len();
            let part = Operation::new("Tj", vec![item.clone()]);
            cursor +=
                measure_and_decode_text_op(&part, encoding, metrics, st.size, st.tc, st.tw, st.tz)
                    .total_adv;
        } else if let Some(k) = num_from_obj(item) {
            cursor -= k / 1000.0 * st.size * st.tz;
        }
        min_x = min_x.min(cursor);
        max_x = max_x.max(cursor);
    }
    // Widths may be estimated and glyphs may overhang their advance box.
    let pad = st.size.abs() * 0.1;
    let (y0, y1) = if metrics.is_vertical {
        min_x -= st.size.abs();
        max_x = max_x.max(st.size.abs());
        (-(bytes as f32) * st.size.abs(), st.size.abs())
    } else {
        let below = -metrics.descent_em * st.size;
        let above = metrics.ascent_em * st.size;
        (below.min(above), below.max(above))
    };
    ([min_x - pad, st.ts + y0, max_x + pad, st.ts + y1], cursor)
}

/// Replace a text operator by an empty one that moves the text cursor by the same amount, so the
/// text that follows on the line stays where it was.
fn push_blank_text(out: &mut Vec<Operation>, op: &Operation, advance: f32, st: &State) {
    if op.operator == "\"" {
        out.push(Operation::new("Tw", vec![st.tw.into()]));
        out.push(Operation::new("Tc", vec![st.tc.into()]));
    }
    if op.operator == "'" || op.operator == "\"" {
        out.push(Operation::new("T*", vec![]));
    }
    let unit = st.size * st.tz;
    if unit.abs() > 1e-6 {
        let shift = Object::from(-advance * 1000.0 / unit);
        out.push(Operation::new("TJ", vec![Object::Array(vec![shift])]));
    }
}

/// XObjects drawn by any page or Form, not counting Forms in `replaced` that nothing draws.
fn drawn_xobjects(doc: &Document, replaced: &HashSet<ObjectId>) -> Result<HashSet<ObjectId>> {
    let mut drawn = HashSet::new();
    let mut queue: Vec<(Vec<Operation>, Dictionary)> = Vec::new();
    for page_id in doc.page_iter() {
        queue.push((page_operations(doc, page_id)?, page_resources(doc, page_id)));
    }
    for (id, object) in &doc.objects {
        if let Object::Stream(s) = object
            && !replaced.contains(id)
            && (is_form(&s.dict) || s.dict.has(b"PatternType"))
        {
            let ops = Content::decode(&decoded_stream(s)?)?.operations;
            queue.push((ops, sub_dict(doc, &s.dict, b"Resources")));
        }
    }
    while let Some((ops, resources)) = queue.pop() {
        let xobjects = sub_dict(doc, &resources, b"XObject");
        for op in ops.iter().filter(|op| op.operator == "Do") {
            let Some(Ok(name)) = op.operands.first().map(Object::as_name) else {
                continue;
            };
            let Ok(id) = xobjects.get(name).and_then(Object::as_reference) else {
                continue;
            };
            if drawn.insert(id)
                && replaced.contains(&id)
                && let Ok(s) = doc.get_object(id).and_then(Object::as_stream)
                && is_form(&s.dict)
            {
                let inner = if s.dict.has(b"Resources") {
                    sub_dict(doc, &s.dict, b"Resources")
                } else {
                    resources.clone()
                };
                queue.push((Content::decode(&decoded_stream(s)?)?.operations, inner));
            }
        }
    }
    Ok(drawn)
}

/// Delete the given XObjects unless something in the document still draws them. Resource
/// dictionaries are often shared between pages, so pruning alone would keep them alive.
pub(crate) fn delete_undrawn_xobjects(
    doc: &mut Document,
    candidates: &HashSet<ObjectId>,
) -> Result<()> {
    if candidates.is_empty() {
        return Ok(());
    }
    doc.prune_objects();
    let drawn = drawn_xobjects(doc, candidates)?;
    for id in candidates.difference(&drawn) {
        doc.delete_object(*id);
    }
    Ok(())
}

/// Remove the annotations touching the region together with their pop-ups, replies and, for form
/// widgets, the field value (which is stored separately from what is drawn on the page).
fn remove_annotations(doc: &mut Document, page_id: ObjectId, region: Rect) -> Result<()> {
    let annots: Vec<Object> = doc
        .get_object(page_id)?
        .as_dict()?
        .get(b"Annots")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_array().ok())
        .cloned()
        .unwrap_or_default();
    if annots.is_empty() {
        return Ok(());
    }

    let mut removed: HashSet<ObjectId> = HashSet::new();
    let mut keep = vec![true; annots.len()];
    loop {
        let before = keep.iter().filter(|k| **k).count();
        for (i, annot) in annots.iter().enumerate() {
            let Some(Ok(dict)) = resolve_obj(doc, annot).map(Object::as_dict) else {
                continue;
            };
            let linked = [b"Parent".as_slice(), b"IRT"].iter().any(|key| {
                dict.get(key)
                    .and_then(Object::as_reference)
                    .is_ok_and(|id| removed.contains(&id))
            });
            // An unreadable /Rect counts as a hit.
            let hit = rect_entry(doc, dict, b"Rect").is_none_or(|r| overlaps(r, region));
            if keep[i] && (hit || linked) {
                keep[i] = false;
                removed.extend(annot.as_reference().ok());
                removed.extend(dict.get(b"Popup").and_then(Object::as_reference).ok());
            }
        }
        if keep.iter().filter(|k| **k).count() == before {
            break;
        }
    }
    if keep.iter().all(|k| *k) {
        return Ok(());
    }

    let mut fields: HashSet<ObjectId> = HashSet::new();
    let mut had_widget = false;
    for (annot, _) in annots.iter().zip(&keep).filter(|(_, keep)| !**keep) {
        let mut current = resolve_obj(doc, annot).and_then(|o| o.as_dict().ok());
        if !current
            .is_some_and(|d| matches!(d.get(b"Subtype").and_then(Object::as_name), Ok(b"Widget")))
        {
            continue;
        }
        had_widget = true;
        while let Some(parent) = current
            .and_then(|d| d.get(b"Parent").ok())
            .and_then(|o| o.as_reference().ok())
        {
            if !fields.insert(parent) {
                break;
            }
            current = doc.get_dictionary(parent).ok();
        }
    }
    for id in fields {
        if let Ok(dict) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
            for key in [b"V".as_slice(), b"DV", b"RV"] {
                dict.remove(key);
            }
        }
    }
    if had_widget {
        remove_xfa(doc);
    }

    let kept: Vec<Object> = annots
        .into_iter()
        .zip(keep)
        .filter_map(|(annot, keep)| keep.then_some(annot))
        .collect();
    doc.get_object_mut(page_id)?
        .as_dict_mut()?
        .set("Annots", Object::Array(kept));
    for id in removed {
        doc.delete_object(id);
    }
    Ok(())
}

/// XFA packets hold their own copy of every field value.
fn remove_xfa(doc: &mut Document) {
    let form_ref = match doc.catalog_mut() {
        Ok(catalog) => match catalog.get_mut(b"AcroForm") {
            Ok(Object::Dictionary(form)) => {
                form.remove(b"XFA");
                return;
            }
            Ok(Object::Reference(id)) => *id,
            _ => return,
        },
        Err(_) => return,
    };
    if let Ok(form) = doc.get_object_mut(form_ref).and_then(Object::as_dict_mut) {
        form.remove(b"XFA");
    }
}

/// Strip textual copies of the page content kept for accessibility: structure elements of this
/// page (or of no particular page) and named marked-content property lists.
fn remove_text_copies(doc: &mut Document, page_id: ObjectId, resources: &mut Dictionary) {
    for object in doc.objects.values_mut() {
        let Object::Dictionary(dict) = object else {
            continue;
        };
        let is_struct_elem = dict.has(b"S") && dict.has(b"P") && !dict.has(b"Rect");
        let other_page = dict
            .get(b"Pg")
            .and_then(Object::as_reference)
            .is_ok_and(|pg| pg != page_id);
        if is_struct_elem && !other_page {
            for key in TEXT_COPY_KEYS {
                dict.remove(key);
            }
            dict.remove(b"T");
        }
    }

    let mut properties = sub_dict(doc, resources, b"Properties");
    for (_, value) in properties.iter_mut() {
        let dict = match value {
            Object::Reference(id) => doc.get_object_mut(*id).and_then(Object::as_dict_mut),
            other => other.as_dict_mut(),
        };
        if let Ok(dict) = dict {
            for key in TEXT_COPY_KEYS {
                dict.remove(key);
            }
        }
    }
    if !properties.is_empty() {
        resources.set("Properties", Object::Dictionary(properties));
    }
}

/// Permanently redact a region of a page: removes the text, images, contained vector paths and
/// annotations under it (also inside Form XObjects), then paints an opaque black box.
pub fn add_redact_rect(
    input: &Path,
    page_1based: u32,
    rect: NormalizedRect,
    output: &Path,
) -> Result<()> {
    let mut doc = Document::load(input)?;
    if doc.is_encrypted() {
        return Err(PdfError::InvalidInput(
            "Document is password-protected; unlock it before redacting".into(),
        ));
    }
    let pages = doc.get_pages();
    let Some(&page_id) = pages.get(&page_1based) else {
        return Err(PdfError::PageOutOfRange {
            page: page_1based,
            total: pages.len() as u32,
        });
    };

    if ![rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(PdfError::InvalidInput("Invalid redaction area".into()));
    }
    let nx = rect.x.clamp(0.0, 1.0);
    let ny = rect.y.clamp(0.0, 1.0);
    let nw = rect.width.clamp(0.01, 1.0).min(1.0 - nx);
    let nh = rect.height.clamp(0.01, 1.0).min(1.0 - ny);
    let visible = page_visible_box(&doc, page_id);
    let rotation = page_rotation(&doc, page_id);
    let black_box = norm_rect_to_pdf(nx, ny, nw, nh, visible, rotation);
    let pad = 0.002 * (visible[2] - visible[0]).max(visible[3] - visible[1]);
    let region = [
        black_box[0] - pad,
        black_box[1] - pad,
        black_box[2] + pad,
        black_box[3] + pad,
    ];

    let mut resources = page_resources(&doc, page_id);
    let ops = page_operations(&doc, page_id)?;
    let mut scrubber = Scrubber {
        doc: &doc,
        region,
        next_id: doc.max_id + 1,
        new_objects: Vec::new(),
        replaced: HashSet::new(),
    };
    let (kept, _) = scrubber.scrub(ops, &mut resources, State::new(), 0)?;
    let (replaced, new_objects) = (scrubber.replaced, scrubber.new_objects);
    for (id, object) in new_objects {
        doc.max_id = doc.max_id.max(id.0);
        doc.objects.insert(id, object);
    }

    remove_annotations(&mut doc, page_id, region)?;
    remove_text_copies(&mut doc, page_id, &mut resources);

    // The original content runs inside q/Q so that no leftover state can move or recolour the box.
    let mut operations = Vec::with_capacity(kept.len() + 7);
    operations.push(Operation::new("q", vec![]));
    operations.extend(kept);
    operations.push(Operation::new("Q", vec![]));
    operations.push(Operation::new("q", vec![]));
    operations.push(Operation::new(
        "rg",
        vec![0.0.into(), 0.0.into(), 0.0.into()],
    ));
    operations.push(Operation::new(
        "re",
        vec![
            black_box[0].into(),
            black_box[1].into(),
            (black_box[2] - black_box[0]).into(),
            (black_box[3] - black_box[1]).into(),
        ],
    ));
    operations.push(Operation::new("f", vec![]));
    operations.push(Operation::new("Q", vec![]));

    // Always a new stream: `change_page_content` leaves the old ones in the file when the page
    // has several, and would alter other pages when a stream is shared.
    let mut stream = Stream::new(Dictionary::new(), Content { operations }.encode()?);
    let _ = stream.compress();
    let content_id = doc.add_object(stream);
    let page = doc.get_object_mut(page_id)?.as_dict_mut()?;
    page.set("Contents", Object::Reference(content_id));
    page.set("Resources", Object::Dictionary(resources));
    for key in [b"Thumb".as_slice(), b"PieceInfo", b"Metadata"] {
        page.remove(key);
    }

    delete_undrawn_xobjects(&mut doc, &replaced)?;
    doc.prune_objects();
    crate::save_doc_atomic(&mut doc, output)
}
