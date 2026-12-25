use lopdf::{Document, Object, Stream, content::Content, content::Operation, dictionary};
use pdf_core::{
    NormalizedRect, PdfRenderCache, RgbColor, TextEditStyle, create_sample_pdf,
    edit_text_block_styled, inspect_page_elements, inspect_pdf, inspect_signatures, protect_pdf,
    render_page_png, requires_password, search_text, stamp_signature_png_pages, unlock_pdf,
};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Instant;

fn temp_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("paperbat-v114-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir.join(name)
}

fn write_inherited_rotation_pdf(path: &std::path::Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
        "MediaBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
        "Rotate" => 90,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).expect("save inherited rotation pdf");
}

fn write_unicode_pdf(path: &std::path::Path, text_utf16: &str) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let chars: Vec<char> = text_utf16.chars().collect();
    cmap.push_str(&format!("{} beginbfchar\n", chars.len()));
    let mut encoded = Vec::with_capacity(chars.len() * 2);
    for (idx, ch) in chars.iter().enumerate() {
        let code = (idx as u16) + 1;
        encoded.extend_from_slice(&code.to_be_bytes());
        cmap.push_str(&format!("<{:04X}> <{:04X}>\n", code, *ch as u32));
    }
    cmap.push_str("endbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let cmap_id = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
    let descendant_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => "Helvetica",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0,
        },
    });
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => "Helvetica",
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![descendant_id.into()],
        "ToUnicode" => cmap_id,
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(encoded, lopdf::StringFormat::Hexadecimal)],
            ),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).expect("save unicode pdf");
}

#[test]
fn inspect_reports_inherited_rotation_and_swapped_dimensions() {
    let path = temp_path("inherited_rot.pdf");
    write_inherited_rotation_pdf(&path);

    let meta = inspect_pdf(&path).expect("inspect inherited rotation pdf");
    assert_eq!(meta.pages.len(), 1);
    let p = &meta.pages[0];
    assert_eq!(p.rotation, 90);
    assert!((p.width_pt - 800.0).abs() < 0.1, "got {}", p.width_pt);
    assert!((p.height_pt - 600.0).abs() < 0.1, "got {}", p.height_pt);
}

#[test]
fn search_handles_unicode_case_expansion_without_panic() {
    let path = temp_path("unicode_search.pdf");
    write_unicode_pdf(&path, "İSTANBUL GÜNEŞİ ve İstanbul şehirleri");
    let extracted = pdf_core::extract_text(&path, None).expect("extract unicode text");
    assert!(
        extracted.contains("İSTANBUL"),
        "expected extracted unicode text to contain İSTANBUL, got: {extracted:?}"
    );
    let hits = search_text(&path, "güneş").expect("search turkish dotted I context");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].match_count >= 1);
    assert!(!hits[0].snippet.is_empty());
    // Rust lowercases U+0130 ('İ') to "i\u{0307}" (3 UTF-8 bytes vs 2), shifting raw byte offsets.
    let dotted_hits = search_text(&path, "i\u{0307}stanbul").expect("search expanded İ");
    assert_eq!(dotted_hits.len(), 1);
    assert_eq!(dotted_hits[0].match_count, 2);
    assert!(dotted_hits[0].snippet.contains("İSTANBUL"));

    let eszett_path = temp_path("eszett_search.pdf");
    write_unicode_pdf(&eszett_path, "Große Straße in München");
    let hits2 = search_text(&eszett_path, "straße").expect("search eszett");
    assert_eq!(hits2.len(), 1);
    assert!(hits2[0].snippet.contains("Straße"));
}

#[test]
fn encrypted_pdf_reports_password_required_and_metadata() {
    let plain = temp_path("plain_enc.pdf");
    let enc = temp_path("encrypted.pdf");
    let unlocked = temp_path("unlocked.pdf");
    create_sample_pdf(&plain, 2).expect("sample pdf");
    protect_pdf(&plain, "secret123", None, &enc).expect("encrypt pdf");

    assert!(!requires_password(&plain).expect("check plain"));
    assert!(requires_password(&enc).expect("check encrypted"));
    assert!(
        inspect_pdf(&enc)
            .expect("inspect encrypted metadata")
            .encrypted
    );

    assert!(unlock_pdf(&enc, "wrong", &unlocked).is_err());
    unlock_pdf(&enc, "secret123", &unlocked).expect("unlock with valid password");
    assert!(!requires_password(&unlocked).expect("check unlocked"));
    let meta = inspect_pdf(&unlocked).expect("inspect unlocked pdf");
    assert!(!meta.encrypted);
    assert!(meta.page_count >= 1);
}

#[test]
fn render_cache_matches_uncached_invalidates_and_benchmarks() {
    let pdf = temp_path("cache_bench.pdf");
    create_sample_pdf(&pdf, 12).expect("sample pdf");
    let meta = inspect_pdf(&pdf).expect("inspect sample");
    let pages = meta.page_count;

    let uncached_start = Instant::now();
    let mut ref_pngs = Vec::new();
    for p in 1..=pages {
        ref_pngs.push(render_page_png(&pdf, p, 0.5).expect("uncached render"));
    }
    let uncached_ms = uncached_start.elapsed().as_secs_f64() * 1000.0;

    let cache = PdfRenderCache::new();
    let cold_start = Instant::now();
    for p in 1..=pages {
        let got = cache
            .render_page_png(&pdf, p, 0.5)
            .expect("cached cold render");
        assert_eq!(got.png_bytes, ref_pngs[(p - 1) as usize].png_bytes);
    }
    let cold_ms = cold_start.elapsed().as_secs_f64() * 1000.0;

    let hot_start = Instant::now();
    for _ in 0..5 {
        for p in 1..=pages {
            let _ = cache
                .render_page_png(&pdf, p, 0.5)
                .expect("cached hot render");
        }
    }
    let hot_ms = hot_start.elapsed().as_secs_f64() * 1000.0;
    let stats = cache.stats();
    assert_eq!(stats.doc_misses, 1);
    assert_eq!(stats.doc_hits, u64::from(pages.saturating_sub(1)));
    assert_eq!(stats.page_misses, u64::from(pages));
    assert_eq!(stats.page_hits, u64::from(pages) * 5);

    println!(
        "BENCH render ({pages}p @ 0.5x): uncached={uncached_ms:.1}ms, cached_cold={cold_ms:.1}ms, cached_hot_5x={hot_ms:.2}ms"
    );

    // Overwrite with a different PDF to verify automatic invalidation by file size/mtime.
    write_inherited_rotation_pdf(&pdf);
    let invalidated = cache
        .render_page_png(&pdf, 1, 0.5)
        .expect("re-render after overwrite");
    assert_ne!(invalidated.png_bytes, ref_pngs[0].png_bytes);
    let stats2 = cache.stats();
    assert_eq!(stats2.doc_misses, 2);
}

