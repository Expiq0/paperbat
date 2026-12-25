use crate::{PdfError, Result};
use flate2::{Compression, write::ZlibEncoder};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemFontFamily {
    pub family: String,
    pub has_bold: bool,
    pub has_italic: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct EmbeddedFontInfo {
    pub font_key: String,
    pub widths_1000: [u16; 256],
}

#[derive(Debug, Clone)]
struct FontFileEntry {
    family: String,
    norm_family: String,
    bold: bool,
    italic: bool,
    path: PathBuf,
}

#[derive(Debug, Clone, Copy)]
struct TableRecord {
    offset: usize,
    length: usize,
}

#[derive(Debug, Clone)]
struct ParsedTtfMetrics {
    ps_name: String,
    units_per_em: u16,
    bbox: [i16; 4],
    ascent: i16,
    descent: i16,
    cap_height: i16,
    italic_angle: f32,
    is_fixed_pitch: bool,
    widths_1000: [u16; 256],
}

const PINNED_FAMILIES: &[&str] = &[
    "Times New Roman",
    "Calibri",
    "Arial",
    "Cambria",
    "Georgia",
    "Segoe UI",
    "Verdana",
    "Tahoma",
    "Garamond",
    "Consolas",
    "Courier New",
    "Trebuchet MS",
    "Palatino Linotype",
];

static SYSTEM_FONT_CACHE: OnceLock<Vec<FontFileEntry>> = OnceLock::new();

fn read_u16_be(data: &[u8], off: usize) -> Option<u16> {
    let bytes = data.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn read_i16_be(data: &[u8], off: usize) -> Option<i16> {
    read_u16_be(data, off).map(|v| v as i16)
}

fn read_u32_be(data: &[u8], off: usize) -> Option<u32> {
    let bytes = data.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn parse_tables(data: &[u8]) -> Option<HashMap<[u8; 4], TableRecord>> {
    if data.len() < 12 {
        return None;
    }
    let sfnt = &data[0..4];
    if sfnt != [0x00, 0x01, 0x00, 0x00] && sfnt != b"true" {
        return None;
    }
    let num_tables = read_u16_be(data, 4)? as usize;
    if num_tables == 0 || num_tables > 256 {
        return None;
    }
    let mut map = HashMap::with_capacity(num_tables);
    for i in 0..num_tables {
        let base = 12 + i * 16;
        let tag_bytes = data.get(base..base + 4)?;
        let tag = [tag_bytes[0], tag_bytes[1], tag_bytes[2], tag_bytes[3]];
        let offset = read_u32_be(data, base + 8)? as usize;
        let length = read_u32_be(data, base + 12)? as usize;
        if offset.checked_add(length)? <= data.len() {
            map.insert(tag, TableRecord { offset, length });
        }
    }
    Some(map)
}

fn decode_name_bytes(platform_id: u16, encoding_id: u16, bytes: &[u8]) -> Option<String> {
    if platform_id == 3 && (encoding_id == 1 || encoding_id == 10 || encoding_id == 0) {
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&units).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    } else if platform_id == 1 && encoding_id == 0 {
        let s: String = bytes
            .iter()
            .filter(|&&b| (0x20..=0x7E).contains(&b))
            .map(|&b| b as char)
            .collect();
        let trimmed = s.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

fn read_name_table(data: &[u8], table: TableRecord) -> BTreeMap<u16, String> {
    let mut best: BTreeMap<u16, (u8, String)> = BTreeMap::new();
    let Some(base) = data.get(table.offset..table.offset + table.length) else {
        return BTreeMap::new();
    };
    let Some(count) = read_u16_be(base, 2).map(|v| v as usize) else {
        return BTreeMap::new();
    };
    let Some(str_off) = read_u16_be(base, 4).map(|v| v as usize) else {
        return BTreeMap::new();
    };
    let Some(storage) = base.get(str_off..) else {
        return BTreeMap::new();
    };

    for i in 0..count {
        let rec = 6 + i * 12;
        let (Some(plat), Some(enc), Some(lang), Some(name_id), Some(len), Some(off)) = (
            read_u16_be(base, rec),
            read_u16_be(base, rec + 2),
            read_u16_be(base, rec + 4),
            read_u16_be(base, rec + 6),
            read_u16_be(base, rec + 8).map(|v| v as usize),
            read_u16_be(base, rec + 10).map(|v| v as usize),
        ) else {
            break;
        };
        if !matches!(name_id, 1 | 2 | 4 | 6 | 16 | 17) {
            continue;
        }
        let Some(slice) = storage.get(off..off.saturating_add(len)) else {
            continue;
        };
        let Some(decoded) = decode_name_bytes(plat, enc, slice) else {
            continue;
        };
        // Higher rank is preferred: English Win UTF-16 > other Win UTF-16 > MacRoman
        let rank = if plat == 3 && enc == 1 && lang == 0x0409 {
            3
        } else if plat == 3 && (enc == 1 || enc == 10) {
            2
        } else if plat == 1 && enc == 0 {
            1
        } else {
            0
        };
        if rank == 0 {
            continue;
        }
        let replace = best.get(&name_id).is_none_or(|(prev, _)| rank > *prev);
        if replace {
            best.insert(name_id, (rank, decoded));
        }
    }

    best.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

fn normalize_family_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn parse_os2_style(
    data: &[u8],
    tables: &HashMap<[u8; 4], TableRecord>,
) -> (bool, bool, Option<i16>) {
    let Some(t) = tables.get(b"OS/2") else {
        return (false, false, None);
    };
    let Some(os2) = data.get(t.offset..t.offset + t.length) else {
        return (false, false, None);
    };
    let version = read_u16_be(os2, 0).unwrap_or(0);
    let weight = read_u16_be(os2, 4).unwrap_or(400);
    let fs_selection = read_u16_be(os2, 62).unwrap_or(0);
    let bold = weight >= 600 || (fs_selection & (1 << 5)) != 0;
    let italic = (fs_selection & 1) != 0;
    let cap_height = if version >= 2 {
        read_i16_be(os2, 88)
    } else {
        None
    };
    (bold, italic, cap_height)
}

fn os2_allows_embedding(data: &[u8], tables: &HashMap<[u8; 4], TableRecord>) -> bool {
    let Some(t) = tables.get(b"OS/2") else {
        return true;
    };
    let Some(os2) = data.get(t.offset..t.offset + t.length) else {
        return true;
    };
    let Some(fs_type) = read_u16_be(os2, 8) else {
        return true;
    };
    // Lower nibble 0x0002 indicates Restricted License embedding.
    (fs_type & 0x000F) != 0x0002
}

fn parse_ttf_header_names(path: &Path) -> Option<FontFileEntry> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() < 1024 || meta.len() > 28 * 1024 * 1024 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let tables = parse_tables(&data)?;
    let name_rec = tables.get(b"name")?;
    let names = read_name_table(&data, *name_rec);
    // Prefer standard family (1) over typographic (16) only when 16 is missing,
    // wait: ID 16 groups e.g. "Segoe UI Light" under "Segoe UI", which keeps bold/italic clean.
    // For Windows core fonts ID 1 matches office names best, so prefer ID 16 if present and non-empty.
    let family = names
        .get(&16)
        .filter(|s| !s.is_empty())
        .or_else(|| names.get(&1))?
        .trim()
        .to_string();
    if family.is_empty()
        || family.starts_with('.')
        || family.starts_with('@')
        || family.eq_ignore_ascii_case("symbol")
        || family.eq_ignore_ascii_case("wingdings")
        || family.eq_ignore_ascii_case("webdings")
        || family.eq_ignore_ascii_case("marlett")
    {
        return None;
    }
    let subfamily = names
        .get(&17)
        .or_else(|| names.get(&2))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    // Skip thin/light/black/condensed static faces when scanning so Regular/Bold/Italic stay clean
    if (subfamily.contains("light")
        || subfamily.contains("thin")
        || subfamily.contains("hairline")
        || subfamily.contains("extralight")
        || subfamily.contains("semilight")
        || subfamily.contains("black")
        || subfamily.contains("heavy")
        || subfamily.contains("condensed")
        || subfamily.contains("narrow"))
        && names.contains_key(&16)
    {
        return None;
    }

    let (os2_bold, os2_italic, _) = parse_os2_style(&data, &tables);
    let sub_bold = subfamily.contains("bold") || subfamily.contains("demi");
    let sub_italic = subfamily.contains("italic") || subfamily.contains("oblique");
    let bold = os2_bold || sub_bold;
    let italic = os2_italic || sub_italic;

    Some(FontFileEntry {
        norm_family: normalize_family_key(&family),
        family,
        bold,
        italic,
        path: path.to_path_buf(),
    })
}

fn collect_font_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_font_files(&p, depth - 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        {
            out.push(p);
        }
    }
}

fn os_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "windows")]
    {
        dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library").join("Fonts"));
        }
    }
    #[cfg(target_os = "android")]
    {
        dirs.push(PathBuf::from("/system/fonts"));
        dirs.push(PathBuf::from("/product/fonts"));
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("fonts"),
            );
        }
    }
    dirs
}

