use crate::edit_in_place::{page_resources, resolve_obj};
use crate::page::{begin_overlay, displayed_size};
use crate::{PdfError, Result};
use flate2::{Compression, write::ZlibEncoder};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, content::Operation, dictionary};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;

/// Placement box expressed in normalized top-left coordinates (0.0..=1.0).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NormalizedRect {
    /// Distance from left edge of page (0.0 = left, 1.0 = right)
    pub x: f32,
    /// Distance from top edge of page (0.0 = top, 1.0 = bottom)
    pub y: f32,
    /// Relative width (0.0..=1.0)
    pub width: f32,
    /// Relative height (0.0..=1.0)
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureCertInfo {
    pub subject: String,
    pub issuer: String,
    pub serial_hex: String,
    pub not_before: String,
    pub not_after: String,
    pub sha256_fingerprint: String,
    pub digest_algorithm: String,
    pub signature_algorithm: String,
    pub self_signed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureInfo {
    pub field_name: String,
    pub page: Option<u32>,
    pub signed: bool,
    pub signer_name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    pub signing_time: Option<String>,
    pub filter: Option<String>,
    pub sub_filter: Option<String>,
    pub byte_range: Option<[u64; 4]>,
    pub covers_whole_document: bool,
    /// "valid_digest" | "modified_after_signing" | "unsigned" | "unverifiable" | "corrupt"
    pub integrity_status: String,
    pub integrity_detail: String,
    pub certificate: Option<SignatureCertInfo>,
}

fn zlib_compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

/// Stamp a transparent RGBA PNG signature onto one or more PDF pages, sharing one embedded
/// `/SMask` + RGB `Image` XObject across all target pages.
pub fn stamp_signature_png_pages(
    input: &Path,
    pages_1based: &[u32],
    png_bytes: &[u8],
    rect: NormalizedRect,
    output: &Path,
) -> Result<()> {
    if pages_1based.is_empty() {
        return Err(PdfError::InvalidInput(
            "Select at least one page to sign".into(),
        ));
    }

    let mut doc = Document::load(input)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;

    let mut seen = HashSet::new();
    let mut targets = Vec::with_capacity(pages_1based.len());
    for &p in pages_1based {
        if !seen.insert(p) {
            continue;
        }
        let Some(&page_id) = pages.get(&p) else {
            return Err(PdfError::PageOutOfRange { page: p, total });
        };
        targets.push(page_id);
    }

    let rgba = image::load_from_memory(png_bytes)?.to_rgba8();
    let img_w = rgba.width();
    let img_h = rgba.height();
    if img_w == 0 || img_h == 0 {
        return Err(PdfError::InvalidInput("Signature image is empty".into()));
    }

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
    let img_id = doc.add_object(Stream::new(img_dict, rgb_compressed));
    let img_name = format!("Sig{}", img_id.0);

    for page_id in targets {
        let resources = page_resources(&doc, page_id);
        doc.get_object_mut(page_id)?
            .as_dict_mut()?
            .set("Resources", resources);
        doc.add_xobject(page_id, img_name.as_bytes(), img_id)?;

        let (page_w, page_h) = displayed_size(&doc, page_id);
        let box_w = rect.width.clamp(0.005, 1.0) * page_w;
        let box_h = rect.height.clamp(0.005, 1.0) * page_h;
        let box_x = rect.x.clamp(0.0, 1.0) * page_w;
        let box_y = (page_h - (rect.y.clamp(0.0, 1.0) * page_h) - box_h).max(0.0);
        // Preserve aspect ratio identically to CSS `object-fit: contain` inside the live preview box.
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
            vec![Object::Name(img_name.as_bytes().to_vec())],
        ));
        content.operations.push(Operation::new("Q", vec![]));
        doc.change_page_content(page_id, content.encode()?)?;
    }

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

/// Stamp a transparent RGBA PNG signature onto a single PDF page.
pub fn stamp_signature_png(
    input: &Path,
    page_1based: u32,
    png_bytes: &[u8],
    rect: NormalizedRect,
    output: &Path,
) -> Result<()> {
    stamp_signature_png_pages(input, &[page_1based], png_bytes, rect, output)
}