#[test]
fn edit_preserves_size_and_color_under_scaled_ctm_and_fractional_tf() {
    let path = temp_path("scaled_text.pdf");
    let out = temp_path("scaled_text_edited.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Times-Roman",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            // Case 1: 0.02 CTM with Tf=600 -> effective 12pt, custom blue color.
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    0.02.into(),
                    0.into(),
                    0.into(),
                    0.02.into(),
                    0.into(),
                    0.into(),
                ],
            ),
            Operation::new("rg", vec![0.1.into(), 0.25.into(), 0.75.into()]),
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 600.into()]),
            Operation::new("Td", vec![3600.into(), 36000.into()]),
            Operation::new("Tj", vec![Object::string_literal("Scaled CTM line")]),
            Operation::new("ET", vec![]),
            Operation::new("Q", vec![]),
            // Case 2: fractional Tf=0.35 with Tm scale=34 -> effective 11.9pt (must NOT become 34pt).
            Operation::new("q", vec![]),
            Operation::new("rg", vec![0.7.into(), 0.1.into(), 0.1.into()]),
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 0.35.into()]),
            Operation::new(
                "Tm",
                vec![
                    34.into(),
                    0.into(),
                    0.into(),
                    34.into(),
                    72.into(),
                    650.into(),
                ],
            ),
            Operation::new("Tj", vec![Object::string_literal("Fractional Tf line")]),
            Operation::new("ET", vec![]),
            Operation::new("Q", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&path).expect("save scaled text pdf");

    let before = inspect_page_elements(&path, 1).expect("inspect before");
    assert_eq!(before.text_blocks.len(), 2);
    let ctm_block = before
        .text_blocks
        .iter()
        .find(|b| b.text.contains("Scaled CTM"))
        .expect("ctm block");
    let frac_block = before
        .text_blocks
        .iter()
        .find(|b| b.text.contains("Fractional Tf"))
        .expect("frac block");

    assert!(
        (ctm_block.font_size - 12.0).abs() < 0.2,
        "got {}",
        ctm_block.font_size
    );
    assert!(
        (frac_block.font_size - 11.9).abs() < 0.2,
        "got {}",
        frac_block.font_size
    );
    assert!(frac_block.color.r > 0.65 && frac_block.color.g < 0.15);
    assert!(ctm_block.can_reuse_font);

    edit_text_block_styled(
        &path,
        1,
        frac_block.op_index,
        "Updated fractional line",
        &TextEditStyle::default(),
        &out,
    )
    .expect("edit fractional block");

    let after = inspect_page_elements(&out, 1).expect("inspect after");
    let updated = after
        .text_blocks
        .iter()
        .find(|b| b.text.contains("Updated fractional line"))
        .expect("updated block");
    assert!(
        (updated.font_size - 11.9).abs() < 0.2,
        "edited size changed to {}",
        updated.font_size
    );
    assert!(
        updated.color.r > 0.65 && updated.color.g < 0.15,
        "edited color lost: {:?}",
        updated.color
    );
    assert!(updated.x + updated.width < 0.99, "edited text ran off page");
}

#[test]
fn edit_text_styled_supports_family_italic_underline_strikethrough() {
    let path = temp_path("styled_src.pdf");
    let out = temp_path("styled_out.pdf");
    create_sample_pdf(&path, 1).expect("sample pdf");
    let before = inspect_page_elements(&path, 1).expect("inspect");
    let target = &before.text_blocks[0];

    edit_text_block_styled(
        &path,
        1,
        target.op_index,
        "Styled Text Line",
        &TextEditStyle {
            font_size: Some(15.5),
            font_family: Some("mono".to_string()),
            color: Some(RgbColor {
                r: 0.2,
                g: 0.6,
                b: 0.1,
            }),
            bold: Some(true),
            italic: Some(true),
            underline: true,
            strikethrough: true,
            new_x_norm: None,
            new_y_norm: None,
            ..Default::default()
        },
        &out,
    )
    .expect("apply styled edit");

    let after = inspect_page_elements(&out, 1).expect("inspect after");
    let edited = after
        .text_blocks
        .iter()
        .find(|b| b.text.contains("Styled Text Line"))
        .expect("edited line");
    assert_eq!(edited.font_family, "mono");
    assert!(edited.is_bold);
    assert!(edited.is_italic);
    assert!((edited.font_size - 15.5).abs() < 0.2);

    let doc = Document::load(&out).expect("load out");
    let pid = *doc.get_pages().get(&1).expect("page 1");
    let content = doc.get_and_decode_page_content(pid).expect("content");
    let stroke_count = content
        .operations
        .iter()
        .filter(|o| o.operator == "S")
        .count();
    assert!(
        stroke_count >= 2,
        "expected underline and strikethrough strokes, got {stroke_count}"
    );
    let _ = render_page_png(&out, 1, 0.5).expect("render styled pdf");
}

#[test]
fn edit_boxes_do_not_overlap_vertically_in_dense_paragraph() {
    let path = temp_path("dense_para.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal("First dense line here")]),
            Operation::new("Td", vec![0.into(), (-11.0).into()]),
            Operation::new("Tj", vec![Object::string_literal("Second dense line here")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&path).expect("save dense pdf");

    let inspected = inspect_page_elements(&path, 1).expect("inspect");
    assert_eq!(inspected.text_blocks.len(), 2);
    let a = &inspected.text_blocks[0];
    let b = &inspected.text_blocks[1];
    assert!(
        a.y + a.height <= b.y + 0.0005,
        "boxes overlap: a_bottom={} > b_top={}",
        a.y + a.height,
        b.y
    );
}

#[test]
fn stamp_signature_multi_page_shares_xobject() {
    let path = temp_path("multipage_sig_src.pdf");
    let out = temp_path("multipage_sig_out.pdf");
    create_sample_pdf(&path, 3).expect("sample 3p");

    let mut png = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_pixel(40, 20, image::Rgba([20, 40, 140, 255]));
    img.write_to(&mut png, image::ImageFormat::Png)
        .expect("encode png");

    stamp_signature_png_pages(
        &path,
        &[1, 3, 1],
        png.get_ref(),
        NormalizedRect {
            x: 0.6,
            y: 0.8,
            width: 0.25,
            height: 0.08,
        },
        &out,
    )
    .expect("stamp pages 1 and 3");

    let doc = Document::load(&out).expect("load signed");
    let pages = doc.get_pages();
    let p1 = doc.get_and_decode_page_content(pages[&1]).unwrap();
    let p2 = doc.get_and_decode_page_content(pages[&2]).unwrap();
    let p3 = doc.get_and_decode_page_content(pages[&3]).unwrap();
    let has_sig_do = |c: &Content| {
        c.operations.iter().any(|o| {
            o.operator == "Do"
                && o.operands
                    .first()
                    .and_then(|v| v.as_name().ok())
                    .is_some_and(|n| n.starts_with(b"Sig"))
        })
    };
    assert!(has_sig_do(&p1));
    assert!(!has_sig_do(&p2));
    assert!(has_sig_do(&p3));
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xFF) as u8);
    }
    out.extend_from_slice(content);
    out
}

