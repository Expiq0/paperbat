use crate::Result;
use image::{
    ColorType, DynamicImage, ExtendedColorType, ImageDecoder, RgbImage,
    codecs::jpeg::{JpegDecoder, JpegEncoder},
    imageops::FilterType,
};
use lopdf::{Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompressPreset {
    Light,
    Balanced,
    Extreme,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CompressOptions {
    /// JPEG quality 25..=95 for re-encoding embedded raster images
    pub jpeg_quality: u8,
    /// Downsample embedded images whose longest side exceeds this many pixels (None = keep dimensions)
    pub max_image_dim: Option<u32>,
}

impl CompressOptions {
    pub fn from_preset(preset: CompressPreset) -> Self {
        match preset {
            CompressPreset::Light => Self {
                jpeg_quality: 85,
                max_image_dim: Some(2400),
            },
            CompressPreset::Balanced => Self {
                jpeg_quality: 68,
                max_image_dim: Some(1600),
            },
            CompressPreset::Extreme => Self {
                jpeg_quality: 45,
                max_image_dim: Some(1100),
            },
        }
    }
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self::from_preset(CompressPreset::Balanced)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionReport {
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub saved_bytes: i64,
    pub reduction_percent: f32,
    pub images_recompressed: u32,
}

fn try_recompress_image_stream(
    stream: &mut lopdf::Stream,
    quality: u8,
    max_dim: Option<u32>,
) -> bool {
    let dict = &stream.dict;
    let is_image = dict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .is_some_and(|n| n == b"Image");
    if !is_image {
        return false;
    }

    // Skip image masks or soft masks to preserve transparency and crisp monochrome masks
    if dict
        .get(b"ImageMask")
        .ok()
        .and_then(|o| o.as_bool().ok())
        .unwrap_or(false)
    {
        return false;
    }
    // A custom /Decode remaps the samples and would no longer match the re-encoded ones
    if dict.has(b"SMask") || dict.has(b"Mask") || dict.has(b"Decode") {
        return false;
    }

    let width = dict
        .get(b"Width")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0) as u32;
    let height = dict
        .get(b"Height")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0) as u32;
    if width < 64 || height < 64 {
        return false;
    }

    let color_space = dict.get(b"ColorSpace").ok().and_then(|o| o.as_name().ok());
    let bpc = dict
        .get(b"BitsPerComponent")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(8);
    if bpc != 8 {
        return false;
    }

    let filter = dict.get(b"Filter").ok().and_then(|o| o.as_name().ok());
    let original_len = stream.content.len();

    let dynamic_img: Option<DynamicImage> = match filter {
        Some(b"DCTDecode") => {
            // CMYK would be converted to RGB without its colour profile
            let is_cmyk = JpegDecoder::new(Cursor::new(&stream.content))
                .is_ok_and(|d| d.original_color_type() == ExtendedColorType::Cmyk8);
            if is_cmyk {
                return false;
            }
            image::load_from_memory(&stream.content).ok()
        }
        Some(b"FlateDecode") | None => {
            if color_space != Some(b"DeviceRGB") {
                return false;
            }
            let decoded = if filter == Some(b"FlateDecode") {
                stream.decompressed_content().ok()
            } else {
                Some(stream.content.clone())
            };
            decoded
                .and_then(|raw| RgbImage::from_raw(width, height, raw))
                .map(DynamicImage::ImageRgb8)
        }
        _ => None,
    };

    let Some(mut img) = dynamic_img else {
        return false;
    };

    if let Some(limit) = max_dim
        && (img.width() > limit || img.height() > limit)
    {
        img = img.resize(limit, limit, FilterType::Triangle);
    }

    let rgb = img.to_rgb8();
    let new_w = rgb.width();
    let new_h = rgb.height();

    let mut jpeg_buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_buf, quality.clamp(25, 95));
    if encoder
        .encode(&rgb, new_w, new_h, ColorType::Rgb8.into())
        .is_err()
    {
        return false;
    }

    // Only keep re-encoded image if it genuinely saves space
    if jpeg_buf.len() >= original_len {
        return false;
    }

    stream.content = jpeg_buf;
    stream.dict.set("Width", new_w as i64);
    stream.dict.set("Height", new_h as i64);
    stream
        .dict
        .set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
    stream.dict.set("BitsPerComponent", 8);
    stream
        .dict
        .set("Filter", Object::Name(b"DCTDecode".to_vec()));
    stream.dict.remove(b"DecodeParms");
    stream.dict.set("Length", stream.content.len() as i64);
    true
}

pub fn compress_pdf(
    input: &Path,
    options: CompressOptions,
    output: &Path,
) -> Result<CompressionReport> {
    let original_bytes = std::fs::metadata(input)?.len();
    let mut doc = Document::load(input)?;

    let mut images_recompressed = 0u32;
    let object_ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in object_ids {
        if let Ok(Object::Stream(stream)) = doc.get_object_mut(id)
            && try_recompress_image_stream(stream, options.jpeg_quality, options.max_image_dim)
        {
            images_recompressed += 1;
        }
    }

    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();

    // Use PDF 1.5+ modern compressed object/xref streams for maximum structural savings
    let mut bytes = Vec::new();
    if doc.save_modern(&mut bytes).is_err() {
        crate::save_doc_atomic(&mut doc, output)?;
    } else {
        crate::write_atomic(output, |file| Ok(std::io::Write::write_all(file, &bytes)?))?;
    }

    let compressed_bytes = std::fs::metadata(output)?.len();
    let saved_bytes = original_bytes as i64 - compressed_bytes as i64;
    let reduction_percent = if original_bytes > 0 {
        (saved_bytes as f32 / original_bytes as f32) * 100.0
    } else {
        0.0
    };

    Ok(CompressionReport {
        original_bytes,
        compressed_bytes,
        saved_bytes,
        reduction_percent,
        images_recompressed,
    })
}
