use lopdf::{Document, Object, Stream, content::Content, content::Operation, dictionary};
use pdf_core::{
    PdfRenderCache, create_sample_pdf, inspect_pdf, protect_pdf, render_page_png,
    requires_password, search_text, unlock_pdf,
};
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
