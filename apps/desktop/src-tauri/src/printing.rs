use pdf_core::{ImageExportFormat, export_pages_to_images, inspect_pdf, parse_page_ranges};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static PRINT_JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
pub struct PrinterListInfo {
    pub default_printer: Option<String>,
    pub printers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintJobOptions {
    pub path: String,
    pub printer: Option<String>,
    pub pages: Option<String>,
    pub copies: u32,
    pub orientation: String,
    pub fit_to_page: bool,
    pub dpi: Option<u32>,
    #[serde(default)]
    pub scale_mode: String,
    #[serde(default)]
    pub scale_percent: Option<u32>,
    #[serde(default)]
    pub margin_mm: Option<f32>,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default)]
    pub page_subset: Option<String>,
    #[serde(default)]
    pub reverse_order: bool,
}

#[cfg(target_os = "windows")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowsPrintJobManifest {
    printer: Option<String>,
    document_name: String,
    copies: u32,
    orientation: String,
    scale_mode: String,
    scale_percent: u32,
    margin_mm: f32,
    grayscale: bool,
    dpi: u32,
    files: Vec<String>,
}

#[cfg(target_os = "windows")]
const WINDOWS_PRINT_SCRIPT: &str = r#"param([string]$ManifestPath)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$raw = Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8
$job = $raw | ConvertFrom-Json
$files = @($job.files)
if ($files.Count -eq 0) {
    throw 'No pages to print.'
}
$doc = New-Object System.Drawing.Printing.PrintDocument
try {
    $doc.DocumentName = [string]$job.documentName
    if (-not [string]::IsNullOrWhiteSpace([string]$job.printer)) {
        $doc.PrinterSettings.PrinterName = [string]$job.printer
    }
    if (-not $doc.PrinterSettings.IsValid) {
        throw "Selected printer is not valid or unavailable: $($doc.PrinterSettings.PrinterName)"
    }
    $copies = [int]$job.copies
    if ($copies -lt 1) { $copies = 1 }
    if ($copies -gt 99) { $copies = 99 }
    $doc.PrinterSettings.Copies = [int16]$copies
    $doc.PrintController = New-Object System.Drawing.Printing.StandardPrintController
    $doc.DefaultPageSettings.Margins = New-Object System.Drawing.Printing.Margins(0, 0, 0, 0)
    $doc.OriginAtMargins = $false

    $script:pageIdx = 0
    $orientation = ([string]$job.orientation).ToLowerInvariant()
    $scaleMode = ([string]$job.scaleMode).ToLowerInvariant()
    $scalePct = [double]$job.scalePercent
    if ($scalePct -lt 25.0) { $scalePct = 25.0 }
    if ($scalePct -gt 200.0) { $scalePct = 200.0 }
    $marginMm = [double]$job.marginMm
    if ($marginMm -lt 0.0) { $marginMm = 0.0 }
    if ($marginMm -gt 30.0) { $marginMm = 30.0 }
    $marginUnits = ($marginMm / 25.4) * 100.0
    $grayscale = [bool]$job.grayscale
    $dpi = [double]$job.dpi
    if ($dpi -lt 72.0) { $dpi = 200.0 }

    $doc.add_QueryPageSettings({
        param($sender, $e)
        if ($script:pageIdx -ge $files.Count) { return }
        if ($orientation -eq 'landscape') {
            $e.PageSettings.Landscape = $true
        } elseif ($orientation -eq 'portrait') {
            $e.PageSettings.Landscape = $false
        } else {
            $probe = [System.Drawing.Image]::FromFile([string]$files[$script:pageIdx])
            try {
                $e.PageSettings.Landscape = ($probe.Width -gt $probe.Height)
            } finally {
                $probe.Dispose()
            }
        }
    })

    $doc.add_PrintPage({
        param($sender, $e)
        $imgPath = [string]$files[$script:pageIdx]
        $img = [System.Drawing.Image]::FromFile($imgPath)
        $ia = $null
        try {
            $g = $e.Graphics
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality

            $clip = $g.VisibleClipBounds
            if ($clip.Width -lt 10 -or $clip.Height -lt 10) {
                $clip = [System.Drawing.RectangleF]::new(
                    [float]$e.PageBounds.X,
                    [float]$e.PageBounds.Y,
                    [float]$e.PageBounds.Width,
                    [float]$e.PageBounds.Height
                )
            }

            $workLeft = [double]$clip.Left + $marginUnits
            $workTop = [double]$clip.Top + $marginUnits
            $workW = [Math]::Max(20.0, [double]$clip.Width - (2.0 * $marginUnits))
            $workH = [Math]::Max(20.0, [double]$clip.Height - (2.0 * $marginUnits))

            if ($scaleMode -eq 'actual') {
                $drawW = ([double]$img.Width / $dpi) * 100.0
                $drawH = ([double]$img.Height / $dpi) * 100.0
            } elseif ($scaleMode -eq 'custom') {
                $factor = $scalePct / 100.0
                $drawW = ([double]$img.Width / $dpi) * 100.0 * $factor
                $drawH = ([double]$img.Height / $dpi) * 100.0 * $factor
            } else {
                $scaleX = $workW / [double]$img.Width
                $scaleY = $workH / [double]$img.Height
                $scale = [Math]::Min($scaleX, $scaleY)
                $drawW = [double]$img.Width * $scale
                $drawH = [double]$img.Height * $scale
            }

            $drawX = $workLeft + ($workW - $drawW) * 0.5
            $drawY = $workTop + ($workH - $drawH) * 0.5

            if ($grayscale) {
                $rows = New-Object 'float[][]' 5
                $rows[0] = [float[]]@(0.299, 0.299, 0.299, 0.0, 0.0)
                $rows[1] = [float[]]@(0.587, 0.587, 0.587, 0.0, 0.0)
                $rows[2] = [float[]]@(0.114, 0.114, 0.114, 0.0, 0.0)
                $rows[3] = [float[]]@(0.0, 0.0, 0.0, 1.0, 0.0)
                $rows[4] = [float[]]@(0.0, 0.0, 0.0, 0.0, 1.0)
                $cm = New-Object System.Drawing.Imaging.ColorMatrix(,$rows)
                $ia = New-Object System.Drawing.Imaging.ImageAttributes
                $ia.SetColorMatrix($cm)
                $destInt = [System.Drawing.Rectangle]::new(
                    [int][Math]::Round($drawX),
                    [int][Math]::Round($drawY),
                    [int][Math]::Max(1, [Math]::Round($drawW)),
                    [int][Math]::Max(1, [Math]::Round($drawH))
                )
                $g.DrawImage($img, $destInt, 0, 0, $img.Width, $img.Height, [System.Drawing.GraphicsUnit]::Pixel, $ia)
            } else {
                $dest = [System.Drawing.RectangleF]::new([float]$drawX, [float]$drawY, [float]$drawW, [float]$drawH)
                $g.DrawImage($img, $dest)
            }
        } finally {
            if ($null -ne $ia) { $ia.Dispose() }
            $img.Dispose()
        }

        $script:pageIdx++
        $e.HasMorePages = ($script:pageIdx -lt $files.Count)
    })

    $doc.Print()
} finally {
    $doc.Dispose()
}
"#;