fn scanned_fonts() -> &'static [FontFileEntry] {
    SYSTEM_FONT_CACHE.get_or_init(|| {
        let mut paths = Vec::new();
        for dir in os_font_dirs() {
            collect_font_files(&dir, 3, &mut paths);
        }
        let mut entries = Vec::new();
        let mut seen: HashMap<(String, bool, bool), usize> = HashMap::new();
        for p in paths {
            let Some(entry) = parse_ttf_header_names(&p) else {
                continue;
            };
            let key = (entry.norm_family.clone(), entry.bold, entry.italic);
            if seen.contains_key(&key) {
                continue;
            }
            seen.insert(key, entries.len());
            entries.push(entry);
        }
        entries
    })
}

/// Return deduplicated TrueType font families installed on the current system.
pub fn list_system_fonts() -> Vec<SystemFontFamily> {
    let mut by_family: BTreeMap<String, SystemFontFamily> = BTreeMap::new();
    for entry in scanned_fonts() {
        let item = by_family
            .entry(entry.norm_family.clone())
            .or_insert_with(|| SystemFontFamily {
                family: entry.family.clone(),
                has_bold: false,
                has_italic: false,
            });
        if entry.bold {
            item.has_bold = true;
        }
        if entry.italic {
            item.has_italic = true;
        }
    }

    let mut list: Vec<SystemFontFamily> = by_family.into_values().collect();
    let pinned_rank = |name: &str| -> Option<usize> {
        PINNED_FAMILIES
            .iter()
            .position(|p| p.eq_ignore_ascii_case(name))
    };
    list.sort_by(
        |a, b| match (pinned_rank(&a.family), pinned_rank(&b.family)) {
            (Some(ra), Some(rb)) => ra.cmp(&rb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a
                .family
                .to_ascii_lowercase()
                .cmp(&b.family.to_ascii_lowercase()),
        },
    );
    list
}

/// Map a PDF font name (including subset prefixes like `ABCDEF+TimesNewRomanPS-BoldMT`)
/// to an installed OS font family when one matches cleanly.
pub(crate) fn match_pdf_font_name_to_system(pdf_font_name: &str) -> Option<String> {
    let raw = pdf_font_name.trim();
    if raw.is_empty() {
        return None;
    }
    let stripped = if raw.len() > 7
        && raw.as_bytes()[6] == b'+'
        && raw.as_bytes()[..6].iter().all(|b| b.is_ascii_uppercase())
    {
        &raw[7..]
    } else {
        raw
    };

    let mut base = stripped.to_string();
    if let Some((left, _)) = base.split_once(',') {
        base = left.to_string();
    }
    if let Some((left, _)) = base.split_once('-') {
        base = left.to_string();
    }
    for suffix in [
        "BoldItalicMT",
        "BoldObliqueMT",
        "BoldMT",
        "ItalicMT",
        "ObliqueMT",
        "RegularMT",
        "BoldItalic",
        "BoldOblique",
        "Bold",
        "Italic",
        "Oblique",
        "Regular",
        "PSMT",
        "PS",
        "MT",
        "Std",
    ] {
        if base.len() > suffix.len() && base.ends_with(suffix) {
            base.truncate(base.len() - suffix.len());
            break;
        }
    }

    let norm = normalize_family_key(&base);
    if norm.is_empty() {
        return None;
    }

    let alias = match norm.as_str() {
        "times" | "timesnewroman" | "timesroman" => "timesnewroman",
        "helvetica" | "arial" => "arial",
        "courier" | "couriernew" => "couriernew",
        "calibri" => "calibri",
        "cambria" => "cambria",
        "georgia" => "georgia",
        "segoeui" => "segoeui",
        "verdana" => "verdana",
        "tahoma" => "tahoma",
        "trebuchetms" | "trebuchet" => "trebuchetms",
        "garamond" => "garamond",
        "palatino" | "palatinolinotype" => "palatinolinotype",
        "consolas" => "consolas",
        other => other,
    };

    let entries = scanned_fonts();
    entries
        .iter()
        .find(|e| e.norm_family == alias || e.norm_family == norm)
        .map(|e| e.family.clone())
}

pub(crate) fn winansi_byte_to_unicode(b: u8) -> u16 {
    match b {
        0x80 => 0x20AC, // €
        0x82 => 0x201A, // ‚
        0x83 => 0x0192, // ƒ
        0x84 => 0x201E, // „
        0x85 => 0x2026, // …
        0x86 => 0x2020, // †
        0x87 => 0x2021, // ‡
        0x88 => 0x02C6, // ˆ
        0x89 => 0x2030, // ‰
        0x8A => 0x0160, // Š
        0x8B => 0x2039, // ‹
        0x8C => 0x0152, // Œ
        0x8E => 0x017D, // Ž
        0x91 => 0x2018, // ‘
        0x92 => 0x2019, // ’
        0x93 => 0x201C, // “
        0x94 => 0x201D, // ”
        0x95 => 0x2022, // •
        0x96 => 0x2013, // –
        0x97 => 0x2014, // —
        0x98 => 0x02DC, // ˜
        0x99 => 0x2122, // ™
        0x9A => 0x0161, // š
        0x9B => 0x203A, // ›
        0x9C => 0x0153, // œ
        0x9E => 0x017E, // ž
        0x9F => 0x0178, // Ÿ
        other => other as u16,
    }
}

fn find_cmap_format4(data: &[u8], table: TableRecord) -> Option<&[u8]> {
    let cmap = data.get(table.offset..table.offset + table.length)?;
    let num_sub = read_u16_be(cmap, 2)? as usize;
    let mut best_offset: Option<(u8, usize)> = None;
    for i in 0..num_sub {
        let rec = 4 + i * 8;
        let plat = read_u16_be(cmap, rec)?;
        let enc = read_u16_be(cmap, rec + 2)?;
        let off = read_u32_be(cmap, rec + 4)? as usize;
        let rank = match (plat, enc) {
            (3, 1) => 3,
            (0, 3) => 2,
            (0, 4) | (3, 10) => 1,
            _ => 0,
        };
        if rank == 0 {
            continue;
        }
        let sub = cmap.get(off..)?;
        if read_u16_be(sub, 0)? == 4 && best_offset.is_none_or(|(p, _)| rank > p) {
            best_offset = Some((rank, off));
        }
    }
    let (_, off) = best_offset?;
    cmap.get(off..)
}

fn find_cmap_format12(data: &[u8], table: TableRecord) -> Option<&[u8]> {
    let cmap = data.get(table.offset..table.offset + table.length)?;
    let num_sub = read_u16_be(cmap, 2)? as usize;
    let mut best_offset: Option<(u8, usize)> = None;
    for i in 0..num_sub {
        let rec = 4 + i * 8;
        let plat = read_u16_be(cmap, rec)?;
        let enc = read_u16_be(cmap, rec + 2)?;
        let off = read_u32_be(cmap, rec + 4)? as usize;
        let rank = match (plat, enc) {
            (3, 10) => 3,
            (0, 4) => 2,
            (0, 6) => 1,
            _ => 0,
        };
        if rank == 0 {
            continue;
        }
        let sub = cmap.get(off..)?;
        if read_u16_be(sub, 0)? == 12 && best_offset.is_none_or(|(p, _)| rank > p) {
            best_offset = Some((rank, off));
        }
    }
    let (_, off) = best_offset?;
    cmap.get(off..)
}

fn cmap_format12_lookup(sub: &[u8], ch: u32) -> u16 {
    let Some(num_groups) = read_u32_be(sub, 12).map(|v| v as usize) else {
        return 0;
    };
    let mut lo = 0usize;
    let mut hi = num_groups;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let off = 16 + mid * 12;
        let (Some(start), Some(end), Some(start_gid)) = (
            read_u32_be(sub, off),
            read_u32_be(sub, off + 4),
            read_u32_be(sub, off + 8),
        ) else {
            return 0;
        };
        if ch < start {
            hi = mid;
        } else if ch > end {
            lo = mid + 1;
        } else {
            let gid = start_gid.saturating_add(ch - start);
            return u16::try_from(gid).unwrap_or(0);
        }
    }
    0
}