fn der_seq(parts: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    der_tlv(0x30, &body)
}

fn der_set(parts: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    der_tlv(0x31, &body)
}

fn build_fake_cms(digest: &[u8]) -> Vec<u8> {
    // Minimal DER CMS SignedData with a self-signed cert (CN=Alice Tester) and SHA-256 messageDigest.
    let oid_cn = der_tlv(0x06, &[0x55, 0x04, 0x03]);
    let dn = der_seq(&[der_set(&[der_seq(&[
        oid_cn,
        der_tlv(0x0C, b"Alice Tester"),
    ])])]);
    let sha256_oid = der_seq(&[der_tlv(
        0x06,
        &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01],
    )]);
    let rsa_sha256_oid = der_seq(&[der_tlv(
        0x06,
        &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x0B],
    )]);
    let validity = der_seq(&[
        der_tlv(0x17, b"260101000000Z"),
        der_tlv(0x17, b"280101000000Z"),
    ]);
    let tbs = der_seq(&[
        der_tlv(0xA0, &der_tlv(0x02, &[2])),
        der_tlv(0x02, &[0x12, 0x34]),
        rsa_sha256_oid.clone(),
        dn.clone(),
        validity,
        dn,
        der_seq(&[rsa_sha256_oid.clone(), der_tlv(0x03, &[0, 1, 2])]),
    ]);
    let cert = der_seq(&[tbs, rsa_sha256_oid.clone(), der_tlv(0x03, &[0, 9])]);

    let md_attr = der_seq(&[
        der_tlv(
            0x06,
            &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x04],
        ),
        der_set(&[der_tlv(0x04, digest)]),
    ]);
    let signer_info = der_seq(&[
        der_tlv(0x02, &[1]),
        der_seq(&[]),
        sha256_oid.clone(),
        der_tlv(0xA0, &md_attr),
        rsa_sha256_oid,
        der_tlv(0x04, &[0xDE, 0xAD]),
    ]);
    let signed_data = der_seq(&[
        der_tlv(0x02, &[1]),
        der_set(&[sha256_oid]),
        der_seq(&[der_tlv(
            0x06,
            &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x01],
        )]),
        der_tlv(0xA0, &cert),
        der_set(&[signer_info]),
    ]);
    der_seq(&[
        der_tlv(
            0x06,
            &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02],
        ),
        der_tlv(0xA0, &signed_data),
    ])
}

#[test]
fn inspect_signatures_reads_cert_and_verifies_byterange_digest() {
    let path = temp_path("signed_doc.pdf");
    let tampered = temp_path("signed_doc_tampered.pdf");
    let cms_len = build_fake_cms(&[0u8; 32]).len();
    let hex_len = cms_len * 2;
    let placeholder_hex = "0".repeat(hex_len);
    let br_placeholder = "[0000000000 0000000000 0000000000 0000000000]";

    let mut pdf = format!(
        "%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >> endobj\n\
         2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
         3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >> endobj\n\
         4 0 obj << /Type /Annot /Subtype /Widget /FT /Sig /T (SigField1) /P 3 0 R /V 5 0 R /Rect [0 0 100 40] >> endobj\n\
         5 0 obj << /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Reason (Approval) /M (D:20261224083000Z) /ByteRange {br_placeholder} /Contents <{placeholder_hex}> >> endobj\n\
         trailer << /Root 1 0 R >>\n%%EOF\n"
    )
    .into_bytes();

    let contents_lt = pdf.windows(10).position(|w| w == b"/Contents ").unwrap() + 10;
    let contents_gt = contents_lt + 1 + hex_len;
    let br_start = pdf.windows(11).position(|w| w == b"/ByteRange ").unwrap() + 11;
    let br = [
        0usize,
        contents_lt,
        contents_gt + 1,
        pdf.len() - (contents_gt + 1),
    ];
    let br_str = format!("[{:010} {:010} {:010} {:010}]", br[0], br[1], br[2], br[3]);
    assert_eq!(br_str.len(), br_placeholder.len());
    pdf[br_start..br_start + br_str.len()].copy_from_slice(br_str.as_bytes());

    let mut hasher = Sha256::new();
    hasher.update(&pdf[br[0]..br[0] + br[1]]);
    hasher.update(&pdf[br[2]..br[2] + br[3]]);
    let digest = hasher.finalize();
    let cms = build_fake_cms(&digest);
    assert_eq!(cms.len(), cms_len);
    let hex_cms: String = cms.iter().map(|b| format!("{b:02X}")).collect();
    pdf[contents_lt + 1..contents_gt].copy_from_slice(hex_cms.as_bytes());

    std::fs::write(&path, &pdf).expect("write signed pdf");
    let sigs = inspect_signatures(&path).expect("inspect sigs");
    assert_eq!(sigs.len(), 1);
    assert_eq!(sigs[0].field_name, "SigField1");
    assert_eq!(sigs[0].page, Some(1));
    assert_eq!(
        sigs[0].integrity_status, "valid_digest",
        "{}",
        sigs[0].integrity_detail
    );
    assert_eq!(sigs[0].signer_name.as_deref(), Some("Alice Tester"));
    assert_eq!(sigs[0].reason.as_deref(), Some("Approval"));
    let cert = sigs[0].certificate.as_ref().expect("cert present");
    assert!(cert.self_signed);
    assert_eq!(cert.digest_algorithm, "SHA-256");

    let mut modified = pdf;
    modified.extend_from_slice(b"%appended\n");
    std::fs::write(&tampered, &modified).expect("write tampered pdf");
    let sigs_tampered = inspect_signatures(&tampered).expect("inspect tampered");
    assert_eq!(sigs_tampered[0].integrity_status, "modified_after_signing");
}