#[tauri::command]
pub async fn cmd_list_printers() -> Result<PrinterListInfo, String> {
    tauri::async_runtime::spawn_blocking(list_printers_blocking)
        .await
        .map_err(|e| e.to_string())?
}

fn list_printers_blocking() -> Result<PrinterListInfo, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
            Add-Type -AssemblyName System.Drawing; \
            $ps = New-Object System.Drawing.Printing.PrinterSettings; \
            if ($ps.IsValid -and -not [string]::IsNullOrWhiteSpace($ps.PrinterName)) { \
                Write-Output (\"DEFAULT`t\" + $ps.PrinterName) \
            }; \
            foreach ($p in [System.Drawing.Printing.PrinterSettings]::InstalledPrinters) { \
                Write-Output (\"PRINTER`t\" + $p) \
            }";
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to query Windows printers: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Could not list Windows printers.".to_string()
            } else {
                err
            });
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut default_printer: Option<String> = None;
        let mut printers: Vec<String> = Vec::new();
        for line in stdout.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix("DEFAULT\t") {
                let name = name.trim();
                if !name.is_empty() {
                    default_printer = Some(name.to_string());
                }
            } else if let Some(name) = line.strip_prefix("PRINTER\t") {
                let name = name.trim();
                if !name.is_empty() && !printers.iter().any(|existing| existing == name) {
                    printers.push(name.to_string());
                }
            }
        }
        if let Some(ref def) = default_printer
            && !printers.iter().any(|p| p == def)
        {
            printers.insert(0, def.clone());
        }
        Ok(PrinterListInfo {
            default_printer,
            printers,
        })
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let mut default_printer: Option<String> = None;
        if let Ok(out) = std::process::Command::new("lpstat").arg("-d").output()
            && out.status.success()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some((_, rhs)) = stdout.split_once(':') {
                let name = rhs.trim();
                if !name.is_empty() {
                    default_printer = Some(name.to_string());
                }
            }
        }
        let mut printers: Vec<String> = Vec::new();
        if let Ok(out) = std::process::Command::new("lpstat").arg("-a").output()
            && out.status.success()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Some(name) = line.split_whitespace().next()
                    && !name.is_empty()
                    && !printers.iter().any(|existing| existing == name)
                {
                    printers.push(name.to_string());
                }
            }
        }
        Ok(PrinterListInfo {
            default_printer,
            printers,
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Ok(PrinterListInfo {
            default_printer: None,
            printers: Vec::new(),
        })
    }
}