fn cmap_lookup_char(fmt4: Option<&[u8]>, fmt12: Option<&[u8]>, ch: char) -> u16 {
    let cp = ch as u32;
    if let Some(sub12) = fmt12 {
        let gid = cmap_format12_lookup(sub12, cp);
        if gid != 0 {
            return gid;
        }
    }
    if cp <= 0xFFFF
        && let Some(sub4) = fmt4
    {
        return cmap_format4_lookup(sub4, cp as u16);
    }
    0
}

fn cmap_format4_lookup(sub: &[u8], ch: u16) -> u16 {
    let Some(seg_count_x2) = read_u16_be(sub, 6).map(|v| v as usize) else {
        return 0;
    };
    let seg_count = seg_count_x2 / 2;
    if seg_count == 0 {
        return 0;
    }
    let end_codes_off = 14;
    let start_codes_off = end_codes_off + seg_count_x2 + 2;
    let id_delta_off = start_codes_off + seg_count_x2;
    let id_range_off = id_delta_off + seg_count_x2;

    for i in 0..seg_count {
        let Some(end_c) = read_u16_be(sub, end_codes_off + i * 2) else {
            return 0;
        };
        if ch > end_c {
            continue;
        }
        let Some(start_c) = read_u16_be(sub, start_codes_off + i * 2) else {
            return 0;
        };
        if ch < start_c {
            return 0;
        }
        let Some(delta) = read_i16_be(sub, id_delta_off + i * 2) else {
            return 0;
        };
        let range_pos = id_range_off + i * 2;
        let Some(range_val) = read_u16_be(sub, range_pos) else {
            return 0;
        };
        if range_val == 0 {
            return (ch as i32 + delta as i32) as u16;
        }
        let glyph_off = range_pos + range_val as usize + ((ch - start_c) as usize) * 2;
        let Some(gid) = read_u16_be(sub, glyph_off) else {
            return 0;
        };
        if gid == 0 {
            return 0;
        }
        return (gid as i32 + delta as i32) as u16;
    }
    0
}

fn parse_ttf_full_metrics(data: &[u8], fallback_family: &str) -> Option<ParsedTtfMetrics> {
    let tables = parse_tables(data)?;
    let head = tables.get(b"head")?;
    let head_b = data.get(head.offset..head.offset + head.length)?;
    let units_per_em = read_u16_be(head_b, 18)?.max(1);
    let x_min = read_i16_be(head_b, 36).unwrap_or(-200);
    let y_min = read_i16_be(head_b, 38).unwrap_or(-250);
    let x_max = read_i16_be(head_b, 40).unwrap_or(1000);
    let y_max = read_i16_be(head_b, 42).unwrap_or(900);

    let hhea = tables.get(b"hhea")?;
    let hhea_b = data.get(hhea.offset..hhea.offset + hhea.length)?;
    let ascent = read_i16_be(hhea_b, 4).unwrap_or((units_per_em as f32 * 0.8) as i16);
    let descent = read_i16_be(hhea_b, 6).unwrap_or(-(units_per_em as f32 * 0.2) as i16);
    let num_hmetrics = read_u16_be(hhea_b, 34).unwrap_or(1) as usize;

    let maxp = tables.get(b"maxp")?;
    let maxp_b = data.get(maxp.offset..maxp.offset + maxp.length)?;
    let num_glyphs = read_u16_be(maxp_b, 4).unwrap_or(num_hmetrics as u16) as usize;

    let (_, os2_italic, os2_cap) = parse_os2_style(data, &tables);
    let scale =
        |v: i16| -> i16 { ((v as i32) * 1000 / (units_per_em as i32)).clamp(-3000, 3000) as i16 };
    let cap_height = os2_cap
        .filter(|&c| c > 0)
        .unwrap_or((ascent as f32 * 0.72) as i16);

    let is_fixed_pitch = tables
        .get(b"post")
        .and_then(|t| data.get(t.offset..t.offset + t.length))
        .and_then(|b| read_u32_be(b, 12))
        .is_some_and(|v| v != 0);
    let italic_angle = tables
        .get(b"post")
        .and_then(|t| data.get(t.offset..t.offset + t.length))
        .and_then(|b| read_u32_be(b, 4))
        .map(|raw| (raw as i32) as f32 / 65536.0)
        .unwrap_or(if os2_italic { -12.0 } else { 0.0 });

    let ps_name = tables
        .get(b"name")
        .map(|r| read_name_table(data, *r))
        .and_then(|m| m.get(&6).cloned())
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            fallback_family
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect()
        });

    let mut widths_1000 = [500u16; 256];
    if let (Some(cmap_rec), Some(hmtx_rec)) = (tables.get(b"cmap"), tables.get(b"hmtx"))
        && let (Some(fmt4), Some(hmtx_b)) = (
            find_cmap_format4(data, *cmap_rec),
            data.get(hmtx_rec.offset..hmtx_rec.offset + hmtx_rec.length),
        )
    {
        let last_hm = num_hmetrics.saturating_sub(1);
        for (byte_idx, slot) in widths_1000.iter_mut().enumerate().skip(32) {
            let uni = winansi_byte_to_unicode(byte_idx as u8);
            let gid = cmap_format4_lookup(fmt4, uni) as usize;
            let hm_idx = if gid < num_hmetrics && gid < num_glyphs {
                gid
            } else {
                last_hm
            };
            if let Some(adv) = read_u16_be(hmtx_b, hm_idx * 4) {
                *slot = ((adv as u32) * 1000 / (units_per_em as u32)).min(4000) as u16;
            }
        }
    }

    Some(ParsedTtfMetrics {
        ps_name,
        units_per_em,
        bbox: [scale(x_min), scale(y_min), scale(x_max), scale(y_max)],
        ascent: scale(ascent),
        descent: scale(descent),
        cap_height: scale(cap_height),
        italic_angle,
        is_fixed_pitch,
        widths_1000,
    })
}