#[test]
fn centered_alignment_stays_centered_after_edit() {
    let path = temp_path("centered_src.pdf");
    let out = temp_path("centered_out.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Times-Bold",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    // Roughly centered on 595pt wide A4 page (x = 190..405, center ~ 297.5)
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 14.into()]),
            Operation::new("Td", vec![190.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("PENGEMBANGAN PLATFORM")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&path).expect("save centered pdf");

    let before = inspect_page_elements(&path, 1).expect("inspect centered before");
    assert_eq!(before.text_blocks.len(), 1);
    assert_eq!(before.text_blocks[0].detected_align, "center");

    edit_text_block_styled(
        &path,
        1,
        before.text_blocks[0].op_index,
        "PENGEMBANGAN PLATFORM SUMBER",
        &TextEditStyle {
            align: Some("center".to_string()),
            highlight_color: Some(RgbColor {
                r: 1.0,
                g: 0.94,
                b: 0.54,
            }),
            letter_spacing: 0.4,
            line_height: 1.2,
            ..Default::default()
        },
        &out,
    )
    .expect("edit centered line");

    let after = inspect_page_elements(&out, 1).expect("inspect centered after");
    let edited = &after.text_blocks[0];
    let center_norm = edited.x + edited.width * 0.5;
    assert!(
        (center_norm - 0.5).abs() < 0.08,
        "centered text drifted off center: x={} w={} center={}",
        edited.x,
        edited.width,
        center_norm
    );
    render_page_png(&out, 1, 0.5).expect("render edited centered pdf");
}