#[tauri::command]
pub async fn cmd_print_pdf(opts: PrintJobOptions) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || print_pdf_blocking(opts))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) fn resolve_print_pages(
    total_pages: u32,
    pages_spec: Option<&str>,
    subset: Option<&str>,
    reverse: bool,
) -> Result<Vec<u32>, String> {
    if total_pages == 0 {
        return Err("Document has no pages to print.".to_string());
    }
    let mut pages: Vec<u32> = match pages_spec {
        Some(spec) if !spec.trim().is_empty() => {
            parse_page_ranges(spec.trim(), total_pages).map_err(|e| e.to_string())?
        }
        _ => (1..=total_pages).collect(),
    };
    match subset.unwrap_or("all").trim().to_ascii_lowercase().as_str() {
        "odd" => pages.retain(|p| p % 2 == 1),
        "even" => pages.retain(|p| p % 2 == 0),
        _ => {}
    }
    if reverse {
        pages.reverse();
    }
    if pages.is_empty() {
        return Err("No pages match the selected print range and subset.".to_string());
    }
    Ok(pages)
}

fn print_pdf_blocking(opts: PrintJobOptions) -> Result<u32, String> {
    let pdf_path = PathBuf::from(&opts.path);
    if !pdf_path.exists() {
        return Err("PDF file does not exist.".to_string());
    }
    let meta = inspect_pdf(&pdf_path).map_err(|e| e.to_string())?;
    let selected_pages = resolve_print_pages(
        meta.page_count,
        opts.pages.as_deref(),
        opts.page_subset.as_deref(),
        opts.reverse_order,
    )?;

    let copies = opts.copies.clamp(1, 99);
    let dpi = opts.dpi.unwrap_or(200).clamp(150, 300);
    let orientation = match opts.orientation.trim().to_ascii_lowercase().as_str() {
        "portrait" => "portrait",
        "landscape" => "landscape",
        _ => "auto",
    };
    let scale_mode = match opts.scale_mode.trim().to_ascii_lowercase().as_str() {
        "fit" => "fit",
        "actual" => "actual",
        "custom" => "custom",
        _ if opts.fit_to_page => "fit",
        _ => "actual",
    };
    let scale_percent = opts.scale_percent.unwrap_or(100).clamp(25, 200);
    let margin_mm = opts.margin_mm.unwrap_or(0.0).clamp(0.0, 30.0);
    let grayscale = opts.grayscale;
    let doc_name = pdf_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Paperbat Document".to_string());
    let printer = opts
        .printer
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let seq = PRINT_JOB_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_dir =
            std::env::temp_dir().join(format!("paperbat-print-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;

        let result = (|| -> Result<u32, String> {
            let rendered_paths = export_pages_to_images(
                &pdf_path,
                &tmp_dir,
                ImageExportFormat::Png,
                dpi as f32,
                Some(&selected_pages),
            )
            .map_err(|e| e.to_string())?;

            let files: Vec<String> = rendered_paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();

            let manifest = WindowsPrintJobManifest {
                printer,
                document_name: doc_name,
                copies,
                orientation: orientation.to_string(),
                scale_mode: scale_mode.to_string(),
                scale_percent,
                margin_mm,
                grayscale,
                dpi,
                files,
            };
            let manifest_path = tmp_dir.join("job.json");
            let script_path = tmp_dir.join("print_job.ps1");
            let json = serde_json::to_string(&manifest).map_err(|e| e.to_string())?;
            std::fs::write(&manifest_path, json).map_err(|e| e.to_string())?;
            std::fs::write(&script_path, WINDOWS_PRINT_SCRIPT).map_err(|e| e.to_string())?;

            let out = std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &script_path.to_string_lossy(),
                    &manifest_path.to_string_lossy(),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed to start Windows print spooler helper: {e}"))?;

            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let msg = if !stderr.is_empty() { stderr } else { stdout };
                return Err(if msg.is_empty() {
                    "Windows printing failed.".to_string()
                } else {
                    msg
                });
            }

            Ok(selected_pages.len() as u32)
        })();

        let _ = std::fs::remove_dir_all(&tmp_dir);
        result
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let full_range = selected_pages.len() == meta.page_count as usize
            && selected_pages
                .iter()
                .enumerate()
                .all(|(i, &p)| p == (i as u32) + 1);
        let mut temp_pdf: Option<PathBuf> = None;
        let target_path = if full_range {
            pdf_path.clone()
        } else {
            let seq = PRINT_JOB_SEQ.fetch_add(1, Ordering::Relaxed);
            let out_pdf = std::env::temp_dir()
                .join(format!("paperbat-print-{}-{seq}.pdf", std::process::id()));
            let spec = selected_pages
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            pdf_core::split_pdf(&pdf_path, &spec, &out_pdf).map_err(|e| e.to_string())?;
            temp_pdf = Some(out_pdf.clone());
            out_pdf
        };

        let mut cmd = std::process::Command::new("lp");
        if let Some(ref p) = printer {
            cmd.arg("-d").arg(p);
        }
        cmd.arg("-n").arg(copies.to_string());
        cmd.arg("-t").arg(&doc_name);
        match scale_mode {
            "fit" => {
                cmd.args(["-o", "fit-to-page"]);
            }
            "custom" => {
                cmd.args(["-o", &format!("scaling={scale_percent}")]);
            }
            _ => {}
        }
        if margin_mm > 0.5 {
            let pt = (margin_mm * 2.834_645_7).round() as u32;
            for edge in ["page-left", "page-right", "page-top", "page-bottom"] {
                cmd.args(["-o", &format!("{edge}={pt}")]);
            }
        }
        if grayscale {
            cmd.args(["-o", "ColorModel=Gray"]);
        }
        if orientation == "landscape" {
            cmd.args(["-o", "landscape"]);
        } else if orientation == "portrait" {
            cmd.args(["-o", "portrait"]);
        }
        cmd.arg(&target_path);

        let out = cmd
            .output()
            .map_err(|e| format!("Failed to invoke lp print command: {e}"))?;
        if let Some(tmp) = temp_pdf {
            let _ = std::fs::remove_file(tmp);
        }
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            return Err(if msg.is_empty() {
                "Printing via lp failed.".to_string()
            } else {
                msg
            });
        }
        Ok(selected_pages.len() as u32)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (
            selected_pages,
            copies,
            dpi,
            orientation,
            scale_mode,
            scale_percent,
            margin_mm,
            grayscale,
            doc_name,
            printer,
        );
        Err("Native printing is not supported on this platform. Use the system print dialog instead.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_print_pages;

    #[test]
    fn resolve_print_pages_handles_subset_and_reverse() {
        assert_eq!(
            resolve_print_pages(5, None, None, false).unwrap(),
            vec![1, 2, 3, 4, 5]
        );
        assert_eq!(
            resolve_print_pages(5, Some("1-4"), Some("odd"), false).unwrap(),
            vec![1, 3]
        );
        assert_eq!(
            resolve_print_pages(6, None, Some("even"), true).unwrap(),
            vec![6, 4, 2]
        );
        assert_eq!(
            resolve_print_pages(5, Some("2, 4, 5"), Some("all"), true).unwrap(),
            vec![5, 4, 2]
        );
        assert!(resolve_print_pages(1, None, Some("even"), false).is_err());
        assert!(resolve_print_pages(0, None, None, false).is_err());
    }
}
