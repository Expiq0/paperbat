use crate::page::winansi;
use crate::{PdfError, Result};
use image::{ColorType, codecs::jpeg::JpegEncoder};
use lopdf::{
    Document, Object, Stream,
    content::{Content, Operation},
    dictionary,
};
use std::path::{Path, PathBuf};

/// Convert one or more images (PNG, JPEG, WebP, BMP) into a multi-page PDF.
pub fn images_to_pdf(images: &[PathBuf], output: &Path) -> Result<u32> {
    if images.is_empty() {
        return Err(PdfError::InvalidInput(
            "Provide at least one image to convert".into(),
        ));
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(images.len());

    for img_path in images {
        let dyn_img = image::ImageReader::open(img_path)?
            .with_guessed_format()?
            .decode()?;
        let rgb = dyn_img.to_rgb8();
        let (w_px, h_px) = (rgb.width(), rgb.height());

        // Encode cleanly as high-quality JPEG inside the PDF
        let mut jpeg_bytes = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut jpeg_bytes, 88);
        enc.encode(&rgb, w_px, h_px, ColorType::Rgb8.into())?;

        // Fit proportionally onto an A4-ish 595pt width canvas while preserving aspect ratio
        let page_w = 595.0f32;
        let page_h = (page_w * (h_px as f32 / w_px.max(1) as f32)).clamp(100.0, 2400.0);

        let img_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w_px as i64,
            "Height" => h_px as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        };
        let img_id = doc.add_object(Stream::new(img_dict, jpeg_bytes));
        let img_name = format!("Im{}", img_id.0);

        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        page_w.into(),
                        0.into(),
                        0.into(),
                        page_h.into(),
                        0.into(),
                        0.into(),
                    ],
                ),
                Operation::new("Do", vec![Object::Name(img_name.clone().into_bytes())]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode()?));

        let resources = dictionary! {
            "XObject" => dictionary! {
                img_name => img_id,
            },
        };
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), page_w.into(), page_h.into()],
            "Resources" => resources,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }

    let count = kids.len() as u32;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => count as i64,
            "Kids" => kids,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(count)
}

/// Generate a valid multi-page test/demo PDF purely in Rust (zero external fixtures needed).
pub fn create_sample_pdf(output: &Path, num_pages: u32) -> Result<()> {
    let count = num_pages.max(1);
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let mut kids = Vec::with_capacity(count as usize);
    for page_idx in 1..=count {
        let content = Content {
            operations: vec![
                // Accent header bar
                Operation::new("rg", vec![0.12.into(), 0.32.into(), 0.78.into()]),
                Operation::new("re", vec![48.into(), 740.into(), 499.into(), 54.into()]),
                Operation::new("f", vec![]),
                // White title text
                Operation::new("BT", vec![]),
                Operation::new("rg", vec![1.0.into(), 1.0.into(), 1.0.into()]),
                Operation::new("Tf", vec!["F1".into(), 20.into()]),
                Operation::new("Td", vec![64.into(), 760.into()]),
                Operation::new(
                    "Tj",
                    vec![winansi(format!(
                        "Paperbat Sample - Page {page_idx} of {count}"
                    ))],
                ),
                Operation::new("ET", vec![]),
                // Body text
                Operation::new("BT", vec![]),
                Operation::new("rg", vec![0.15.into(), 0.15.into(), 0.18.into()]),
                Operation::new("Tf", vec!["F1".into(), 13.into()]),
                Operation::new("Td", vec![64.into(), 690.into()]),
                Operation::new(
                    "Tj",
                    vec![winansi(
                        "100% Pure-Rust Offline PDF Engine (hayro + lopdf).",
                    )],
                ),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode()?));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => count as i64,
            "Kids" => kids,
        }),
    );

    let info_id = doc.add_object(dictionary! {
        "Title" => Object::string_literal("Paperbat Sample Document"),
        "Author" => Object::string_literal("Paperbat"),
        "Creator" => Object::string_literal("paperbat"),
    });
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(())
}

const MAX_DOCX_XML_BYTES: u64 = 16 * 1024 * 1024;