#[test]
fn word_controls_dot_leaders_and_system_ttf_embedding() {
    let path = temp_path("dot_leader.pdf");
    let out = temp_path("dot_leader_out.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    // Spaced dot-leader run (. . . .) within 4.5em should merge cleanly into one line block.
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![60.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal("Chapter 1")]),
            Operation::new("Td", vec![82.into(), 0.into()]),
            Operation::new("Tj", vec![Object::string_literal(". . . . . .")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&path).expect("save dot leader pdf");

    let before = inspect_page_elements(&path, 1).expect("inspect dot leader");
    assert_eq!(
        before.text_blocks.len(),
        1,
        "expected dot leader merged into 1 block, got {:?}",
        before.text_blocks
    );

    let sys_fonts = pdf_core::list_system_fonts();
    let chosen = sys_fonts
        .first()
        .map(|f| f.family.clone())
        .unwrap_or_else(|| "serif".to_string());
    edit_text_block_styled(
        &path,
        1,
        before.text_blocks[0].op_index,
        "• Chapter 1 … superscript",
        &TextEditStyle {
            font_family: Some(chosen),
            script: Some("sup".to_string()),
            align: Some("right".to_string()),
            highlight_color: Some(RgbColor {
                r: 0.73,
                g: 0.97,
                b: 0.82,
            }),
            underline: true,
            strikethrough: true,
            ..Default::default()
        },
        &out,
    )
    .expect("edit with system font + sup + right + highlight");
    render_page_png(&out, 1, 0.5).expect("render edited pdf with embedded system font");
}

#[test]
fn all_eight_templates_generate_and_render_cleanly() {
    use pdf_core::{TemplateKind, create_template_pdf};
    let specs = [
        ("tpl_invoice.pdf", TemplateKind::Invoice, false),
        ("tpl_resume.pdf", TemplateKind::Resume, false),
        ("tpl_meeting.pdf", TemplateKind::MeetingNotes, false),
        ("tpl_flyer.pdf", TemplateKind::Flyer, false),
        ("tpl_cover_letter.pdf", TemplateKind::CoverLetter, false),
        ("tpl_proposal.pdf", TemplateKind::Proposal, false),
        ("tpl_contract.pdf", TemplateKind::Contract, false),
        ("tpl_certificate.pdf", TemplateKind::Certificate, true),
    ];
    for (fname, kind, expect_landscape) in specs {
        let p = temp_path(fname);
        create_template_pdf(kind, &p).expect("create template pdf");
        let meta = inspect_pdf(&p).expect("inspect template pdf");
        assert_eq!(meta.page_count, 1, "{fname} page count");
        let pg = &meta.pages[0];
        if expect_landscape {
            assert!(pg.width_pt > pg.height_pt, "{fname} should be landscape");
        } else {
            assert!(pg.height_pt > pg.width_pt, "{fname} should be portrait");
        }
        let rendered = render_page_png(&p, 1, 0.4).expect("render template pdf");
        assert!(!rendered.png_bytes.is_empty(), "{fname} empty png");
    }
}

fn find_sig_cm(doc: &Document, page_id: lopdf::ObjectId) -> (f32, f32, f32, f32) {
    let content = doc
        .get_and_decode_page_content(page_id)
        .expect("page content");
    let ops = &content.operations;
    let num = |o: &Object| -> f32 {
        match o {
            Object::Real(f) => *f as f32,
            Object::Integer(i) => *i as f32,
            _ => 0.0,
        }
    };
    for idx in 1..ops.len() {
        if ops[idx].operator == "Do"
            && ops[idx]
                .operands
                .first()
                .and_then(|o| o.as_name().ok())
                .is_some_and(|n| n.starts_with(b"Sig"))
            && ops[idx - 1].operator == "cm"
            && ops[idx - 1].operands.len() == 6
        {
            let m = &ops[idx - 1].operands;
            return (num(&m[0]), num(&m[3]), num(&m[4]), num(&m[5]));
        }
    }
    panic!("signature cm/Do not found");
}

#[test]
fn signature_stamp_preserves_aspect_ratio_and_small_size() {
    let src = temp_path("sig_aspect_src.pdf");
    let out_tall = temp_path("sig_aspect_tall.pdf");
    let out_tiny = temp_path("sig_aspect_tiny.pdf");
    create_sample_pdf(&src, 1).expect("sample pdf");
    let meta = inspect_pdf(&src).expect("inspect sample");
    let page_w = meta.pages[0].width_pt;
    let page_h = meta.pages[0].height_pt;

    let mut png = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_pixel(400, 100, image::Rgba([18, 38, 110, 255]));
    img.write_to(&mut png, image::ImageFormat::Png)
        .expect("encode 4:1 png");

    // 1. Tall box: 4:1 image must keep 4:1 ratio and stay centered inside the box.
    let tall = NormalizedRect {
        x: 0.2,
        y: 0.2,
        width: 0.20,
        height: 0.20,
    };
    stamp_signature_png_pages(&src, &[1], png.get_ref(), tall, &out_tall).expect("stamp tall");
    let doc_tall = Document::load(&out_tall).expect("load tall");
    let pid_tall = doc_tall.get_pages()[&1];
    let (w_pt, h_pt, x_pt, y_pt) = find_sig_cm(&doc_tall, pid_tall);
    let box_w = tall.width * page_w;
    let box_h = tall.height * page_h;
    assert!(
        (w_pt / h_pt - 4.0).abs() < 0.05,
        "aspect broke: {w_pt}x{h_pt}"
    );
    assert!(w_pt <= box_w + 0.1 && h_pt <= box_h + 0.1);
    let expected_y = (page_h - tall.y * page_h - box_h) + (box_h - h_pt) * 0.5;
    assert!((x_pt - tall.x * page_w).abs() < 0.5);
    assert!((y_pt - expected_y).abs() < 0.5);

    // 2. Tiny box: must NOT be inflated beyond requested 0.02 x 0.01 bounds.
    let tiny = NormalizedRect {
        x: 0.1,
        y: 0.1,
        width: 0.02,
        height: 0.01,
    };
    stamp_signature_png_pages(&src, &[1], png.get_ref(), tiny, &out_tiny).expect("stamp tiny");
    let doc_tiny = Document::load(&out_tiny).expect("load tiny");
    let pid_tiny = doc_tiny.get_pages()[&1];
    let (tw, th, _, _) = find_sig_cm(&doc_tiny, pid_tiny);
    assert!((tw / th - 4.0).abs() < 0.05, "tiny aspect broke: {tw}x{th}");
    assert!(tw <= tiny.width * page_w + 0.1, "tiny width inflated: {tw}");
    assert!(
        th <= tiny.height * page_h + 0.1,
        "tiny height inflated: {th}"
    );
}

#[test]
fn small_stamp_respects_requested_box_dimensions() {
    let src = temp_path("small_stamp_src.pdf");
    let out = temp_path("small_stamp_out.pdf");
    create_sample_pdf(&src, 1).expect("sample pdf");
    let meta = inspect_pdf(&src).expect("inspect");
    let page_w = meta.pages[0].width_pt;
    let page_h = meta.pages[0].height_pt;

    let rect = NormalizedRect {
        x: 0.3,
        y: 0.2,
        width: 0.08,
        height: 0.03,
    };
    pdf_core::add_stamp(
        &src,
        1,
        "OK",
        rect,
        RgbColor {
            r: 0.1,
            g: 0.6,
            b: 0.2,
        },
        &out,
    )
    .expect("add small stamp");

    let doc = Document::load(&out).expect("load stamped");
    let pid = doc.get_pages()[&1];
    let content = doc.get_and_decode_page_content(pid).expect("content");
    let max_hw = (rect.width * page_w) * 0.5 + 1.0;
    let max_hh = (rect.height * page_h) * 0.5 + 1.0;
    let mut found_stamp_path = false;
    let mut in_stamp = false;
    for op in &content.operations {
        if op.operator == "cm" && op.operands.len() == 6 {
            let a = match &op.operands[0] {
                Object::Real(f) => *f as f32,
                Object::Integer(i) => *i as f32,
                _ => 1.0,
            };
            if (a - (-6.5_f32).to_radians().cos()).abs() < 0.01 {
                in_stamp = true;
            }
        } else if in_stamp && matches!(op.operator.as_str(), "m" | "l") && op.operands.len() == 2 {
            let x = match &op.operands[0] {
                Object::Real(f) => *f as f32,
                Object::Integer(i) => *i as f32,
                _ => 0.0,
            };
            let y = match &op.operands[1] {
                Object::Real(f) => *f as f32,
                Object::Integer(i) => *i as f32,
                _ => 0.0,
            };
            found_stamp_path = true;
            assert!(x.abs() <= max_hw, "stamp x exceeded box: {x} > {max_hw}");
            assert!(y.abs() <= max_hh, "stamp y exceeded box: {y} > {max_hh}");
        }
    }
    assert!(found_stamp_path, "stamp path ops not found");
    render_page_png(&out, 1, 0.5).expect("render small stamp");
}

#[test]
fn add_text_center_and_right_anchor_to_clicked_x() {
    let src = temp_path("text_anchor_src.pdf");
    let out_center = temp_path("text_anchor_center.pdf");
    let out_right = temp_path("text_anchor_right.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! {},
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&src).expect("save blank page");

    pdf_core::add_text_annotation_rich(
        &src,
        1,
        "Centered Note",
        0.25,
        0.20,
        11.0,
        "sans",
        false,
        false,
        false,
        false,
        RgbColor::default(),
        &pdf_core::AddTextOptions {
            align: Some("center".to_string()),
            ..Default::default()
        },
        &out_center,
    )
    .expect("add centered note");

    let center_el = inspect_page_elements(&out_center, 1).expect("inspect center");
    assert_eq!(center_el.text_blocks.len(), 1);
    let cb = &center_el.text_blocks[0];
    let center_x = cb.x + cb.width * 0.5;
    assert!(
        (center_x - 0.25).abs() < 0.06,
        "centered text drifted to {center_x} instead of 0.25 (x={}, w={})",
        cb.x,
        cb.width
    );

    pdf_core::add_text_annotation_rich(
        &src,
        1,
        "Right Note",
        0.45,
        0.35,
        11.0,
        "sans",
        false,
        false,
        false,
        false,
        RgbColor::default(),
        &pdf_core::AddTextOptions {
            align: Some("right".to_string()),
            ..Default::default()
        },
        &out_right,
    )
    .expect("add right note");

    let right_el = inspect_page_elements(&out_right, 1).expect("inspect right");
    assert_eq!(right_el.text_blocks.len(), 1);
    let rb = &right_el.text_blocks[0];
    let right_edge = rb.x + rb.width;
    assert!(
        (right_edge - 0.45).abs() < 0.06,
        "right text drifted to {right_edge} instead of 0.45 (x={}, w={})",
        rb.x,
        rb.width
    );
}

#[test]
fn fill_form_fields_generates_sized_appearance_stream() {
    let src = temp_path("form_ap_src.pdf");
    let out = temp_path("form_ap_out.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! {},
        "Contents" => content_id,
    });
    let field_id = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("FullName"),
        "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
        "Rect" => vec![50.into(), 700.into(), 250.into(), 724.into()],
        "P" => page_id,
    });
    doc.get_object_mut(page_id)
        .unwrap()
        .as_dict_mut()
        .unwrap()
        .set("Annots", vec![Object::Reference(field_id)]);
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "AcroForm" => dictionary! {
            "Fields" => vec![Object::Reference(field_id)],
        },
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&src).expect("save form pdf");

    let mut values = std::collections::HashMap::new();
    values.insert("FullName".to_string(), "Jane Doe".to_string());
    let updated = pdf_core::fill_form_fields(&src, &values, &out).expect("fill form");
    assert_eq!(updated, 1);

    let filled = Document::load(&out).expect("load filled");
    let fdict = filled.get_dictionary(field_id).expect("field dict");
    let ap_ref = fdict
        .get(b"AP")
        .expect("AP dict present")
        .as_dict()
        .expect("AP is dict")
        .get(b"N")
        .expect("AP /N present")
        .as_reference()
        .expect("AP /N is ref");
    let ap_stream = filled.get_object(ap_ref).unwrap().as_stream().unwrap();
    let ap_content = Content::decode(&ap_stream.content).expect("decode AP stream");
    let tf_size = ap_content
        .operations
        .iter()
        .find(|o| o.operator == "Tf")
        .map(|o| match &o.operands[1] {
            Object::Real(f) => *f as f32,
            Object::Integer(i) => *i as f32,
            _ => 0.0,
        })
        .expect("Tf op in AP stream");
    assert!(
        (5.0..=14.0).contains(&tf_size),
        "AP font size out of range: {tf_size}"
    );
    render_page_png(&out, 1, 0.5).expect("render filled form");
}