// ---------------------------------------------------------------------------
// Minimal pure-Rust ASN.1 DER / CMS SignedData reader for signature inspection
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct DerNode<'a> {
    tag: u8,
    raw: &'a [u8],
    content: &'a [u8],
    indefinite: bool,
}

fn parse_der_one(bytes: &[u8], offset: usize) -> Option<(DerNode<'_>, usize)> {
    let &tag = bytes.get(offset)?;
    let &first_len = bytes.get(offset + 1)?;
    let (content_start, content_end, next_offset, indefinite) = if first_len < 0x80 {
        let start = offset + 2;
        let end = start.checked_add(first_len as usize)?;
        if end > bytes.len() {
            return None;
        }
        (start, end, end, false)
    } else if first_len == 0x80 {
        // BER indefinite length: scan children until 0x00 0x00 EOC marker.
        let start = offset + 2;
        let mut cur = start;
        loop {
            if cur + 1 >= bytes.len() {
                return None;
            }
            if bytes[cur] == 0x00 && bytes[cur + 1] == 0x00 {
                break (start, cur, cur + 2, true);
            }
            let (_, nxt) = parse_der_one(bytes, cur)?;
            if nxt <= cur {
                return None;
            }
            cur = nxt;
        }
    } else {
        let nlen = (first_len & 0x7F) as usize;
        if nlen == 0 || nlen > 4 {
            return None;
        }
        let len_start = offset + 2;
        let start = len_start.checked_add(nlen)?;
        if start > bytes.len() {
            return None;
        }
        let mut len = 0usize;
        for &b in &bytes[len_start..start] {
            len = len.checked_shl(8)?.checked_add(b as usize)?;
        }
        let end = start.checked_add(len)?;
        if end > bytes.len() {
            return None;
        }
        (start, end, end, false)
    };
    Some((
        DerNode {
            tag,
            raw: &bytes[offset..next_offset],
            content: &bytes[content_start..content_end],
            indefinite,
        },
        next_offset,
    ))
}