fn find_font_entry(family: &str, bold: bool, italic: bool) -> Option<&'static FontFileEntry> {
    let target = normalize_family_key(family);
    if target.is_empty() {
        return None;
    }
    let candidates: Vec<&FontFileEntry> = scanned_fonts()
        .iter()
        .filter(|e| e.norm_family == target)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.iter().copied().min_by_key(|e| {
        let b_pen = if e.bold == bold { 0 } else { 2 };
        let i_pen = if e.italic == italic { 0 } else { 1 };
        b_pen + i_pen
    })
}

fn font_resource_key(entry: &FontFileEntry) -> String {
    let mut clean: String = entry.norm_family.chars().take(20).collect();
    if clean.is_empty() {
        clean.push_str("font");
    }
    let style = match (entry.bold, entry.italic) {
        (true, true) => "BI",
        (true, false) => "B",
        (false, true) => "I",
        (false, false) => "R",
    };
    format!("PBTtf_{clean}_{style}")
}

fn get_page_resources_mut_copy(doc: &Document, page_id: ObjectId) -> (Dictionary, Dictionary) {
    let resources = crate::edit_in_place::page_resources(doc, page_id);

    let fonts = resources
        .get(b"Font")
        .ok()
        .and_then(|f| match f {
            Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| o.as_dict().ok()),
            Object::Dictionary(d) => Some(d),
            _ => None,
        })
        .cloned()
        .unwrap_or_default();

    (resources, fonts)
}

/// Embed an installed OS TrueType (`.ttf`) font into `page_id`'s `/Resources /Font` dictionary
/// (reusing it if already attached). Returns `Ok(None)` if the family is not installed locally.
pub(crate) fn ensure_system_ttf_font(
    doc: &mut Document,
    page_id: ObjectId,
    family: &str,
    bold: bool,
    italic: bool,
) -> Result<Option<EmbeddedFontInfo>> {
    let Some(entry) = find_font_entry(family, bold, italic) else {
        return Ok(None);
    };
    let key = font_resource_key(entry);
    let raw = std::fs::read(&entry.path).map_err(|e| {
        PdfError::InvalidInput(format!(
            "Could not read system font '{}': {e}",
            entry.family
        ))
    })?;
    let Some(metrics) = parse_ttf_full_metrics(&raw, &entry.family) else {
        return Ok(None);
    };
    let _ = metrics.units_per_em;

    let (mut resources, mut fonts) = get_page_resources_mut_copy(doc, page_id);
    if fonts.get(key.as_bytes()).is_ok() {
        return Ok(Some(EmbeddedFontInfo {
            font_key: key,
            widths_1000: metrics.widths_1000,
        }));
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw)?;
    let compressed = enc.finish()?;

    let font_stream = Stream::new(
        dictionary! {
            "Length1" => raw.len() as i64,
            "Filter" => "FlateDecode",
        },
        compressed,
    );
    let font_file_id = doc.add_object(font_stream);

    // Flags: bit 6 (Nonsymbolic = 32), bit 1 (FixedPitch = 1), bit 7 (Italic = 64)
    let mut flags: i64 = 32;
    if metrics.is_fixed_pitch {
        flags |= 1;
    }
    if entry.italic || metrics.italic_angle.abs() > 0.5 {
        flags |= 64;
    }
    let stem_v: i64 = if entry.bold { 120 } else { 80 };
    let base_font = format!(
        "PBTF+{}_{}",
        metrics.ps_name,
        if entry.bold { "B" } else { "R" }
    );

    let desc_id = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => Object::Name(base_font.as_bytes().to_vec()),
        "Flags" => flags,
        "FontBBox" => vec![
            (metrics.bbox[0] as i64).into(),
            (metrics.bbox[1] as i64).into(),
            (metrics.bbox[2] as i64).into(),
            (metrics.bbox[3] as i64).into(),
        ],
        "ItalicAngle" => metrics.italic_angle,
        "Ascent" => metrics.ascent as i64,
        "Descent" => metrics.descent as i64,
        "CapHeight" => metrics.cap_height as i64,
        "StemV" => stem_v,
        "FontFile2" => Object::Reference(font_file_id),
    });

    let widths_arr: Vec<Object> = metrics.widths_1000[32..=255]
        .iter()
        .map(|&w| (w as i64).into())
        .collect();

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "TrueType",
        "BaseFont" => Object::Name(base_font.as_bytes().to_vec()),
        "FirstChar" => 32i64,
        "LastChar" => 255i64,
        "Widths" => widths_arr,
        "Encoding" => "WinAnsiEncoding",
        "FontDescriptor" => Object::Reference(desc_id),
    });

    fonts.set(key.as_bytes(), Object::Reference(font_id));
    resources.set("Font", Object::Dictionary(fonts));
    if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        pd.set("Resources", Object::Dictionary(resources));
    }

    Ok(Some(EmbeddedFontInfo {
        font_key: key,
        widths_1000: metrics.widths_1000,
    }))
}