#[test]
fn arabic_text_edits_keep_the_original_font_encoding_and_arabic_indic_digits() {
    let src = temp_path("arabic_orig_src.pdf");
    let out_edit = temp_path("arabic_orig_edit.pdf");
    let out_rep = temp_path("arabic_orig_rep.pdf");

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let cmap = "\
/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Adobe-Identity-UCS def
/CMapType 2 def
1 begincodespacerange
<0000> <FFFF>
endcodespacerange
9 beginbfchar
<0001> <0645>
<0002> <0631>
<0003> <062D>
<0004> <0628>
<0005> <0627>
<0006> <0020>
<0007> <0661>
<0008> <0662>
<0009> <0663>
endbfchar
endcmap
CMapName currentdict /CMap defineresource pop
end
end
";
    let tounicode_id = doc.add_object(Stream::new(dictionary! {}, cmap.as_bytes().to_vec()));
    let cid_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => "TestArabic",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0i64,
        },
        "DW" => 600i64,
    });
    let type0_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => "TestArabic",
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![cid_font_id.into()],
        "ToUnicode" => tounicode_id,
    });
    let raw_bytes: Vec<u8> = (1u16..=9u16).flat_map(|c| c.to_be_bytes()).collect();
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["FAr".into(), 14.into()]),
            Operation::new(
                "Tm",
                vec![
                    1.into(),
                    0.into(),
                    0.into(),
                    1.into(),
                    72.into(),
                    720.into(),
                ],
            ),
            Operation::new(
                "Tj",
                vec![Object::String(raw_bytes, lopdf::StringFormat::Hexadecimal)],
            ),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! {
            "Font" => dictionary! {
                "FAr" => type0_id,
            },
        },
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&src).expect("save arabic type0 pdf");

    let before = inspect_page_elements(&src, 1).expect("inspect arabic page");
    assert_eq!(before.text_blocks.len(), 1);
    let blk = &before.text_blocks[0];
    assert!(
        blk.text.contains("مرحبا") && blk.text.contains("١٢٣"),
        "unexpected decoded Arabic text: {:?}",
        blk.text
    );

    edit_text_block_styled(
        &src,
        1,
        blk.op_index,
        "مرحب ١٢٣",
        &TextEditStyle::default(),
        &out_edit,
    )
    .expect("edit arabic block with original font");

    let edited_doc = Document::load(&out_edit).expect("load edited arabic");
    let pid = *edited_doc.get_pages().get(&1).expect("page 1");
    let fonts = edited_doc.get_page_fonts(pid).expect("page fonts");
    assert!(fonts.contains_key(b"FAr".as_slice()));
    assert!(
        !fonts.keys().any(|k| k.starts_with(b"PBUniFallback")),
        "should reuse original FAr font when glyphs exist in ToUnicode"
    );
    let extracted =
        pdf_core::extract_text(&out_edit, Some(&[1][..])).expect("extract edited arabic");
    assert!(
        extracted.contains("مرحب") && extracted.contains("١٢٣"),
        "Arabic edit lost characters or Arabic-Indic digits: {extracted:?}"
    );

    let hits = pdf_core::find_and_replace_text(&src, "مرحبا", "مرحب", Some(1), &out_rep)
        .expect("replace arabic in original font");
    assert_eq!(hits, 1);
    let rep_doc = Document::load(&out_rep).expect("load replaced arabic");
    let rpid = *rep_doc.get_pages().get(&1).expect("page 1");
    let rfonts = rep_doc.get_page_fonts(rpid).expect("rep fonts");
    assert!(rfonts.contains_key(b"FAr".as_slice()));
    assert!(!rfonts.keys().any(|k| k.starts_with(b"PBUniFallback")));
    let rep_text =
        pdf_core::extract_text(&out_rep, Some(&[1][..])).expect("extract replaced arabic");
    assert!(
        rep_text.contains("مرحب") && rep_text.contains("١٢٣"),
        "Arabic replace lost characters or Arabic-Indic digits: {rep_text:?}"
    );
}

#[test]
fn arabic_replacements_use_pure_rust_embedded_system_font_when_source_lacks_glyphs() {
    let src = temp_path("arabic_fallback_src.pdf");
    let out_rep = temp_path("arabic_fallback_rep.pdf");
    let out_edit = temp_path("arabic_fallback_edit.pdf");
    create_sample_pdf(&src, 1).expect("sample pdf");

    let before = inspect_page_elements(&src, 1).expect("inspect sample");
    let first_word = before.text_blocks[0]
        .text
        .split_whitespace()
        .next()
        .expect("first word")
        .to_string();

    let hits = pdf_core::find_and_replace_text(&src, &first_word, "فاتورة ٢٠٢٦", Some(1), &out_rep)
        .expect("replace latin with arabic using embedded system font");
    assert!(hits >= 1);

    let doc = Document::load(&out_rep).expect("load fallback pdf");
    let pid = *doc.get_pages().get(&1).expect("page 1");
    let fonts = doc.get_page_fonts(pid).expect("fonts");
    let (fb_key, fb_dict) = fonts
        .iter()
        .find(|(k, _)| k.starts_with(b"PBUniFallback"))
        .expect("embedded PBUniFallback Type0 font missing");
    assert_eq!(
        fb_dict.get(b"Subtype").and_then(Object::as_name).ok(),
        Some(b"Type0".as_slice())
    );
    assert_eq!(
        fb_dict.get(b"Encoding").and_then(Object::as_name).ok(),
        Some(b"Identity-H".as_slice())
    );
    assert!(fb_dict.has(b"ToUnicode"), "ToUnicode stream missing");
    let desc_id = fb_dict.get(b"DescendantFonts").unwrap().as_array().unwrap()[0]
        .as_reference()
        .unwrap();
    let cid_dict = doc.get_dictionary(desc_id).expect("CIDFontType2 dict");
    assert!(cid_dict.has(b"CIDToGIDMap"));
    assert!(cid_dict.has(b"W"));
    let fd_id = cid_dict
        .get(b"FontDescriptor")
        .unwrap()
        .as_reference()
        .unwrap();
    assert!(doc.get_dictionary(fd_id).unwrap().has(b"FontFile2"));
    assert!(!fb_key.is_empty());

    let extracted =
        pdf_core::extract_text(&out_rep, Some(&[1][..])).expect("extract fallback text");
    assert!(
        extracted.contains("فاتورة") && extracted.contains("٢٠٢٦"),
        "expected logical Arabic + Arabic-Indic digits, got: {extracted:?}"
    );
    render_page_png(&out_rep, 1, 0.75).expect("render fallback arabic pdf");

    edit_text_block_styled(
        &src,
        1,
        before.text_blocks[0].op_index,
        "السلام عليكم ١٢٣ پ",
        &TextEditStyle::default(),
        &out_edit,
    )
    .expect("edit block to arabic with fallback font");
    let edited_text =
        pdf_core::extract_text(&out_edit, Some(&[1][..])).expect("extract edited arabic");
    assert!(
        edited_text.contains("السلام") && edited_text.contains("١٢٣") && edited_text.contains("پ"),
        "expected logical Arabic + Persian + Arabic-Indic edit output, got: {edited_text:?}"
    );
    let rendered = render_page_png(&out_edit, 1, 1.0).expect("render edited arabic pdf");
    let img = image::load_from_memory_with_format(&rendered.png_bytes, image::ImageFormat::Png)
        .expect("decode fallback render")
        .to_rgba8();
    assert!(
        img.pixels()
            .any(|p| p[3] > 0 && (p[0] < 240 || p[1] < 240 || p[2] < 240)),
        "Arabic fallback text should render visible pixels"
    );
}