fn der_children(node: DerNode<'_>) -> Vec<DerNode<'_>> {
    let mut out = Vec::new();
    let mut cur = 0usize;
    while cur < node.content.len() {
        let Some((child, nxt)) = parse_der_one(node.content, cur) else {
            break;
        };
        if nxt <= cur {
            break;
        }
        if node.indefinite && child.tag == 0x00 && child.content.is_empty() {
            break;
        }
        out.push(child);
        cur = nxt;
    }
    out
}

fn decode_oid(bytes: &[u8]) -> Option<String> {
    let &first = bytes.first()?;
    let mut parts = vec![(first / 40) as u64, (first % 40) as u64];
    let mut val = 0u64;
    let mut active = false;
    for &b in &bytes[1..] {
        val = val.checked_shl(7)?.checked_add((b & 0x7F) as u64)?;
        active = true;
        if b & 0x80 == 0 {
            parts.push(val);
            val = 0;
            active = false;
        }
    }
    if active {
        return None;
    }
    Some(
        parts
            .into_iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("."),
    )
}

fn oid_display_name(oid: &str) -> String {
    match oid {
        "1.3.14.3.2.26" => "SHA-1".to_string(),
        "2.16.840.1.101.3.4.2.1" => "SHA-256".to_string(),
        "2.16.840.1.101.3.4.2.2" => "SHA-384".to_string(),
        "2.16.840.1.101.3.4.2.3" => "SHA-512".to_string(),
        "1.2.840.113549.1.1.1" => "RSA".to_string(),
        "1.2.840.113549.1.1.5" => "SHA1withRSA".to_string(),
        "1.2.840.113549.1.1.11" => "SHA256withRSA".to_string(),
        "1.2.840.113549.1.1.12" => "SHA384withRSA".to_string(),
        "1.2.840.113549.1.1.13" => "SHA512withRSA".to_string(),
        "1.2.840.10045.4.3.2" => "SHA256withECDSA".to_string(),
        "1.2.840.10045.4.3.3" => "SHA384withECDSA".to_string(),
        "1.2.840.10045.4.3.4" => "SHA512withECDSA".to_string(),
        "1.2.840.113549.1.1.10" => "RSASSA-PSS".to_string(),
        other => other.to_string(),
    }
}

fn hex_colon(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn decode_asn1_string(node: DerNode<'_>) -> String {
    match node.tag {
        0x1E => {
            // BMPString (UTF-16BE)
            let units: Vec<u16> = node
                .content
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(node.content).trim().to_string(),
    }
}

fn format_asn1_time(node: DerNode<'_>) -> String {
    let s = String::from_utf8_lossy(node.content);
    let bytes = s.as_bytes();
    if node.tag == 0x17 && bytes.len() >= 12 {
        // UTCTime: YYMMDDHHMMSSZ
        let yy: u16 = std::str::from_utf8(&bytes[0..2])
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        let mo = std::str::from_utf8(&bytes[2..4]).unwrap_or("01");
        let dy = std::str::from_utf8(&bytes[4..6]).unwrap_or("01");
        let hh = std::str::from_utf8(&bytes[6..8]).unwrap_or("00");
        let mm = std::str::from_utf8(&bytes[8..10]).unwrap_or("00");
        let ss = std::str::from_utf8(&bytes[10..12]).unwrap_or("00");
        return format!("{year:04}-{mo}-{dy} {hh}:{mm}:{ss} UTC");
    }
    if node.tag == 0x18 && bytes.len() >= 14 {
        // GeneralizedTime: YYYYMMDDHHMMSSZ
        let yr = std::str::from_utf8(&bytes[0..4]).unwrap_or("0000");
        let mo = std::str::from_utf8(&bytes[4..6]).unwrap_or("01");
        let dy = std::str::from_utf8(&bytes[6..8]).unwrap_or("01");
        let hh = std::str::from_utf8(&bytes[8..10]).unwrap_or("00");
        let mm = std::str::from_utf8(&bytes[10..12]).unwrap_or("00");
        let ss = std::str::from_utf8(&bytes[12..14]).unwrap_or("00");
        return format!("{yr}-{mo}-{dy} {hh}:{mm}:{ss} UTC");
    }
    s.into_owned()
}

fn format_dn(name_node: DerNode<'_>) -> String {
    let mut parts = Vec::new();
    for rdn in der_children(name_node) {
        if rdn.tag != 0x31 {
            continue;
        }
        for atv in der_children(rdn) {
            let fields = der_children(atv);
            if fields.len() < 2 || fields[0].tag != 0x06 {
                continue;
            }
            let Some(oid) = decode_oid(fields[0].content) else {
                continue;
            };
            let key = match oid.as_str() {
                "2.5.4.3" => "CN",
                "2.5.4.10" => "O",
                "2.5.4.11" => "OU",
                "2.5.4.6" => "C",
                "2.5.4.7" => "L",
                "2.5.4.8" => "ST",
                "1.2.840.113549.1.9.1" => "E",
                _ => continue,
            };
            let val = decode_asn1_string(fields[1]);
            if !val.is_empty() {
                parts.push(format!("{key}={val}"));
            }
        }
    }
    if parts.is_empty() {
        "Unknown".to_string()
    } else {
        parts.join(", ")
    }
}

fn extract_alg_oid(seq_node: DerNode<'_>) -> Option<String> {
    if seq_node.tag != 0x30 {
        return None;
    }
    let first = der_children(seq_node).into_iter().next()?;
    if first.tag == 0x06 {
        decode_oid(first.content)
    } else {
        None
    }
}

struct ParsedCms {
    cert: Option<SignatureCertInfo>,
    digest_oid: Option<String>,
    message_digest: Option<Vec<u8>>,
    signing_time: Option<String>,
}

fn parse_x509_cert(
    node: DerNode<'_>,
    digest_oid: &str,
    sig_alg_oid: &str,
) -> Option<SignatureCertInfo> {
    if node.tag != 0x30 {
        return None;
    }
    let top = der_children(node);
    let tbs = *top.first()?;
    if tbs.tag != 0x30 {
        return None;
    }
    let fields = der_children(tbs);
    // Optional explicit [0] version tag shifts subsequent field indices by 1.
    let idx_off = if fields.first().is_some_and(|n| n.tag == 0xA0) {
        1
    } else {
        0
    };
    let serial_node = fields.get(idx_off)?;
    let cert_sig_node = fields.get(idx_off + 1)?;
    let issuer_node = fields.get(idx_off + 2)?;
    let validity_node = fields.get(idx_off + 3)?;
    let subject_node = fields.get(idx_off + 4)?;

    let serial_bytes = serial_node
        .content
        .iter()
        .skip_while(|&&b| b == 0)
        .copied()
        .collect::<Vec<_>>();
    let serial_hex = if serial_bytes.is_empty() {
        "00".to_string()
    } else {
        hex_colon(&serial_bytes)
    };
    let issuer = format_dn(*issuer_node);
    let subject = format_dn(*subject_node);
    let val_kids = der_children(*validity_node);
    let not_before = val_kids
        .first()
        .map(|n| format_asn1_time(*n))
        .unwrap_or_default();
    let not_after = val_kids
        .get(1)
        .map(|n| format_asn1_time(*n))
        .unwrap_or_default();
    let cert_sig_alg = if !sig_alg_oid.is_empty() {
        oid_display_name(sig_alg_oid)
    } else {
        extract_alg_oid(*cert_sig_node)
            .map(|o| oid_display_name(&o))
            .unwrap_or_else(|| "Unknown".to_string())
    };
    let fp = Sha256::digest(node.raw);
    Some(SignatureCertInfo {
        self_signed: subject == issuer,
        subject,
        issuer,
        serial_hex,
        not_before,
        not_after,
        sha256_fingerprint: hex_colon(&fp),
        digest_algorithm: if digest_oid.is_empty() {
            "Unknown".to_string()
        } else {
            oid_display_name(digest_oid)
        },
        signature_algorithm: cert_sig_alg,
    })
}

fn parse_cms_signed_data(raw: &[u8]) -> Option<ParsedCms> {
    let end = raw.iter().rposition(|&b| b != 0).map(|i| i + 1)?;
    let trimmed = &raw[..end];
    let (root, _) = parse_der_one(trimmed, 0)?;
    if root.tag != 0x30 {
        return None;
    }
    let root_kids = der_children(root);
    let content_type_oid = decode_oid(root_kids.first()?.content)?;
    if content_type_oid != "1.2.840.113549.1.7.2" {
        return None;
    }
    let content_wrapper = root_kids.get(1)?;
    if content_wrapper.tag != 0xA0 {
        return None;
    }
    let signed_data = *der_children(*content_wrapper).first()?;
    if signed_data.tag != 0x30 {
        return None;
    }
    let sd_kids = der_children(signed_data);
    // SignedData: version, digestAlgorithms, encapContentInfo, [0] certs, [1] crls, signerInfos
    let mut cert_nodes: Vec<DerNode<'_>> = Vec::new();
    let mut signer_infos_node: Option<DerNode<'_>> = None;
    for node in sd_kids.iter().skip(3) {
        match node.tag {
            0xA0 => cert_nodes.extend(der_children(*node)),
            0x31 => signer_infos_node = Some(*node),
            _ => {}
        }
    }

    let mut digest_oid = None;
    let mut sig_alg_oid = None;
    let mut message_digest = None;
    let mut signing_time = None;

    if let Some(si_set) = signer_infos_node
        && let Some(signer_info) = der_children(si_set).into_iter().next()
        && signer_info.tag == 0x30
    {
        let si_kids = der_children(signer_info);
        // SignerInfo: version, sid, digestAlgorithm, [0] signedAttrs, signatureAlgorithm, ...
        if let Some(d_alg) = si_kids.get(2) {
            digest_oid = extract_alg_oid(*d_alg);
        }
        let mut cursor = 3usize;
        if let Some(attrs) = si_kids.get(cursor)
            && attrs.tag == 0xA0
        {
            cursor += 1;
            for attr in der_children(*attrs) {
                if attr.tag != 0x30 {
                    continue;
                }
                let ak = der_children(attr);
                let Some(oid) = ak
                    .first()
                    .filter(|n| n.tag == 0x06)
                    .and_then(|n| decode_oid(n.content))
                else {
                    continue;
                };
                let Some(vals) = ak.get(1).filter(|n| n.tag == 0x31) else {
                    continue;
                };
                let Some(first_val) = der_children(*vals).into_iter().next() else {
                    continue;
                };
                match oid.as_str() {
                    "1.2.840.113549.1.9.4" if first_val.tag == 0x04 => {
                        message_digest = Some(first_val.content.to_vec());
                    }
                    "1.2.840.113549.1.9.5" => {
                        signing_time = Some(format_asn1_time(first_val));
                    }
                    _ => {}
                }
            }
        }
        if let Some(s_alg) = si_kids.get(cursor) {
            sig_alg_oid = extract_alg_oid(*s_alg);
        }
    }

    let cert = cert_nodes.into_iter().find_map(|c| {
        parse_x509_cert(
            c,
            digest_oid.as_deref().unwrap_or(""),
            sig_alg_oid.as_deref().unwrap_or(""),
        )
    });

    Some(ParsedCms {
        cert,
        digest_oid,
        message_digest,
        signing_time,
    })
}

fn decode_pdf_text_string(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
                let units: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                Some(String::from_utf16_lossy(&units))
            } else {
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
        }
        Object::Name(name) => Some(String::from_utf8_lossy(name).into_owned()),
        _ => None,
    }
}

fn format_pdf_date(raw: &str) -> String {
    let s = raw.strip_prefix("D:").unwrap_or(raw);
    let b = s.as_bytes();
    if b.len() >= 14 {
        let yr = std::str::from_utf8(&b[0..4]).unwrap_or("0000");
        let mo = std::str::from_utf8(&b[4..6]).unwrap_or("01");
        let dy = std::str::from_utf8(&b[6..8]).unwrap_or("01");
        let hh = std::str::from_utf8(&b[8..10]).unwrap_or("00");
        let mm = std::str::from_utf8(&b[10..12]).unwrap_or("00");
        let ss = std::str::from_utf8(&b[12..14]).unwrap_or("00");
        let tz = if b.len() > 14 {
            std::str::from_utf8(&b[14..])
                .unwrap_or("")
                .replace('\'', "")
        } else {
            String::new()
        };
        if tz.is_empty() {
            format!("{yr}-{mo}-{dy} {hh}:{mm}:{ss}")
        } else {
            format!("{yr}-{mo}-{dy} {hh}:{mm}:{ss} {tz}")
        }
    } else {
        raw.to_string()
    }
}

fn parse_byte_range(doc: &Document, sig_dict: &Dictionary) -> Option<[u64; 4]> {
    let obj = resolve_obj(doc, sig_dict.get(b"ByteRange").ok()?)?;
    let arr = obj.as_array().ok()?;
    if arr.len() != 4 {
        return None;
    }
    let mut vals = [0u64; 4];
    for (i, item) in arr.iter().enumerate() {
        let n = resolve_obj(doc, item)?.as_i64().ok()?;
        if n < 0 {
            return None;
        }
        vals[i] = n as u64;
    }
    Some(vals)
}

fn verify_digest_over_range(
    raw_pdf: &[u8],
    br: [u64; 4],
    digest_oid: &str,
    expected: &[u8],
) -> Option<bool> {
    let file_len = raw_pdf.len() as u64;
    let end1 = br[0].checked_add(br[1])?;
    let end2 = br[2].checked_add(br[3])?;
    if end1 > br[2] || end2 > file_len {
        return None;
    }
    let s1 = &raw_pdf[br[0] as usize..end1 as usize];
    let s2 = &raw_pdf[br[2] as usize..end2 as usize];
    let computed: Vec<u8> = match digest_oid {
        "2.16.840.1.101.3.4.2.1" => {
            let mut h = Sha256::new();
            h.update(s1);
            h.update(s2);
            h.finalize().to_vec()
        }
        "2.16.840.1.101.3.4.2.2" => {
            let mut h = Sha384::new();
            h.update(s1);
            h.update(s2);
            h.finalize().to_vec()
        }
        "2.16.840.1.101.3.4.2.3" => {
            let mut h = Sha512::new();
            h.update(s1);
            h.update(s2);
            h.finalize().to_vec()
        }
        _ => return None,
    };
    Some(computed == expected)
}

fn collect_sig_fields(
    doc: &Document,
    field_id: ObjectId,
    inherited_name: Option<String>,
    annot_to_page: &BTreeMap<ObjectId, u32>,
    page_id_to_num: &BTreeMap<ObjectId, u32>,
    seen: &mut HashSet<ObjectId>,
    out: &mut Vec<(Dictionary, String, Option<u32>)>,
) {
    if !seen.insert(field_id) {
        return;
    }
    let Ok(dict) = doc.get_dictionary(field_id) else {
        return;
    };
    let own_name = dict
        .get(b"T")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(decode_pdf_text_string);
    let full_name = match (inherited_name, own_name) {
        (Some(parent), Some(child)) if !parent.is_empty() && !child.is_empty() => {
            format!("{parent}.{child}")
        }
        (_, Some(child)) if !child.is_empty() => child,
        (Some(parent), _) => parent,
        _ => format!("Signature_{}", field_id.0),
    };
    let ft_is_sig = dict
        .get(b"FT")
        .ok()
        .and_then(|o| resolve_obj(doc, o))
        .and_then(|o| o.as_name().ok())
        .is_some_and(|n| n == b"Sig");

    let page_num = annot_to_page.get(&field_id).copied().or_else(|| {
        dict.get(b"P")
            .ok()
            .and_then(|o| o.as_reference().ok())
            .and_then(|pid| page_id_to_num.get(&pid).copied())
    });

    if ft_is_sig {
        out.push((dict.clone(), full_name.clone(), page_num));
    }

    if let Ok(kids_obj) = dict.get(b"Kids")
        && let Some(Object::Array(kids)) = resolve_obj(doc, kids_obj)
    {
        for kid in kids {
            if let Ok(kid_id) = kid.as_reference() {
                collect_sig_fields(
                    doc,
                    kid_id,
                    Some(full_name.clone()),
                    annot_to_page,
                    page_id_to_num,
                    seen,
                    out,
                );
            }
        }
    }
}

/// Inspect digital signature (`/FT /Sig`) fields inside a PDF, extracting metadata, certificate
/// properties, and verifying the CMS `messageDigest` over `/ByteRange` completely offline.
pub fn inspect_signatures(path: &Path) -> Result<Vec<SignatureInfo>> {
    let raw_pdf = std::fs::read(path)?;
    let doc = Document::load_mem(&raw_pdf)?;
    let pages = doc.get_pages();

    let mut page_id_to_num = BTreeMap::new();
    let mut annot_to_page = BTreeMap::new();
    let mut page_annots_ids = Vec::new();
    for (&pnum, &pid) in &pages {
        page_id_to_num.insert(pid, pnum);
        if let Ok(pdict) = doc.get_dictionary(pid)
            && let Ok(annots_obj) = pdict.get(b"Annots")
            && let Some(Object::Array(annots)) = resolve_obj(&doc, annots_obj)
        {
            for a in annots {
                if let Ok(aid) = a.as_reference() {
                    annot_to_page.insert(aid, pnum);
                    page_annots_ids.push(aid);
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut raw_fields = Vec::new();
    if let Ok(catalog) = doc.catalog()
        && let Ok(acro_obj) = catalog.get(b"AcroForm")
        && let Some(Object::Dictionary(acro)) = resolve_obj(&doc, acro_obj)
        && let Ok(fields_obj) = acro.get(b"Fields")
        && let Some(Object::Array(fields)) = resolve_obj(&doc, fields_obj)
    {
        for f in fields {
            if let Ok(fid) = f.as_reference() {
                collect_sig_fields(
                    &doc,
                    fid,
                    None,
                    &annot_to_page,
                    &page_id_to_num,
                    &mut seen,
                    &mut raw_fields,
                );
            }
        }
    }
    for aid in page_annots_ids {
        collect_sig_fields(
            &doc,
            aid,
            None,
            &annot_to_page,
            &page_id_to_num,
            &mut seen,
            &mut raw_fields,
        );
    }

    let file_len = raw_pdf.len() as u64;
    let mut results = Vec::new();

    for (field_dict, field_name, page) in raw_fields {
        let Some(v_obj) = field_dict.get(b"V").ok().and_then(|o| resolve_obj(&doc, o)) else {
            results.push(SignatureInfo {
                field_name,
                page,
                signed: false,
                signer_name: None,
                reason: None,
                location: None,
                contact_info: None,
                signing_time: None,
                filter: None,
                sub_filter: None,
                byte_range: None,
                covers_whole_document: false,
                integrity_status: "unsigned".to_string(),
                integrity_detail: "Signature field has not been signed yet.".to_string(),
                certificate: None,
            });
            continue;
        };

        let Ok(sig_dict) = v_obj.as_dict() else {
            continue;
        };

        let signer_name = sig_dict
            .get(b"Name")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let reason = sig_dict
            .get(b"Reason")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let location = sig_dict
            .get(b"Location")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let contact_info = sig_dict
            .get(b"ContactInfo")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let pdf_time = sig_dict
            .get(b"M")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string)
            .map(|s| format_pdf_date(&s));
        let filter = sig_dict
            .get(b"Filter")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let sub_filter = sig_dict
            .get(b"SubFilter")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(decode_pdf_text_string);
        let byte_range = parse_byte_range(&doc, sig_dict);

        let contents_bytes = sig_dict
            .get(b"Contents")
            .ok()
            .and_then(|o| resolve_obj(&doc, o))
            .and_then(|o| match o {
                Object::String(b, _) => Some(b.clone()),
                _ => None,
            })
            .unwrap_or_default();

        if contents_bytes.is_empty() {
            results.push(SignatureInfo {
                field_name,
                page,
                signed: false,
                signer_name,
                reason,
                location,
                contact_info,
                signing_time: pdf_time,
                filter,
                sub_filter,
                byte_range,
                covers_whole_document: false,
                integrity_status: "unsigned".to_string(),
                integrity_detail: "Signature dictionary has empty /Contents.".to_string(),
                certificate: None,
            });
            continue;
        }

        let covers_whole = byte_range.is_some_and(|br| {
            let end2 = br[2].saturating_add(br[3]);
            br[0] == 0
                && end2 <= file_len
                && (end2 == file_len
                    || raw_pdf[end2 as usize..]
                        .iter()
                        .all(|b| b.is_ascii_whitespace()))
        });

        let parsed_cms = parse_cms_signed_data(&contents_bytes);
        let signing_time =
            pdf_time.or_else(|| parsed_cms.as_ref().and_then(|c| c.signing_time.clone()));
        let certificate = parsed_cms.as_ref().and_then(|c| c.cert.clone());
        let resolved_signer = signer_name.or_else(|| {
            certificate.as_ref().and_then(|c| {
                c.subject
                    .split(", ")
                    .find_map(|p| p.strip_prefix("CN="))
                    .map(ToString::to_string)
            })
        });

        let (integrity_status, integrity_detail) = match (byte_range, &parsed_cms) {
            (None, _) => (
                "corrupt".to_string(),
                "Missing or invalid /ByteRange array.".to_string(),
            ),
            (Some(br), Some(cms)) => {
                if br[0].saturating_add(br[1]) > br[2] || br[2].saturating_add(br[3]) > file_len {
                    (
                        "corrupt".to_string(),
                        "Signature /ByteRange extends past end of file.".to_string(),
                    )
                } else if let (Some(d_oid), Some(md)) =
                    (cms.digest_oid.as_deref(), cms.message_digest.as_deref())
                {
                    match verify_digest_over_range(&raw_pdf, br, d_oid, md) {
                        Some(true) if covers_whole => (
                            "valid_digest".to_string(),
                            "Signed byte-range digest matches. Offline check does not verify CA root trust or RSA/ECDSA signature math.".to_string(),
                        ),
                        Some(true) => (
                            "modified_after_signing".to_string(),
                            "Signed revision digest matches, but bytes were appended after the signature.".to_string(),
                        ),
                        Some(false) => (
                            "modified_after_signing".to_string(),
                            "Bytes inside the signed /ByteRange do not match the signature digest.".to_string(),
                        ),
                        None => (
                            "unverifiable".to_string(),
                            format!(
                                "Digest algorithm ({}) is not supported for offline digest verification.",
                                oid_display_name(d_oid)
                            ),
                        ),
                    }
                } else {
                    (
                        "unverifiable".to_string(),
                        "CMS SignedData parsed, but messageDigest attribute is missing."
                            .to_string(),
                    )
                }
            }
            (Some(_), None) => (
                "unverifiable".to_string(),
                "Signature format is not a recognized CMS/PKCS#7 SignedData blob.".to_string(),
            ),
        };

        results.push(SignatureInfo {
            field_name,
            page,
            signed: true,
            signer_name: resolved_signer,
            reason,
            location,
            contact_info,
            signing_time,
            filter,
            sub_filter,
            byte_range,
            covers_whole_document: covers_whole,
            integrity_status,
            integrity_detail,
            certificate,
        });
    }

    Ok(results)
}