/// Classify an arbitrary font family name into Standard-14 fallback family ("serif", "mono", "sans").
pub(crate) fn classify_fallback_family(name: &str) -> &'static str {
    let lo = name.to_ascii_lowercase();
    if lo.contains("mono")
        || lo.contains("courier")
        || lo.contains("consolas")
        || lo.contains("code")
        || lo.contains("menlo")
        || lo.contains("lucida console")
    {
        "mono"
    } else if lo.contains("times")
        || lo.contains("serif")
        || lo.contains("georgia")
        || lo.contains("cambria")
        || lo.contains("garamond")
        || lo.contains("palatino")
        || lo.contains("book")
        || lo.contains("constantia")
        || lo.contains("century")
    {
        "serif"
    } else {
        "sans"
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ShapedGlyph {
    /// Two-byte CID stored in the embedded Type0 Identity-H font.
    pub cid: u16,
    /// Horizontal offset from line start in 1000-unit em space (visual position).
    pub x_offset_1000: f32,
    /// Whether this glyph is a zero-width combining mark anchored to its preceding base glyph.
    pub is_mark: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct UnicodeFontFallback {
    pub font_key: String,
    pub font_family: String,
    pub lines: Vec<Vec<ShapedGlyph>>,
    pub line_widths_1000: Vec<f32>,
}

#[derive(Clone, Copy)]
enum ArabicJoin {
    Non,
    Right,
    Dual,
}

#[derive(Clone, Copy)]
struct ArabicForms {
    join: ArabicJoin,
    isolated: char,
    final_form: char,
    initial: Option<char>,
    medial: Option<char>,
}

fn arabic_forms(ch: char) -> Option<ArabicForms> {
    use ArabicJoin::{Dual, Non, Right};
    let (join, isolated, final_form, initial, medial) = match ch {
        '\u{0621}' => (Non, '\u{FE80}', '\u{FE80}', None, None),
        '\u{0622}' => (Right, '\u{FE81}', '\u{FE82}', None, None),
        '\u{0623}' => (Right, '\u{FE83}', '\u{FE84}', None, None),
        '\u{0624}' => (Right, '\u{FE85}', '\u{FE86}', None, None),
        '\u{0625}' => (Right, '\u{FE87}', '\u{FE88}', None, None),
        '\u{0626}' => (
            Dual,
            '\u{FE89}',
            '\u{FE8A}',
            Some('\u{FE8B}'),
            Some('\u{FE8C}'),
        ),
        '\u{0627}' => (Right, '\u{FE8D}', '\u{FE8E}', None, None),
        '\u{0628}' => (
            Dual,
            '\u{FE8F}',
            '\u{FE90}',
            Some('\u{FE91}'),
            Some('\u{FE92}'),
        ),
        '\u{0629}' => (Right, '\u{FE93}', '\u{FE94}', None, None),
        '\u{062A}' => (
            Dual,
            '\u{FE95}',
            '\u{FE96}',
            Some('\u{FE97}'),
            Some('\u{FE98}'),
        ),
        '\u{062B}' => (
            Dual,
            '\u{FE99}',
            '\u{FE9A}',
            Some('\u{FE9B}'),
            Some('\u{FE9C}'),
        ),
        '\u{062C}' => (
            Dual,
            '\u{FE9D}',
            '\u{FE9E}',
            Some('\u{FE9F}'),
            Some('\u{FEA0}'),
        ),
        '\u{062D}' => (
            Dual,
            '\u{FEA1}',
            '\u{FEA2}',
            Some('\u{FEA3}'),
            Some('\u{FEA4}'),
        ),
        '\u{062E}' => (
            Dual,
            '\u{FEA5}',
            '\u{FEA6}',
            Some('\u{FEA7}'),
            Some('\u{FEA8}'),
        ),
        '\u{062F}' => (Right, '\u{FEA9}', '\u{FEAA}', None, None),
        '\u{0630}' => (Right, '\u{FEAB}', '\u{FEAC}', None, None),
        '\u{0631}' => (Right, '\u{FEAD}', '\u{FEAE}', None, None),
        '\u{0632}' => (Right, '\u{FEAF}', '\u{FEB0}', None, None),
        '\u{0633}' => (
            Dual,
            '\u{FEB1}',
            '\u{FEB2}',
            Some('\u{FEB3}'),
            Some('\u{FEB4}'),
        ),
        '\u{0634}' => (
            Dual,
            '\u{FEB5}',
            '\u{FEB6}',
            Some('\u{FEB7}'),
            Some('\u{FEB8}'),
        ),
        '\u{0635}' => (
            Dual,
            '\u{FEB9}',
            '\u{FEBA}',
            Some('\u{FEBB}'),
            Some('\u{FEBC}'),
        ),
        '\u{0636}' => (
            Dual,
            '\u{FEBD}',
            '\u{FEBE}',
            Some('\u{FEBF}'),
            Some('\u{FEC0}'),
        ),
        '\u{0637}' => (
            Dual,
            '\u{FEC1}',
            '\u{FEC2}',
            Some('\u{FEC3}'),
            Some('\u{FEC4}'),
        ),
        '\u{0638}' => (
            Dual,
            '\u{FEC5}',
            '\u{FEC6}',
            Some('\u{FEC7}'),
            Some('\u{FEC8}'),
        ),
        '\u{0639}' => (
            Dual,
            '\u{FEC9}',
            '\u{FECA}',
            Some('\u{FECB}'),
            Some('\u{FECC}'),
        ),
        '\u{063A}' => (
            Dual,
            '\u{FECD}',
            '\u{FECE}',
            Some('\u{FECF}'),
            Some('\u{FED0}'),
        ),
        '\u{0640}' => (
            Dual,
            '\u{0640}',
            '\u{0640}',
            Some('\u{0640}'),
            Some('\u{0640}'),
        ),
        '\u{0641}' => (
            Dual,
            '\u{FED1}',
            '\u{FED2}',
            Some('\u{FED3}'),
            Some('\u{FED4}'),
        ),
        '\u{0642}' => (
            Dual,
            '\u{FED5}',
            '\u{FED6}',
            Some('\u{FED7}'),
            Some('\u{FED8}'),
        ),
        '\u{0643}' => (
            Dual,
            '\u{FED9}',
            '\u{FEDA}',
            Some('\u{FEDB}'),
            Some('\u{FEDC}'),
        ),
        '\u{0644}' => (
            Dual,
            '\u{FEDD}',
            '\u{FEDE}',
            Some('\u{FEDF}'),
            Some('\u{FEE0}'),
        ),
        '\u{0645}' => (
            Dual,
            '\u{FEE1}',
            '\u{FEE2}',
            Some('\u{FEE3}'),
            Some('\u{FEE4}'),
        ),
        '\u{0646}' => (
            Dual,
            '\u{FEE5}',
            '\u{FEE6}',
            Some('\u{FEE7}'),
            Some('\u{FEE8}'),
        ),
        '\u{0647}' => (
            Dual,
            '\u{FEE9}',
            '\u{FEEA}',
            Some('\u{FEEB}'),
            Some('\u{FEEC}'),
        ),
        '\u{0648}' => (Right, '\u{FEED}', '\u{FEEE}', None, None),
        '\u{0649}' => (Right, '\u{FEEF}', '\u{FEF0}', None, None),
        '\u{064A}' => (
            Dual,
            '\u{FEF1}',
            '\u{FEF2}',
            Some('\u{FEF3}'),
            Some('\u{FEF4}'),
        ),
        // Persian / Urdu extensions
        '\u{067E}' => (
            Dual,
            '\u{FB56}',
            '\u{FB57}',
            Some('\u{FB58}'),
            Some('\u{FB59}'),
        ),
        '\u{0686}' => (
            Dual,
            '\u{FB7A}',
            '\u{FB7B}',
            Some('\u{FB7C}'),
            Some('\u{FB7D}'),
        ),
        '\u{0698}' => (Right, '\u{FB8A}', '\u{FB8B}', None, None),
        '\u{06A9}' => (
            Dual,
            '\u{FB8E}',
            '\u{FB8F}',
            Some('\u{FB90}'),
            Some('\u{FB91}'),
        ),
        '\u{06AF}' => (
            Dual,
            '\u{FB92}',
            '\u{FB93}',
            Some('\u{FB94}'),
            Some('\u{FB95}'),
        ),
        '\u{06C0}' => (Right, '\u{FBA4}', '\u{FBA5}', None, None),
        '\u{06C1}' => (
            Dual,
            '\u{FBA6}',
            '\u{FBA7}',
            Some('\u{FBA8}'),
            Some('\u{FBA9}'),
        ),
        '\u{06CC}' => (
            Dual,
            '\u{FBFC}',
            '\u{FBFD}',
            Some('\u{FBFE}'),
            Some('\u{FBFF}'),
        ),
        '\u{06D2}' => (Right, '\u{FBAE}', '\u{FBAF}', None, None),
        _ => return None,
    };
    Some(ArabicForms {
        join,
        isolated,
        final_form,
        initial,
        medial,
    })
}

fn is_arabic_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0610}'..='\u{061A}'
            | '\u{064B}'..='\u{065F}'
            | '\u{0670}'
            | '\u{06D6}'..='\u{06DC}'
            | '\u{06DF}'..='\u{06E4}'
            | '\u{06E7}'..='\u{06E8}'
            | '\u{06EA}'..='\u{06ED}'
    )
}