#[test]
fn watermark_autofits_long_text_without_clipping() {
    let src = temp_path("wm_src.pdf");
    let out = temp_path("wm_out.pdf");
    create_sample_pdf(&src, 1).expect("sample pdf");

    let long_wm = "CONFIDENTIAL INTERNAL DRAFT DO NOT DISTRIBUTE EXTERNALLY";
    let count = pdf_core::add_watermark(&src, long_wm, 0.25, 72.0, &out).expect("add watermark");
    assert_eq!(count, 1);

    let doc = Document::load(&out).expect("load watermarked");
    let pid = *doc.get_pages().get(&1).expect("page 1");
    let content = doc.get_and_decode_page_content(pid).expect("content");
    let wm_tf = content
        .operations
        .iter()
        .rev()
        .find(|o| o.operator == "Tf")
        .map(|o| match &o.operands[1] {
            Object::Real(f) => *f as f32,
            Object::Integer(i) => *i as f32,
            _ => 0.0,
        })
        .expect("watermark Tf");
    assert!(
        (14.0..50.0).contains(&wm_tf),
        "long watermark was not auto-fitted: {wm_tf}"
    );
    render_page_png(&out, 1, 0.5).expect("render watermarked pdf");
}

#[test]
fn replace_pdf_image_preserves_alpha_and_inherited_resources() {
    let src = temp_path("rep_img_src.pdf");
    let png_path = temp_path("rep_img_alpha.png");
    let jpg_path = temp_path("rep_img_opaque.jpg");
    let out_png = temp_path("rep_img_out_png.pdf");
    let out_jpg = temp_path("rep_img_out_jpg.pdf");

    // Save a 16x16 PNG with transparent pixels and a 16x16 opaque JPEG.
    let rgba = image::RgbaImage::from_fn(16, 16, |x, y| {
        if x < 8 && y < 8 {
            image::Rgba([220, 40, 40, 0])
        } else {
            image::Rgba([40, 120, 220, 255])
        }
    });
    rgba.save(&png_path).expect("save alpha png");
    let rgb = image::RgbImage::from_pixel(16, 16, image::Rgb([30, 160, 80]));
    rgb.save(&jpg_path).expect("save opaque jpg");

    // Put /Resources with /XObject /Im1 on the parent /Pages node (inherited, not on the Page dict).
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let img_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 2i64,
            "Height" => 2i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8i64,
            "Filter" => "FlateDecode",
        },
        vec![
            0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x0D, 0x00, 0x01,
        ],
    ));
    let content = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    100.into(),
                    0.into(),
                    0.into(),
                    100.into(),
                    50.into(),
                    650.into(),
                ],
            ),
            Operation::new("Do", vec!["Im1".into()]),
            Operation::new("Q", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
            "Resources" => dictionary! {
                "XObject" => dictionary! {
                    "Im1" => img_id,
                },
            },
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&src).expect("save inherited image pdf");

    pdf_core::replace_pdf_image(&src, 1, "Im1", &png_path, &out_png)
        .expect("replace inherited image with alpha png");
    let after_png = Document::load(&out_png).expect("load png pdf");
    let png_stream = after_png.get_object(img_id).unwrap().as_stream().unwrap();
    assert!(
        png_stream.dict.has(b"SMask"),
        "transparent PNG replacement must preserve alpha via /SMask"
    );
    assert_eq!(
        png_stream
            .dict
            .get(b"Filter")
            .and_then(Object::as_name)
            .ok(),
        Some(b"FlateDecode".as_slice())
    );
    render_page_png(&out_png, 1, 0.5).expect("render alpha replacement");

    pdf_core::replace_pdf_image(&out_png, 1, "Im1", &jpg_path, &out_jpg)
        .expect("replace alpha png with opaque jpg");
    let after_jpg = Document::load(&out_jpg).expect("load jpg pdf");
    let jpg_stream = after_jpg.get_object(img_id).unwrap().as_stream().unwrap();
    assert!(
        !jpg_stream.dict.has(b"SMask"),
        "opaque JPEG replacement must drop stale /SMask"
    );
    assert_eq!(
        jpg_stream
            .dict
            .get(b"Filter")
            .and_then(Object::as_name)
            .ok(),
        Some(b"DCTDecode".as_slice())
    );
    render_page_png(&out_jpg, 1, 0.5).expect("render jpg replacement");
}

