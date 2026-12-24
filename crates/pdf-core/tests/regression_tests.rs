//! Regressions around page inheritance, accented text, overlay placement and form fields.

use image::ImageFormat;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use pdf_core::{
    CompressOptions, CompressPreset, CropMargins, HeaderFooterConfig, NormPoint, NormalizedRect,
    RgbColor, add_freehand_ink, add_header_footer_bates, add_highlight_rect, add_redact_rect,
    add_sticky_note, add_text_annotation, add_watermark, compress_pdf, crop_pages, extract_text,
    fill_form_fields, insert_blank_page, list_form_fields, merge_pdfs, render_page_png,
    rotate_pages, split_pdf, stamp_signature_png, update_metadata,
};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const RED: RgbColor = RgbColor {
    r: 1.0,
    g: 0.0,
    b: 0.0,
};
const SPANISH: &str = "Año ñandú ¿Qué?";

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pb_regress_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One-page PDF whose attributes (size, resources...) live in the parent `Pages` node.
fn inherited_pdf(path: &Path, text: &str, extra: Dictionary) {
    let mut doc = Document::with_version("1.7");
    // Object 1 on purpose: the first ids are the ones a merge may overwrite.
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let content = format!("BT /F1 12 Tf 20 100 Td ({text}) Tj ET");
    let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
    });
    let mut node = dictionary! {
        "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        "MediaBox" => vec![0.into(), 0.into(), 300.into(), 200.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    };
    node.extend(&extra);
    doc.objects.insert(pages, node.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn render(path: &Path, page: u32) -> image::RgbaImage {
    let png = render_page_png(path, page, 1.0).unwrap().png_bytes;
    image::load_from_memory_with_format(&png, ImageFormat::Png)
        .unwrap()
        .to_rgba8()
}

fn has_ink(img: &image::RgbaImage) -> bool {
    img.pixels().any(|p| p.0[0] < 128)
}

fn is_reddish(img: &image::RgbaImage, x: f32, y: f32) -> bool {
    let p = img
        .get_pixel(
            (x * (img.width() - 1) as f32) as u32,
            (y * (img.height() - 1) as f32) as u32,
        )
        .0;
    p[0] > 180 && p[1] < 200 && p[2] < 200
}

#[test]
fn merging_keeps_fonts_size_and_rotation() {
    let d = dir("merge");
    let (a, b, out) = (d.join("a.pdf"), d.join("b.pdf"), d.join("out.pdf"));
    inherited_pdf(&a, "FIRST", dictionary! {});
    inherited_pdf(&b, "SECOND", dictionary! { "Rotate" => 90 });
    assert_eq!(merge_pdfs(&[a, b], &out).unwrap(), 2);
    let (first, second) = (render(&out, 1), render(&out, 2));
    assert_eq!(first.dimensions(), (300, 200));
    assert_eq!(second.dimensions(), (200, 300));
    assert!(has_ink(&first) && has_ink(&second));
    assert!(extract_text(&out, Some(&[1])).unwrap().contains("FIRST"));
    assert!(extract_text(&out, Some(&[2])).unwrap().contains("SECOND"));
}

#[test]
fn reordering_and_blank_pages_keep_inherited_rotation_and_crop() {
    let d = dir("reorder");
    let input = d.join("in.pdf");
    let crop = vec![0.into(), 50.into(), 300.into(), 150.into()];
    inherited_pdf(
        &input,
        "TEXT",
        dictionary! { "Rotate" => 90, "CropBox" => crop },
    );
    let out = d.join("out.pdf");
    split_pdf(&input, "1", &out).unwrap();
    assert_eq!(render(&out, 1).dimensions(), (100, 300));
    insert_blank_page(&input, 1, &out).unwrap();
    assert_eq!(render(&out, 1).dimensions(), (100, 300));
    rotate_pages(&input, None, 90, &out).unwrap();
    assert_eq!(render(&out, 1).dimensions(), (300, 100));
}

#[test]
fn accented_text_is_written_correctly() {
    let d = dir("accents");
    let input = d.join("in.pdf");
    inherited_pdf(&input, "x", dictionary! {});
    let out = d.join("out.pdf");
    let check = |what: &str| {
        let text = extract_text(&out, None).unwrap();
        assert!(text.contains(SPANISH), "{what}: {text:?}");
    };
    add_text_annotation(&input, 1, SPANISH, 0.1, 0.1, 12.0, RED, &out).unwrap();
    check("text");
    add_watermark(&input, SPANISH, 0.3, 20.0, &out).unwrap();
    check("watermark");
    let cfg = HeaderFooterConfig {
        header_text: Some(SPANISH.into()),
        footer_text: None,
        include_page_numbers: false,
        bates_prefix: None,
        bates_start: 1,
        font_size: 9.0,
    };
    add_header_footer_bates(&input, &cfg, &out).unwrap();
    check("header");

    update_metadata(&input, Some(SPANISH), None, None, None, &out).unwrap();
    let doc = Document::load(&out).unwrap();
    let info = doc
        .trailer
        .get(b"Info")
        .and_then(Object::as_reference)
        .unwrap();
    let title = doc.get_dictionary(info).unwrap().get(b"Title").unwrap();
    assert_eq!(lopdf::decode_text_string(title).unwrap(), SPANISH);

    add_sticky_note(&input, 1, "José", SPANISH, 0.5, 0.5, &out).unwrap();
    let doc = Document::load(&out).unwrap();
    let note = doc
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .find(|d| d.has(b"Contents") && d.has(b"Rect"))
        .unwrap();
    let text = |key: &[u8]| lopdf::decode_text_string(note.get(key).unwrap()).unwrap();
    assert_eq!(
        (text(b"Contents"), text(b"T")),
        (SPANISH.into(), "José".into())
    );
}

#[test]
fn overlays_land_where_the_user_clicked() {
    let area = NormalizedRect {
        x: 0.1,
        y: 0.1,
        width: 0.3,
        height: 0.3,
    };
    let mut png = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    for rotate in [0, 90, 180, 270] {
        let d = dir(&format!("overlay{rotate}"));
        let input = d.join("in.pdf");
        let crop = vec![100.into(), 60.into(), 280.into(), 180.into()];
        inherited_pdf(
            &input,
            "",
            dictionary! { "Rotate" => rotate, "CropBox" => crop },
        );
        let out = d.join("out.pdf");
        let check = |what: &str| {
            let img = render(&out, 1);
            assert!(is_reddish(&img, 0.25, 0.25), "{what}, rotation {rotate}");
            for (x, y) in [(0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                assert!(!is_reddish(&img, x, y), "{what}, rotation {rotate}");
            }
        };
        add_highlight_rect(&input, 1, area, RED, &out).unwrap();
        check("highlight");
        stamp_signature_png(&input, 1, png.get_ref(), area, &out).unwrap();
        check("signature");
        let stroke: Vec<NormPoint> = [0.2, 0.3].map(|x| NormPoint { x, y: 0.25 }).to_vec();
        add_freehand_ink(&input, 1, &[stroke], 8.0, RED, &out).unwrap();
        check("ink");
        let text = "MMMM";
        add_text_annotation(&input, 1, text, 0.1, 0.18, 24.0, RED, &out).unwrap();
        let img = render(&out, 1);
        let reds: Vec<(u32, u32)> = img
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0[0] > 200 && p.0[1] < 80)
            .map(|(x, y, _)| (x, y))
            .collect();
        let span = |v: Vec<u32>| v.iter().max().unwrap() - v.iter().min().unwrap();
        assert!(!reds.is_empty(), "text, rotation {rotate}");
        let wide = span(reds.iter().map(|p| p.0).collect());
        let tall = span(reds.iter().map(|p| p.1).collect());
        assert!(wide > tall, "text is upright, rotation {rotate}");
    }
}

#[test]
fn cropping_a_rotated_page_uses_the_displayed_sides() {
    let d = dir("crop");
    let input = d.join("in.pdf");
    inherited_pdf(&input, "", dictionary! { "Rotate" => 90 });
    let marked = d.join("marked.pdf");
    let left = NormalizedRect {
        x: 0.0,
        y: 0.0,
        width: 0.2,
        height: 1.0,
    };
    add_redact_rect(&input, 1, left, &marked).unwrap();
    let out = d.join("out.pdf");
    let margins = CropMargins {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.25,
    };
    crop_pages(&marked, margins, None, &out).unwrap();
    let img = render(&out, 1);
    assert_eq!(img.dimensions(), (150, 300));
    assert!(!has_ink(&img), "the left strip must be gone");
}

#[test]
fn form_fields_accept_accents_and_custom_checkbox_states() {
    let d = dir("form");
    let input = d.join("in.pdf");
    inherited_pdf(&input, "x", dictionary! {});
    let mut doc = Document::load(&input).unwrap();
    let ap = |state: &str| {
        let mut normal = dictionary! { "Off" => Object::Null };
        normal.set(state, Object::Null);
        dictionary! { "N" => normal }
    };
    let text = doc.add_object(dictionary! { "FT" => "Tx", "T" => Object::string_literal("name") });
    let check = doc.add_object(dictionary! {
        "FT" => "Btn", "T" => Object::string_literal("ok"), "Subtype" => "Widget", "AP" => ap("Si"),
    });
    let radio = doc.new_object_id();
    let kids: Vec<ObjectId> = ["A", "B"]
        .iter()
        .map(|s| {
            doc.add_object(dictionary! { "Subtype" => "Widget", "Parent" => radio, "AP" => ap(s) })
        })
        .collect();
    let kid_refs: Vec<Object> = kids.iter().map(|k| (*k).into()).collect();
    doc.objects.insert(
        radio,
        dictionary! { "FT" => "Btn", "Ff" => 1 << 15, "T" => Object::string_literal("size"), "Kids" => kid_refs }.into(),
    );
    let form =
        doc.add_object(dictionary! { "Fields" => vec![text.into(), check.into(), radio.into()] });
    doc.catalog_mut().unwrap().set("AcroForm", form);
    doc.save(&input).unwrap();

    let out = d.join("out.pdf");
    let values: HashMap<String, String> = [("name", SPANISH), ("ok", "true"), ("size", "B")]
        .map(|(k, v)| (k.into(), v.into()))
        .into();
    assert_eq!(fill_form_fields(&input, &values, &out).unwrap(), 3);
    let fields = list_form_fields(&out).unwrap();
    let value = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(value("name"), SPANISH);
    assert_eq!(value("ok"), "Si");
    assert_eq!(value("size"), "B");
    let doc = Document::load(&out).unwrap();
    let state = |id: ObjectId| {
        let name = doc.get_dictionary(id).unwrap().get(b"AS").unwrap();
        String::from_utf8_lossy(name.as_name().unwrap()).to_string()
    };
    assert_eq!((state(kids[0]), state(kids[1])), ("Off".into(), "B".into()));
}

#[test]
fn compression_leaves_images_with_custom_decode_alone() {
    let d = dir("decode");
    let input = d.join("in.pdf");
    inherited_pdf(&input, "x", dictionary! {});
    let mut doc = Document::load(&input).unwrap();
    let pixels: Vec<u8> = (0..128 * 128 * 3).map(|i| (i * 7919 % 251) as u8).collect();
    let image = doc.add_object(Stream::new(
        dictionary! {
            "Subtype" => "Image", "Width" => 128, "Height" => 128, "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Decode" => vec![1.into(), 0.into(), 1.into(), 0.into(), 1.into(), 0.into()],
        },
        pixels,
    ));
    doc.catalog_mut().unwrap().set("Keep", image);
    doc.save(&input).unwrap();
    let options = CompressOptions::from_preset(CompressPreset::Extreme);
    let report = compress_pdf(&input, options, &d.join("out.pdf")).unwrap();
    assert_eq!(report.images_recompressed, 0);
}