fn is_rtl_strong(ch: char) -> bool {
    matches!(
        ch,
        '\u{0590}'..='\u{05FF}'
            | '\u{0600}'..='\u{065F}'
            | '\u{066E}'..='\u{06EF}'
            | '\u{06FA}'..='\u{08FF}'
            | '\u{FB1D}'..='\u{FDFD}'
            | '\u{FE70}'..='\u{FEFC}'
    )
}

fn is_digit_char(ch: char) -> bool {
    ch.is_ascii_digit() || matches!(ch, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn is_ltr_strong(ch: char) -> bool {
    ch.is_alphabetic() && !is_rtl_strong(ch)
}

fn mirror_rtl_bracket(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        other => other,
    }
}

fn lam_alef_ligature(next: char, join_prev: bool) -> Option<char> {
    match (next, join_prev) {
        ('\u{0622}', false) => Some('\u{FEF5}'),
        ('\u{0622}', true) => Some('\u{FEF6}'),
        ('\u{0623}', false) => Some('\u{FEF7}'),
        ('\u{0623}', true) => Some('\u{FEF8}'),
        ('\u{0625}', false) => Some('\u{FEF9}'),
        ('\u{0625}', true) => Some('\u{FEFA}'),
        ('\u{0627}', false) => Some('\u{FEFB}'),
        ('\u{0627}', true) => Some('\u{FEFC}'),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunDir {
    Rtl,
    Ltr,
    Num,
}

#[derive(Clone)]
struct LogicalGlyph {
    shaped: char,
    fallback: char,
    logical: String,
    cluster: usize,
    dir: RunDir,
    is_mark: bool,
}

fn shape_unicode_line(line: &str) -> (Vec<LogicalGlyph>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let base_rtl = chars
        .iter()
        .find_map(|&c| {
            if is_rtl_strong(c) {
                Some(true)
            } else if is_ltr_strong(c) {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false);

    // Resolve directional class for each character (digits stay LTR inside RTL runs).
    let mut dirs = vec![if base_rtl { RunDir::Rtl } else { RunDir::Ltr }; chars.len()];
    for (i, &ch) in chars.iter().enumerate() {
        dirs[i] = if is_arabic_combining_mark(ch) {
            if i > 0 {
                dirs[i - 1]
            } else if base_rtl {
                RunDir::Rtl
            } else {
                RunDir::Ltr
            }
        } else if is_digit_char(ch) {
            RunDir::Num
        } else if is_rtl_strong(ch) {
            RunDir::Rtl
        } else if is_ltr_strong(ch) {
            RunDir::Ltr
        } else {
            // Inherit neighboring strong direction for neutrals/punctuation.
            let prev = (0..i).rev().find_map(|j| {
                let c = chars[j];
                if is_rtl_strong(c) {
                    Some(RunDir::Rtl)
                } else if is_ltr_strong(c) {
                    Some(RunDir::Ltr)
                } else {
                    None
                }
            });
            let next = ((i + 1)..chars.len()).find_map(|j| {
                let c = chars[j];
                if is_rtl_strong(c) {
                    Some(RunDir::Rtl)
                } else if is_ltr_strong(c) {
                    Some(RunDir::Ltr)
                } else {
                    None
                }
            });
            match (prev, next) {
                (Some(p), Some(n)) if p == n => p,
                _ if base_rtl => RunDir::Rtl,
                _ => RunDir::Ltr,
            }
        };
    }

    // Group decimal separators strictly between digits into the Num run.
    for i in 1..chars.len().saturating_sub(1) {
        if matches!(chars[i], '.' | ',' | ':' | '/' | '\u{066B}' | '\u{066C}')
            && dirs[i - 1] == RunDir::Num
            && dirs[i + 1] == RunDir::Num
        {
            dirs[i] = RunDir::Num;
        }
    }

    let prev_base_join_next = |idx: usize| -> bool {
        let mut j = idx;
        while j > 0 {
            j -= 1;
            if is_arabic_combining_mark(chars[j]) {
                continue;
            }
            return arabic_forms(chars[j]).is_some_and(|f| matches!(f.join, ArabicJoin::Dual));
        }
        false
    };
    let next_base_join_prev = |idx: usize| -> bool {
        let mut j = idx + 1;
        while j < chars.len() {
            if is_arabic_combining_mark(chars[j]) {
                j += 1;
                continue;
            }
            return arabic_forms(chars[j])
                .is_some_and(|f| matches!(f.join, ArabicJoin::Right | ArabicJoin::Dual));
        }
        false
    };

    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0usize;
    let mut cluster = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let dir = dirs[i];
        if is_arabic_combining_mark(ch) {
            out.push(LogicalGlyph {
                shaped: ch,
                fallback: ch,
                logical: ch.to_string(),
                cluster,
                dir,
                is_mark: true,
            });
            i += 1;
            cluster += 1;
            continue;
        }

        // Lam-Alef mandatory ligature (skipping transparent marks between Lam and Alef).
        if ch == '\u{0644}' {
            let mut look = i + 1;
            while look < chars.len() && is_arabic_combining_mark(chars[look]) {
                look += 1;
            }
            if look < chars.len() {
                let join_prev = prev_base_join_next(i);
                if let Some(lig) = lam_alef_ligature(chars[look], join_prev) {
                    let mut logical = String::new();
                    logical.push(ch);
                    for &mk in &chars[(i + 1)..look] {
                        logical.push(mk);
                    }
                    logical.push(chars[look]);
                    out.push(LogicalGlyph {
                        shaped: lig,
                        fallback: lig,
                        logical,
                        cluster,
                        dir,
                        is_mark: false,
                    });
                    i = look + 1;
                    cluster += 1;
                    continue;
                }
            }
        }

        let shaped = if let Some(forms) = arabic_forms(ch) {
            let jp = prev_base_join_next(i);
            let jn = next_base_join_prev(i);
            match (jp, jn) {
                (true, true) => forms.medial.unwrap_or(forms.final_form),
                (true, false) => forms.final_form,
                (false, true) => forms.initial.unwrap_or(forms.isolated),
                (false, false) => forms.isolated,
            }
        } else if dir == RunDir::Rtl {
            mirror_rtl_bracket(ch)
        } else {
            ch
        };

        out.push(LogicalGlyph {
            shaped,
            fallback: ch,
            logical: ch.to_string(),
            cluster,
            dir,
            is_mark: false,
        });
        i += 1;
        cluster += 1;
    }

    (out, base_rtl)
}

const UNICODE_FALLBACK_ORDER: &[&str] = &[
    "Segoe UI",
    "Arial",
    "Tahoma",
    "Times New Roman",
    "Calibri",
    "Noto Naskh Arabic",
    "Noto Sans Arabic",
    "Amiri",
    "DejaVu Sans",
    "FreeSans",
];

fn encode_utf16be_hex(s: &str) -> String {
    let mut hex = String::with_capacity(s.len() * 4);
    for unit in s.encode_utf16() {
        hex.push_str(&format!("{unit:04X}"));
    }
    hex
}

/// Embed an installed OS TrueType font as a Type0 `Identity-H` font with an explicit `/CIDToGIDMap`,
/// `/W` widths table, and logical `/ToUnicode` CMap so Arabic/Unicode edits display connected
/// glyphs visually while extracting back in exact logical order.
pub(crate) fn embed_unicode_fallback_text(
    doc: &mut Document,
    page_id: ObjectId,
    lines: &[&str],
    preferred_family: Option<&str>,
    bold: bool,
    italic: bool,
) -> Result<UnicodeFontFallback> {
    let shaped_lines: Vec<(Vec<LogicalGlyph>, bool)> =
        lines.iter().map(|l| shape_unicode_line(l)).collect();

    let required_fallbacks: Vec<char> = {
        let mut set = std::collections::BTreeSet::new();
        for (gl, _) in &shaped_lines {
            for g in gl {
                if !g.is_mark && g.fallback != '\r' && g.fallback != '\n' {
                    set.insert(g.fallback);
                }
            }
        }
        set.into_iter().collect()
    };

    let pref_norm = preferred_family
        .map(normalize_family_key)
        .filter(|s| !s.is_empty() && s != "original");

    let mut ranked: Vec<&FontFileEntry> = scanned_fonts().iter().collect();
    ranked.sort_by_key(|e| {
        let pref_rank = if pref_norm.as_deref() == Some(e.norm_family.as_str()) {
            0usize
        } else if let Some(idx) = UNICODE_FALLBACK_ORDER
            .iter()
            .position(|name| normalize_family_key(name) == e.norm_family)
        {
            1 + idx
        } else {
            100
        };
        let b_pen = usize::from(e.bold != bold) * 2;
        let i_pen = usize::from(e.italic != italic);
        (pref_rank, b_pen + i_pen)
    });

    let mut chosen: Option<(&FontFileEntry, Vec<u8>, ParsedTtfMetrics, usize)> = None;
    for entry in ranked {
        let Ok(raw) = std::fs::read(&entry.path) else {
            continue;
        };
        let Some(tables) = parse_tables(&raw) else {
            continue;
        };
        if !os2_allows_embedding(&raw, &tables) {
            continue;
        }
        let Some(cmap_rec) = tables.get(b"cmap") else {
            continue;
        };
        let fmt4 = find_cmap_format4(&raw, *cmap_rec);
        let fmt12 = find_cmap_format12(&raw, *cmap_rec);
        if fmt4.is_none() && fmt12.is_none() {
            continue;
        }
        let all_covered = required_fallbacks
            .iter()
            .all(|&ch| cmap_lookup_char(fmt4, fmt12, ch) != 0);
        if !all_covered {
            continue;
        }
        let Some(metrics) = parse_ttf_full_metrics(&raw, &entry.family) else {
            continue;
        };
        let num_hmetrics = tables
            .get(b"hhea")
            .and_then(|t| raw.get(t.offset..t.offset + t.length))
            .and_then(|b| read_u16_be(b, 34))
            .unwrap_or(1) as usize;
        chosen = Some((entry, raw, metrics, num_hmetrics));
        break;
    }

    let Some((entry, raw, metrics, num_hmetrics)) = chosen else {
        return Err(PdfError::InvalidInput(
            "No installed embeddable TrueType font covers all characters in this edit.".into(),
        ));
    };

    let tables = parse_tables(&raw).ok_or_else(|| {
        PdfError::InvalidInput("Selected system font has invalid table directory.".into())
    })?;
    let cmap_rec = *tables
        .get(b"cmap")
        .ok_or_else(|| PdfError::InvalidInput("Selected system font has no cmap table.".into()))?;
    let hmtx_rec = *tables
        .get(b"hmtx")
        .ok_or_else(|| PdfError::InvalidInput("Selected system font has no hmtx table.".into()))?;
    let fmt4 = find_cmap_format4(&raw, cmap_rec);
    let fmt12 = find_cmap_format12(&raw, cmap_rec);
    let hmtx_b = raw
        .get(hmtx_rec.offset..hmtx_rec.offset + hmtx_rec.length)
        .unwrap_or(&[]);
    let last_hm = num_hmetrics.saturating_sub(1);
    let upem = metrics.units_per_em.max(1) as u32;

    let gid_width_1000 = |gid: u16| -> u16 {
        let idx = (gid as usize).min(last_hm);
        read_u16_be(hmtx_b, idx * 4)
            .map(|adv| ((adv as u32) * 1000 / upem).min(4000) as u16)
            .unwrap_or(500)
    };

    let mut cid_by_pair: HashMap<(u16, String), u16> = HashMap::new();
    let mut cid_to_gid: Vec<u16> = vec![0];
    let mut cid_widths: Vec<u16> = vec![500];
    let mut cid_to_unicode: Vec<(u16, String)> = Vec::new();

    let mut assign_cid = |gid: u16, logical: &str, is_mark: bool| -> u16 {
        let key = (gid, logical.to_string());
        if let Some(&existing) = cid_by_pair.get(&key) {
            return existing;
        }
        let cid = cid_to_gid.len() as u16;
        let w = if is_mark { 0 } else { gid_width_1000(gid) };
        cid_by_pair.insert(key, cid);
        cid_to_gid.push(gid);
        cid_widths.push(w);
        cid_to_unicode.push((cid, logical.to_string()));
        cid
    };

    let mut out_lines: Vec<Vec<ShapedGlyph>> = Vec::with_capacity(shaped_lines.len());
    let mut line_widths_1000: Vec<f32> = Vec::with_capacity(shaped_lines.len());

    for (logical_glyphs, line_rtl) in &shaped_lines {
        // Resolve font glyph IDs and CIDs in logical order first.
        let mut resolved: Vec<(LogicalGlyph, u16, f32)> = Vec::with_capacity(logical_glyphs.len());
        for g in logical_glyphs {
            let mut gid = cmap_lookup_char(fmt4, fmt12, g.shaped);
            if gid == 0 {
                gid = cmap_lookup_char(fmt4, fmt12, g.fallback);
            }
            if gid == 0 && g.logical.len() > g.fallback.len_utf8() {
                // If font lacks Lam-Alef ligature glyph, emit individual letters cleanly.
                for sub_ch in g.logical.chars() {
                    let sgid = cmap_lookup_char(fmt4, fmt12, sub_ch);
                    let smark = is_arabic_combining_mark(sub_ch);
                    let cid = assign_cid(sgid, &sub_ch.to_string(), smark);
                    let adv = if smark {
                        0.0
                    } else {
                        gid_width_1000(sgid) as f32
                    };
                    resolved.push((
                        LogicalGlyph {
                            shaped: sub_ch,
                            fallback: sub_ch,
                            logical: sub_ch.to_string(),
                            cluster: g.cluster,
                            dir: g.dir,
                            is_mark: smark,
                        },
                        cid,
                        adv,
                    ));
                }
                continue;
            }
            let cid = assign_cid(gid, &g.logical, g.is_mark);
            let adv = if g.is_mark {
                0.0
            } else {
                gid_width_1000(gid) as f32
            };
            resolved.push((g.clone(), cid, adv));
        }

        // Partition into directional runs to compute exact visual x offsets.
        let mut runs: Vec<(RunDir, Vec<usize>)> = Vec::new();
        for (idx, (g, _, _)) in resolved.iter().enumerate() {
            if let Some((last_dir, idxs)) = runs.last_mut()
                && *last_dir == g.dir
            {
                idxs.push(idx);
            } else {
                runs.push((g.dir, vec![idx]));
            }
        }
        if *line_rtl {
            runs.reverse();
        }

        let mut x_cursor = 0.0_f32;
        let mut placed: Vec<(usize, usize, ShapedGlyph)> = Vec::with_capacity(resolved.len());
        for (run_dir, mut idxs) in runs {
            if run_dir == RunDir::Rtl {
                idxs.reverse();
            }
            let mut last_base_x = x_cursor;
            for r_idx in idxs {
                let (ref g, cid, adv) = resolved[r_idx];
                let x_off = if g.is_mark {
                    last_base_x
                } else {
                    let pos = x_cursor;
                    last_base_x = pos;
                    x_cursor += adv;
                    pos
                };
                placed.push((
                    g.cluster,
                    r_idx,
                    ShapedGlyph {
                        cid,
                        x_offset_1000: x_off,
                        is_mark: g.is_mark,
                    },
                ));
            }
        }

        // Emit back in logical order so text extraction preserves reading order.
        placed.sort_by_key(|(cluster, orig_idx, _)| (*cluster, *orig_idx));
        out_lines.push(placed.into_iter().map(|(_, _, sg)| sg).collect());
        line_widths_1000.push(x_cursor);
    }

    let (mut resources, mut fonts) = get_page_resources_mut_copy(doc, page_id);
    let mut seq = 1u32;
    let key = loop {
        let candidate = format!("PBUniFallback{seq}");
        if fonts.get(candidate.as_bytes()).is_err() {
            break candidate;
        }
        seq += 1;
    };

    let mut font_enc = ZlibEncoder::new(Vec::new(), Compression::default());
    font_enc.write_all(&raw)?;
    let font_file_id = doc.add_object(Stream::new(
        dictionary! {
            "Length1" => raw.len() as i64,
            "Filter" => "FlateDecode",
        },
        font_enc.finish()?,
    ));

    let mut map_bytes = Vec::with_capacity(cid_to_gid.len() * 2);
    for gid in &cid_to_gid {
        map_bytes.extend_from_slice(&gid.to_be_bytes());
    }
    let mut map_enc = ZlibEncoder::new(Vec::new(), Compression::default());
    map_enc.write_all(&map_bytes)?;
    let cid_map_id = doc.add_object(Stream::new(
        dictionary! {
            "Filter" => "FlateDecode",
        },
        map_enc.finish()?,
    ));

    let mut cmap_src = String::from(
        "/CIDInit /ProcSet findresource begin\n\
         12 dict begin\n\
         begincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n\
         /CMapType 2 def\n\
         1 begincodespacerange\n\
         <0000> <FFFF>\n\
         endcodespacerange\n",
    );
    for chunk in cid_to_unicode.chunks(100) {
        cmap_src.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (cid, logical) in chunk {
            cmap_src.push_str(&format!("<{cid:04X}> <{}>\n", encode_utf16be_hex(logical)));
        }
        cmap_src.push_str("endbfchar\n");
    }
    cmap_src.push_str(
        "endcmap\n\
         CMapName currentdict /CMap defineresource pop\n\
         end\n\
         end\n",
    );
    let tounicode_id = doc.add_object(Stream::new(dictionary! {}, cmap_src.into_bytes()));

    let mut flags: i64 = 32;
    if metrics.is_fixed_pitch {
        flags |= 1;
    }
    if italic || metrics.italic_angle.abs() > 0.5 {
        flags |= 64;
    }
    let stem_v: i64 = if bold { 120 } else { 80 };
    let base_font = format!("PBUNI+{}_{}", metrics.ps_name, if bold { "B" } else { "R" });

    let desc_id = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => Object::Name(base_font.as_bytes().to_vec()),
        "Flags" => flags,
        "FontBBox" => vec![
            (metrics.bbox[0] as i64).into(),
            (metrics.bbox[1] as i64).into(),
            (metrics.bbox[2] as i64).into(),
            (metrics.bbox[3] as i64).into(),
        ],
        "ItalicAngle" => metrics.italic_angle,
        "Ascent" => metrics.ascent as i64,
        "Descent" => metrics.descent as i64,
        "CapHeight" => metrics.cap_height as i64,
        "StemV" => stem_v,
        "FontFile2" => Object::Reference(font_file_id),
    });

    let widths_objs: Vec<Object> = cid_widths
        .iter()
        .skip(1)
        .map(|&w| (w as i64).into())
        .collect();
    let w_array: Vec<Object> = if widths_objs.is_empty() {
        Vec::new()
    } else {
        vec![1i64.into(), Object::Array(widths_objs)]
    };

    let cid_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => Object::Name(base_font.as_bytes().to_vec()),
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0i64,
        },
        "FontDescriptor" => Object::Reference(desc_id),
        "CIDToGIDMap" => Object::Reference(cid_map_id),
        "W" => w_array,
        "DW" => 500i64,
    });

    let type0_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => Object::Name(base_font.as_bytes().to_vec()),
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![Object::Reference(cid_font_id)],
        "ToUnicode" => Object::Reference(tounicode_id),
    });

    fonts.set(key.as_bytes(), Object::Reference(type0_id));
    resources.set("Font", Object::Dictionary(fonts));
    if let Ok(pd) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        pd.set("Resources", Object::Dictionary(resources));
    }

    Ok(UnicodeFontFallback {
        font_key: key,
        font_family: classify_fallback_family(&entry.family).to_string(),
        lines: out_lines,
        line_widths_1000,
    })
}