#[test]
fn page_level_alignment_works_for_asymmetric_margins_and_explicit_align() {
    let src = temp_path("asym_align_src.pdf");
    let out_auto = temp_path("asym_align_auto.pdf");
    let out_center = temp_path("asym_align_center.pdf");
    let out_left = temp_path("asym_align_left.pdf");
    let out_right = temp_path("asym_align_right.pdf");

    // A4 (595pt wide) with asymmetric 4cm (~113pt) left / 3cm (~85pt) right margins -> col [113, 510], mid = 311.5pt.
    let col_l = 113.0_f32;
    let col_r = 510.0_f32;
    let col_mid = (col_l + col_r) * 0.5;
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Times-Bold",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            // Body line spanning asymmetric margins [113, 510].
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![col_l.into(), 500.into()]),
            Operation::new(
                "Tj",
                vec![Object::string_literal(
                    "Body paragraph text spanning from left four cm binding margin to right edge",
                )],
            ),
            Operation::new("ET", vec![]),
            // Short title centered on the asymmetric column (~311.5pt).
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 14.into()]),
            Operation::new("Td", vec![235.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("PROPOSAL SKRIPSI")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&src).expect("save asymmetric margin pdf");

    let before = inspect_page_elements(&src, 1).expect("inspect asymmetric page");
    let body_block = before
        .text_blocks
        .iter()
        .find(|b| b.text.contains("Body paragraph"))
        .expect("body block");
    let title_block = before
        .text_blocks
        .iter()
        .find(|b| b.text.contains("PROPOSAL SKRIPSI"))
        .expect("title block");
    assert_eq!(title_block.detected_align, "center");
    let expected_l = body_block.pdf_x;
    let expected_r = (body_block.x + body_block.width) * 595.0;

    // 1. Extending centered title without explicit override keeps it centered on column mid.
    edit_text_block_styled(
        &src,
        1,
        title_block.op_index,
        "PROPOSAL SKRIPSI UNIVERSITAS NEGERI MALANG",
        &TextEditStyle::default(),
        &out_auto,
    )
    .expect("auto-centered title edit");
    let after_auto = inspect_page_elements(&out_auto, 1).expect("inspect auto");
    let auto_t = after_auto
        .text_blocks
        .iter()
        .find(|b| b.text.contains("PROPOSAL SKRIPSI"))
        .expect("edited auto title");
    let auto_mid = (auto_t.x + auto_t.width * 0.5) * 595.0;
    assert!(
        (auto_mid - col_mid).abs() <= 16.0,
        "auto-centered title drifted off column center: got {auto_mid}, expected ~{col_mid}"
    );

    // 2. Explicit Center aligns across the page column.
    edit_text_block_styled(
        &src,
        1,
        title_block.op_index,
        "TITLE CENTER",
        &TextEditStyle {
            align: Some("center".to_string()),
            ..Default::default()
        },
        &out_center,
    )
    .expect("explicit center");
    let after_c = inspect_page_elements(&out_center, 1).expect("inspect center");
    let ct = after_c
        .text_blocks
        .iter()
        .find(|b| b.text.contains("TITLE CENTER"))
        .expect("centered title");
    let c_mid = (ct.x + ct.width * 0.5) * 595.0;
    let expected_mid = (expected_l + expected_r) * 0.5;
    assert!(
        (c_mid - expected_mid).abs() <= 8.0,
        "explicit center missed column mid: got {c_mid}, expected {expected_mid}"
    );

    // 3. Explicit Left snaps to the page left margin.
    edit_text_block_styled(
        &src,
        1,
        title_block.op_index,
        "TITLE LEFT",
        &TextEditStyle {
            align: Some("left".to_string()),
            ..Default::default()
        },
        &out_left,
    )
    .expect("explicit left");
    let after_l = inspect_page_elements(&out_left, 1).expect("inspect left");
    let lt = after_l
        .text_blocks
        .iter()
        .find(|b| b.text.contains("TITLE LEFT"))
        .expect("left title");
    assert!(
        (lt.pdf_x - expected_l).abs() <= 4.0,
        "explicit left missed column left margin: got {}, expected {}",
        lt.pdf_x,
        expected_l
    );

    // 4. Explicit Right snaps right edge to the page right margin.
    edit_text_block_styled(
        &src,
        1,
        title_block.op_index,
        "TITLE RIGHT",
        &TextEditStyle {
            align: Some("right".to_string()),
            ..Default::default()
        },
        &out_right,
    )
    .expect("explicit right");
    let after_r = inspect_page_elements(&out_right, 1).expect("inspect right");
    let rt = after_r
        .text_blocks
        .iter()
        .find(|b| b.text.contains("TITLE RIGHT"))
        .expect("right title");
    let right_edge = (rt.x + rt.width) * 595.0;
    assert!(
        (right_edge - expected_r).abs() <= 8.0,
        "explicit right missed column right margin: got {right_edge}, expected {expected_r}"
    );
}

#[test]
fn insert_file_pages_after_supports_pdf_image_and_docx() {
    let base_pdf = temp_path("ins_base.pdf");
    let extra_pdf = temp_path("ins_extra.pdf");
    let img_path = temp_path("ins_page.png");
    let docx_src_pdf = temp_path("ins_docx_src.pdf");
    let docx_path = temp_path("ins_page.docx");
    let out_after_pdf = temp_path("ins_out_pdf.pdf");
    let out_prepend_img = temp_path("ins_out_img.pdf");
    let out_append_docx = temp_path("ins_out_docx.pdf");

    create_sample_pdf(&base_pdf, 2).expect("base 2p");
    create_sample_pdf(&extra_pdf, 2).expect("extra 2p");
    let img = image::RgbaImage::from_pixel(120, 160, image::Rgba([28, 92, 168, 255]));
    img.save(&img_path).expect("save png");
    create_sample_pdf(&docx_src_pdf, 1).expect("docx src 1p");
    pdf_core::export_to_docx(&docx_src_pdf, &docx_path).expect("export minimal docx");

    // 1. Insert 2-page PDF after page 1 -> 4 pages: [base p1, extra p1, extra p2, base p2]
    let n1 = pdf_core::insert_file_pages_after(&base_pdf, &extra_pdf, 1, &out_after_pdf)
        .expect("ins pdf");
    assert_eq!(n1, 2);
    let m1 = inspect_pdf(&out_after_pdf).expect("inspect out_after_pdf");
    assert_eq!(m1.page_count, 4);
    let p1 = pdf_core::extract_text(&out_after_pdf, Some(&[1])).expect("t1");
    let p2 = pdf_core::extract_text(&out_after_pdf, Some(&[2])).expect("t2");
    let p3 = pdf_core::extract_text(&out_after_pdf, Some(&[3])).expect("t3");
    let p4 = pdf_core::extract_text(&out_after_pdf, Some(&[4])).expect("t4");
    assert!(p1.contains("Page 1 of 2"), "unexpected p1: {p1}");
    assert!(p2.contains("Page 1 of 2"), "unexpected p2: {p2}");
    assert!(p3.contains("Page 2 of 2"), "unexpected p3: {p3}");
    assert!(p4.contains("Page 2 of 2"), "unexpected p4: {p4}");
    render_page_png(&out_after_pdf, 2, 0.4).expect("render inserted pdf page");

    // 2. Prepend PNG image before page 1 (after=0) -> 5 pages
    let n2 = pdf_core::insert_file_pages_after(&out_after_pdf, &img_path, 0, &out_prepend_img)
        .expect("prepend png");
    assert_eq!(n2, 1);
    assert_eq!(inspect_pdf(&out_prepend_img).expect("m2").page_count, 5);
    render_page_png(&out_prepend_img, 1, 0.4).expect("render prepended image page");

    // 3. Append Word .docx at the end (after=99 clamped) -> 6 pages
    let n3 = pdf_core::insert_file_pages_after(&out_prepend_img, &docx_path, 99, &out_append_docx)
        .expect("append docx");
    assert_eq!(n3, 1);
    assert_eq!(inspect_pdf(&out_append_docx).expect("m3").page_count, 6);
    render_page_png(&out_append_docx, 6, 0.4).expect("render appended docx page");
}
