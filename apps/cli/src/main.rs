#![forbid(unsafe_code)]

mod mcp;

use clap::{Parser, Subcommand, ValueEnum};
use pdf_core::{
    CompressOptions, CompressPreset, CropMargins, HeaderFooterConfig, ImageExportFormat,
    NormalizedRect, add_header_footer_bates, add_watermark, burst_pdf, compare_pdfs, compress_pdf,
    create_sample_pdf, crop_pages, export_pages_to_images, export_to_docx, export_to_html,
    export_to_markdown, extract_text, fill_form_fields, images_to_pdf, insert_blank_page,
    insert_file_pages_after, insert_image_on_page, inspect_pdf, inspect_signatures, list_bookmarks,
    list_form_fields, merge_pdfs, parse_page_ranges, preflight_audit, protect_pdf, rotate_pages,
    sanitize_metadata, search_text, split_pdf, stamp_signature_png_pages, summarize_pdf,
    unlock_pdf,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "paperbat",
    version,
    about = "Paperbat — Free, fast, 100% offline Adobe Acrobat alternative & MCP server in pure Rust"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliPreset {
    Light,
    Balanced,
    Extreme,
}

impl From<CliPreset> for CompressPreset {
    fn from(value: CliPreset) -> Self {
        match value {
            CliPreset::Light => CompressPreset::Light,
            CliPreset::Balanced => CompressPreset::Balanced,
            CliPreset::Extreme => CompressPreset::Extreme,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliImageFormat {
    Png,
    Jpeg,
}

impl From<CliImageFormat> for ImageExportFormat {
    fn from(value: CliImageFormat) -> Self {
        match value {
            CliImageFormat::Png => ImageExportFormat::Png,
            CliImageFormat::Jpeg => ImageExportFormat::Jpeg,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Inspect PDF metadata, page count, dimensions, and encryption status
    Inspect {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Extract text from all or specific pages (e.g. --pages "1-3, 5")
    Text {
        input: PathBuf,
        #[arg(long)]
        pages: Option<String>,
    },
    /// Merge multiple PDF files into a single PDF
    Merge {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
    },
    /// Split / extract selected pages (e.g. --pages "1-3, 5, 8-10")
    Split {
        input: PathBuf,
        #[arg(short, long)]
        pages: String,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Burst a PDF into chunk files of N pages each
    Burst {
        input: PathBuf,
        #[arg(long, default_value_t = 1)]
        pages_per_chunk: u32,
        #[arg(short, long)]
        output_dir: PathBuf,
    },
    /// Rotate all or specific pages by 90, 180, or 270 degrees
    Rotate {
        input: PathBuf,
        #[arg(short, long)]
        degrees: i32,
        #[arg(long)]
        pages: Option<String>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Insert a blank A4 page after the given 1-based page number (0 inserts at start)
    InsertBlank {
        input: PathBuf,
        #[arg(long, default_value_t = 0)]
        after: u32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Insert all pages from a PDF, Word (.docx), or image after the given 1-based page (0 inserts at start)
    InsertFile {
        input: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value_t = 0)]
        after: u32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Insert an image (PNG, JPEG, WebP) onto a PDF page
    InsertImage {
        input: PathBuf,
        #[arg(long)]
        image: PathBuf,
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 0.10)]
        x: f32,
        #[arg(long, default_value_t = 0.10)]
        y: f32,
        #[arg(long, default_value_t = 0.35)]
        width: f32,
        #[arg(long, default_value_t = 0.25)]
        height: f32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Compress a PDF by re-encoding large embedded images and compacting object streams
    Compress {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum, default_value = "balanced")]
        preset: CliPreset,
    },
    /// Stamp a transparent PNG signature onto one or more PDF pages
    Sign {
        input: PathBuf,
        #[arg(long)]
        signature: PathBuf,
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Optional page list or range (e.g. "1,3-5" or "all")
        #[arg(long)]
        pages: Option<String>,
        #[arg(long, default_value_t = 0.60)]
        x: f32,
        #[arg(long, default_value_t = 0.80)]
        y: f32,
        #[arg(long, default_value_t = 0.25)]
        width: f32,
        #[arg(long, default_value_t = 0.08)]
        height: f32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Inspect digital signature fields, certificate details, and byte-range digest integrity
    Signatures {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Export PDF pages as PNG or JPEG images using pure-Rust hayro rendering
    ToImages {
        input: PathBuf,
        #[arg(short, long)]
        output_dir: PathBuf,
        #[arg(long, value_enum, default_value = "png")]
        format: CliImageFormat,
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
        #[arg(long)]
        pages: Option<String>,
    },
    /// Export a PDF to a valid Office Open XML (.docx) Word document
    ExportDocx {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export a PDF to clean Markdown (.md)
    ExportMd {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export a PDF to a standalone responsive HTML document (.html)
    ExportHtml {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Convert one or more images (PNG, JPG, WebP) into a PDF
    FromImages {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(required = true)]
        images: Vec<PathBuf>,
    },
    /// Password-protect a PDF using PDF 2.0 AES-256 encryption
    Protect {
        input: PathBuf,
        #[arg(short, long)]
        password: String,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Remove password protection from an encrypted PDF
    Unlock {
        input: PathBuf,
        #[arg(short, long)]
        password: String,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Add a centered diagonal watermark across every page
    Watermark {
        input: PathBuf,
        #[arg(short, long)]
        text: String,
        #[arg(long, default_value_t = 0.22)]
        opacity: f32,
        #[arg(long, default_value_t = 54.0)]
        size: f32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Crop page margins (fractions 0.0..=0.4) via PDF /CropBox
    Crop {
        input: PathBuf,
        #[arg(long, default_value_t = 0.05)]
        top: f32,
        #[arg(long, default_value_t = 0.05)]
        bottom: f32,
        #[arg(long, default_value_t = 0.05)]
        left: f32,
        #[arg(long, default_value_t = 0.05)]
        right: f32,
        #[arg(long)]
        pages: Option<String>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Add headers, footers, page numbers, and sequential Bates numbering
    Bates {
        input: PathBuf,
        #[arg(long)]
        header: Option<String>,
        #[arg(long)]
        footer: Option<String>,
        #[arg(long)]
        page_numbers: bool,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long, default_value_t = 1)]
        start: u32,
        #[arg(long, default_value_t = 9.0)]
        font_size: f32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Strip hidden /Info and XMP /Metadata for privacy hygiene
    Sanitize {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Visually and textually compare two PDFs on a given 1-based page
    Compare {
        a: PathBuf,
        b: PathBuf,
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long)]
        diff_output: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Offline extractive summary with word count, reading time, and key points
    Summary {
        input: PathBuf,
        #[arg(long, default_value_t = 5)]
        max_points: usize,
        #[arg(long)]
        json: bool,
    },
    /// Run a print & archival preflight audit (fonts, images, metadata, encryption, score)
    Preflight {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List document bookmarks / outlines
    Bookmarks {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List interactive AcroForm fields in a PDF
    Forms {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Fill interactive AcroForm fields from key=value pairs (e.g. --field name=Alice)
    FillForms {
        input: PathBuf,
        #[arg(long = "field", required = true)]
        fields: Vec<String>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Search for text across all pages of a PDF
    Search { input: PathBuf, query: String },
    /// Generate a clean multi-page sample PDF for testing
    Sample {
        #[arg(short, long, default_value = "sample.pdf")]
        output: PathBuf,
        #[arg(long, default_value_t = 3)]
        pages: u32,
    },
    /// Start the native Model Context Protocol (MCP) JSON-RPC server over stdio
    Mcp {
        /// Restrict all MCP input reads to files inside these directories (repeatable)
        #[arg(long = "read-root")]
        read_roots: Vec<PathBuf>,
        /// Restrict all MCP output writes to paths inside these directories (repeatable)
        #[arg(long = "write-root")]
        write_roots: Vec<PathBuf>,
        /// Disable and hide all mutating/exporting MCP tools (inspection only)
        #[arg(long)]
        read_only: bool,
        /// Reject input files larger than this size in MiB (default: 100)
        #[arg(long, default_value_t = 100)]
        max_file_mb: u64,
    },
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Inspect { input, json } => {
            let meta = inspect_pdf(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&meta)?);
            } else {
                println!("File:       {}", meta.file_name);
                println!("Size:       {}", format_bytes(meta.file_size_bytes));
                println!("PDF Ver:    {}", meta.pdf_version);
                println!("Pages:      {}", meta.page_count);
                println!("Encrypted:  {}", meta.encrypted);
                if let Some(t) = &meta.title {
                    println!("Title:      {t}");
                }
                if let Some(a) = &meta.author {
                    println!("Author:     {a}");
                }
            }
        }
        Commands::Text { input, pages } => {
            let selected = match pages {
                Some(spec) => {
                    let meta = inspect_pdf(&input)?;
                    Some(parse_page_ranges(&spec, meta.page_count)?)
                }
                None => None,
            };
            let text = extract_text(&input, selected.as_deref())?;
            println!("{text}");
        }
        Commands::Merge { output, inputs } => {
            let count = merge_pdfs(&inputs, &output)?;
            println!(
                "Merged {} files ({count} pages) -> {}",
                inputs.len(),
                output.display()
            );
        }
        Commands::Split {
            input,
            pages,
            output,
        } => {
            let count = split_pdf(&input, &pages, &output)?;
            println!("Extracted {count} pages -> {}", output.display());
        }
        Commands::Burst {
            input,
            pages_per_chunk,
            output_dir,
        } => {
            let parts = burst_pdf(&input, pages_per_chunk, &output_dir)?;
            println!(
                "Burst into {} PDF chunk(s) in {}",
                parts.len(),
                output_dir.display()
            );
        }
        Commands::Rotate {
            input,
            degrees,
            pages,
            output,
        } => {
            let selected = match pages {
                Some(spec) => {
                    let meta = inspect_pdf(&input)?;
                    Some(parse_page_ranges(&spec, meta.page_count)?)
                }
                None => None,
            };
            rotate_pages(&input, selected.as_deref(), degrees, &output)?;
            println!("Rotated by {degrees}° -> {}", output.display());
        }
        Commands::InsertBlank {
            input,
            after,
            output,
        } => {
            let total = insert_blank_page(&input, after, &output)?;
            println!(
                "Inserted blank page after page {after} (now {total} pages) -> {}",
                output.display()
            );
        }
        Commands::InsertFile {
            input,
            file,
            after,
            output,
        } => {
            let inserted = insert_file_pages_after(&input, &file, after, &output)?;
            println!(
                "Inserted {inserted} page(s) from {} -> {}",
                file.display(),
                output.display()
            );
        }
        Commands::InsertImage {
            input,
            image,
            page,
            x,
            y,
            width,
            height,
            output,
        } => {
            insert_image_on_page(
                &input,
                page,
                &image,
                NormalizedRect {
                    x,
                    y,
                    width,
                    height,
                },
                &output,
            )?;
            println!("Inserted image on page {page} -> {}", output.display());
        }
        Commands::Compress {
            input,
            output,
            preset,
        } => {
            let opts = CompressOptions::from_preset(preset.into());
            let report = compress_pdf(&input, opts, &output)?;
            println!(
                "Compressed {} -> {} ({:.1}% smaller, {} images re-encoded)",
                format_bytes(report.original_bytes),
                format_bytes(report.compressed_bytes),
                report.reduction_percent,
                report.images_recompressed
            );
        }
        Commands::Sign {
            input,
            signature,
            page,
            pages,
            x,
            y,
            width,
            height,
            output,
        } => {
            let sig_bytes = std::fs::read(&signature)?;
            let target_pages = match pages.as_deref() {
                Some(spec) if spec.trim().eq_ignore_ascii_case("all") => {
                    let meta = inspect_pdf(&input)?;
                    (1..=meta.page_count).collect::<Vec<_>>()
                }
                Some(spec) => {
                    let meta = inspect_pdf(&input)?;
                    parse_page_ranges(spec, meta.page_count)?
                }
                None => vec![page],
            };
            stamp_signature_png_pages(
                &input,
                &target_pages,
                &sig_bytes,
                NormalizedRect {
                    x,
                    y,
                    width,
                    height,
                },
                &output,
            )?;
            println!(
                "Stamped signature on {} page(s) -> {}",
                target_pages.len(),
                output.display()
            );
        }
        Commands::Signatures { input, json } => {
            let sigs = inspect_signatures(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&sigs)?);
            } else if sigs.is_empty() {
                println!("No digital signature fields found in {}", input.display());
            } else {
                for s in &sigs {
                    println!(
                        "{} (page {}): {} - {}",
                        s.field_name,
                        s.page.map(|p| p.to_string()).unwrap_or_else(|| "?".into()),
                        s.integrity_status,
                        s.integrity_detail
                    );
                    if let Some(ref signer) = s.signer_name {
                        println!("  Signer: {signer}");
                    }
                    if let Some(ref reason) = s.reason {
                        println!("  Reason: {reason}");
                    }
                    if let Some(ref loc) = s.location {
                        println!("  Location: {loc}");
                    }
                    if let Some(ref time) = s.signing_time {
                        println!("  Time: {time}");
                    }
                    if let Some(ref cert) = s.certificate {
                        println!("  Subject: {}", cert.subject);
                        println!("  Issuer: {}", cert.issuer);
                        println!("  Valid: {} to {}", cert.not_before, cert.not_after);
                        println!(
                            "  Digest: {} | Alg: {}",
                            cert.digest_algorithm, cert.signature_algorithm
                        );
                        println!("  SHA-256: {}", cert.sha256_fingerprint);
                    }
                }
            }
        }
        Commands::ToImages {
            input,
            output_dir,
            format,
            dpi,
            pages,
        } => {
            let selected = match pages {
                Some(spec) => {
                    let meta = inspect_pdf(&input)?;
                    Some(parse_page_ranges(&spec, meta.page_count)?)
                }
                None => None,
            };
            let written = export_pages_to_images(
                &input,
                &output_dir,
                format.into(),
                dpi,
                selected.as_deref(),
            )?;
            println!(
                "Exported {} page images to {}",
                written.len(),
                output_dir.display()
            );
        }
        Commands::ExportDocx { input, output } => {
            let pages = export_to_docx(&input, &output)?;
            println!("Exported {pages} pages to DOCX -> {}", output.display());
        }
        Commands::ExportMd { input, output } => {
            let pages = export_to_markdown(&input, &output)?;
            println!("Exported {pages} pages to Markdown -> {}", output.display());
        }
        Commands::ExportHtml { input, output } => {
            let pages = export_to_html(&input, &output)?;
            println!("Exported {pages} pages to HTML -> {}", output.display());
        }
        Commands::FromImages { output, images } => {
            let count = images_to_pdf(&images, &output)?;
            println!("Created {count}-page PDF -> {}", output.display());
        }
        Commands::Protect {
            input,
            password,
            output,
        } => {
            protect_pdf(&input, &password, None, &output)?;
            println!("Encrypted PDF with AES-256 -> {}", output.display());
        }
        Commands::Unlock {
            input,
            password,
            output,
        } => {
            unlock_pdf(&input, &password, &output)?;
            println!("Unlocked PDF -> {}", output.display());
        }
        Commands::Watermark {
            input,
            text,
            opacity,
            size,
            output,
        } => {
            let count = add_watermark(&input, &text, opacity, size, &output)?;
            println!("Watermarked {count} pages -> {}", output.display());
        }
        Commands::Crop {
            input,
            top,
            bottom,
            left,
            right,
            pages,
            output,
        } => {
            let selected = match pages {
                Some(spec) => {
                    let meta = inspect_pdf(&input)?;
                    Some(parse_page_ranges(&spec, meta.page_count)?)
                }
                None => None,
            };
            let cropped = crop_pages(
                &input,
                CropMargins {
                    top,
                    bottom,
                    left,
                    right,
                },
                selected.as_deref(),
                &output,
            )?;
            println!("Cropped {cropped} page(s) -> {}", output.display());
        }
        Commands::Bates {
            input,
            header,
            footer,
            page_numbers,
            prefix,
            start,
            font_size,
            output,
        } => {
            let count = add_header_footer_bates(
                &input,
                &HeaderFooterConfig {
                    header_text: header,
                    footer_text: footer,
                    include_page_numbers: page_numbers,
                    bates_prefix: prefix,
                    bates_start: start,
                    font_size,
                },
                &output,
            )?;
            println!(
                "Applied headers/footers/Bates to {count} page(s) -> {}",
                output.display()
            );
        }
        Commands::Sanitize { input, output } => {
            let stripped = sanitize_metadata(&input, &output)?;
            println!(
                "Stripped {stripped} metadata object(s) -> {}",
                output.display()
            );
        }
        Commands::Compare {
            a,
            b,
            page,
            diff_output,
            json,
        } => {
            let report = compare_pdfs(&a, &b, page)?;
            if let Some(ref png_path) = diff_output {
                std::fs::write(png_path, &report.diff_png_bytes)?;
            }
            if json {
                let summary_json = serde_json::json!({
                    "page_number": report.page_number,
                    "pages_a": report.pages_a,
                    "pages_b": report.pages_b,
                    "diff_pixel_percent": report.diff_pixel_percent,
                    "added_lines": report.added_lines,
                    "removed_lines": report.removed_lines,
                    "diff_output": diff_output,
                });
                println!("{}", serde_json::to_string_pretty(&summary_json)?);
            } else {
                println!(
                    "Page {} diff: {:.2}% pixels changed (A: {} pages, B: {} pages)",
                    report.page_number, report.diff_pixel_percent, report.pages_a, report.pages_b
                );
                if !report.added_lines.is_empty() {
                    println!("Added lines:");
                    for l in &report.added_lines {
                        println!("  + {l}");
                    }
                }
                if !report.removed_lines.is_empty() {
                    println!("Removed lines:");
                    for l in &report.removed_lines {
                        println!("  - {l}");
                    }
                }
                if let Some(ref png_path) = diff_output {
                    println!("Saved visual diff -> {}", png_path.display());
                }
            }
        }
        Commands::Summary {
            input,
            max_points,
            json,
        } => {
            let summary = summarize_pdf(&input, max_points)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Pages: {} | Words: {} | Est. Read: {} min",
                    summary.page_count, summary.word_count, summary.estimated_read_minutes
                );
                println!("Key Points:");
                for pt in &summary.key_points {
                    println!("  - {pt}");
                }
            }
        }
        Commands::Preflight { input, json } => {
            let report = preflight_audit(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Preflight Score: {}/100", report.score);
                println!(
                    "PDF {} | {} pages | {} | Encrypted: {}",
                    report.pdf_version,
                    report.page_count,
                    format_bytes(report.file_size_bytes),
                    report.encrypted
                );
                println!(
                    "Fonts: {} ({} unembedded) | Images: {} ({} low-res) | Metadata: {}",
                    report.font_count,
                    report.unembedded_fonts.len(),
                    report.image_count,
                    report.low_res_images.len(),
                    report.has_metadata
                );
                if report.issues.is_empty() {
                    println!("Issues: None");
                } else {
                    println!("Issues:");
                    for issue in &report.issues {
                        println!("  - {issue}");
                    }
                }
            }
        }
        Commands::Bookmarks { input, json } => {
            let items = list_bookmarks(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if items.is_empty() {
                println!("No bookmarks found.");
            } else {
                for b in items {
                    let indent = "  ".repeat(b.depth as usize);
                    match b.page_number {
                        Some(p) => println!("{indent}- {} (p. {p})", b.title),
                        None => println!("{indent}- {}", b.title),
                    }
                }
            }
        }
        Commands::Forms { input, json } => {
            let fields = list_form_fields(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&fields)?);
            } else if fields.is_empty() {
                println!("No form fields found.");
            } else {
                for f in fields {
                    let ro = if f.read_only { " [read-only]" } else { "" };
                    println!("- {} ({}){ro} = {:?}", f.name, f.field_type, f.value);
                }
            }
        }
        Commands::FillForms {
            input,
            fields,
            output,
        } => {
            let mut map = HashMap::new();
            for pair in fields {
                let Some((k, v)) = pair.split_once('=') else {
                    return Err(format!("Invalid --field '{pair}', expected key=value").into());
                };
                map.insert(k.to_string(), v.to_string());
            }
            let updated = fill_form_fields(&input, &map, &output)?;
            println!("Updated {updated} form field(s) -> {}", output.display());
        }
        Commands::Search { input, query } => {
            let hits = search_text(&input, &query)?;
            if hits.is_empty() {
                println!("No matches found for '{query}'.");
            } else {
                for h in hits {
                    println!(
                        "Page {} ({} match): ...{}...",
                        h.page_number, h.match_count, h.snippet
                    );
                }
            }
        }
        Commands::Sample { output, pages } => {
            create_sample_pdf(&output, pages)?;
            println!("Created {pages}-page sample PDF -> {}", output.display());
        }
        Commands::Mcp {
            read_roots,
            write_roots,
            read_only,
            max_file_mb,
        } => {
            let policy =
                mcp::McpSecurityPolicy::new(read_roots, write_roots, read_only, max_file_mb)?;
            mcp::serve_stdio(&policy)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