fn unescape_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi_rel) = input[i..].find(';')
            && semi_rel <= 12
        {
            let entity = &input[i + 1..i + semi_rel];
            match entity {
                "amp" => {
                    out.push('&');
                    i += semi_rel + 1;
                    continue;
                }
                "lt" => {
                    out.push('<');
                    i += semi_rel + 1;
                    continue;
                }
                "gt" => {
                    out.push('>');
                    i += semi_rel + 1;
                    continue;
                }
                "quot" => {
                    out.push('"');
                    i += semi_rel + 1;
                    continue;
                }
                "apos" => {
                    out.push('\'');
                    i += semi_rel + 1;
                    continue;
                }
                num if num.starts_with('#') => {
                    let parsed = if let Some(hex) =
                        num.strip_prefix("#x").or_else(|| num.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num[1..].parse::<u32>().ok()
                    };
                    if let Some(ch) = parsed.and_then(char::from_u32) {
                        out.push(ch);
                        i += semi_rel + 1;
                        continue;
                    }
                }
                _ => {}
            }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn extract_docx_paragraphs(xml: &str) -> Vec<(bool, f32, String)> {
    let mut paragraphs = Vec::new();
    let mut rest = xml;
    while let Some(p_start) = rest.find("<w:p") {
        let after_tag = &rest[p_start + 4..];
        // Ensure tag boundary (<w:p> or <w:p ...>, not <w:pPr>)
        let Some(first_ch) = after_tag.chars().next() else {
            break;
        };
        if first_ch != '>' && !first_ch.is_ascii_whitespace() {
            rest = after_tag;
            continue;
        }
        let Some(p_end) = rest[p_start..].find("</w:p>") else {
            break;
        };
        let block = &rest[p_start..p_start + p_end];
        rest = &rest[p_start + p_end + 6..];

        let is_heading = block.contains("Heading")
            || block.contains("heading")
            || block.contains("val=\"Title\"");
        let is_bold = is_heading || block.contains("<w:b/>") || block.contains("<w:b ");
        let font_size = if block.contains("Heading1") || block.contains("val=\"Title\"") {
            16.5
        } else if block.contains("Heading2") {
            13.5
        } else if is_heading {
            12.0
        } else {
            10.5
        };

        let mut text = String::new();
        let mut cursor = block;
        while let Some(t_start) = cursor.find("<w:t") {
            let after_t = &cursor[t_start + 4..];
            let Some(ch) = after_t.chars().next() else {
                break;
            };
            if ch != '>' && !ch.is_ascii_whitespace() {
                cursor = after_t;
                continue;
            }
            let Some(gt) = cursor[t_start..].find('>') else {
                break;
            };
            let content_start = t_start + gt + 1;
            let Some(t_end_rel) = cursor[content_start..].find("</w:t>") else {
                break;
            };
            let raw_run = &cursor[content_start..content_start + t_end_rel];
            text.push_str(&unescape_xml_entities(raw_run));
            cursor = &cursor[content_start + t_end_rel + 6..];
        }
        let cleaned = text.trim().to_string();
        if !cleaned.is_empty() {
            paragraphs.push((is_bold, font_size, cleaned));
        }
    }
    paragraphs
}

fn wrap_paragraph_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.chars().count() + 1 + word.chars().count() <= max_chars {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur);
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Convert a Microsoft Word `.docx` document into a multi-page selectable PDF (100% pure Rust).
/// Reads `word/document.xml` strictly in-memory with a 16 MiB cap (zero disk extraction).
pub fn docx_to_pdf(input: &Path, output: &Path) -> Result<u32> {
    use std::io::Read;

    let file = std::fs::File::open(input)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let xml = {
        let entry = archive.by_name("word/document.xml").map_err(|_| {
            PdfError::InvalidInput("Not a valid .docx archive (missing word/document.xml)".into())
        })?;
        let mut raw = String::new();
        entry.take(MAX_DOCX_XML_BYTES).read_to_string(&mut raw)?;
        raw
    };

    let paragraphs = extract_docx_paragraphs(&xml);
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();

    let font_regular = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let font_bold = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold", "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_regular,
            "F2" => font_bold,
        },
    });

    let mut page_ops: Vec<Vec<Operation>> = Vec::new();
    let mut current_ops: Vec<Operation> = Vec::new();
    let margin_x = 56.0_f32;
    let top_y = 786.0_f32;
    let bottom_y = 56.0_f32;
    let mut y = top_y;

    if paragraphs.is_empty() {
        current_ops.push(Operation::new("BT", vec![]));
        current_ops.push(Operation::new(
            "rg",
            vec![0.35.into(), 0.35.into(), 0.4.into()],
        ));
        current_ops.push(Operation::new("Tf", vec!["F1".into(), 11.into()]));
        current_ops.push(Operation::new("Td", vec![margin_x.into(), top_y.into()]));
        current_ops.push(Operation::new("Tj", vec![winansi("(Empty Word document)")]));
        current_ops.push(Operation::new("ET", vec![]));
    } else {
        for (is_bold, font_size, text) in paragraphs {
            let max_chars = ((483.0 / (font_size * 0.54)) as usize).clamp(36, 98);
            let lines = wrap_paragraph_lines(&text, max_chars);
            let leading = font_size * 1.42;
            let font_key = if is_bold { "F2" } else { "F1" };

            for line in lines {
                if y - leading < bottom_y {
                    page_ops.push(std::mem::take(&mut current_ops));
                    y = top_y;
                }
                current_ops.push(Operation::new("BT", vec![]));
                current_ops.push(Operation::new(
                    "rg",
                    vec![0.1.into(), 0.1.into(), 0.12.into()],
                ));
                current_ops.push(Operation::new(
                    "Tf",
                    vec![font_key.into(), font_size.into()],
                ));
                current_ops.push(Operation::new("Td", vec![margin_x.into(), y.into()]));
                current_ops.push(Operation::new("Tj", vec![winansi(line)]));
                current_ops.push(Operation::new("ET", vec![]));
                y -= leading;
            }
            y -= font_size * 0.55;
        }
    }

    if !current_ops.is_empty() || page_ops.is_empty() {
        page_ops.push(current_ops);
    }

    let page_count = page_ops.len() as u32;
    let mut kids = Vec::with_capacity(page_ops.len());
    for ops in page_ops {
        let content = Content { operations: ops };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode()?));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => page_count as i64,
            "Kids" => kids,
        }),
    );

    let title = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Word Document".to_string());
    let info_id = doc.add_object(dictionary! {
        "Title" => lopdf::text_string(&title),
        "Creator" => Object::string_literal("Paperbat"),
    });
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    crate::save_doc_atomic(&mut doc, output)?;
    Ok(page_count)
}
