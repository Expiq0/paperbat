#![forbid(unsafe_code)]

use pdf_core::{images_to_pdf, insert_file_pages_after};
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
const WINDOWS_SCAN_SCRIPT: &str = r#"param([string]$OutBase)
$ErrorActionPreference = 'Stop'
$dm = New-Object -ComObject WIA.DeviceManager
$hasScanner = $false
foreach ($info in $dm.DeviceInfos) {
    if ([int]$info.Type -eq 1) {
        $hasScanner = $true
        break
    }
}
if (-not $hasScanner) {
    [Console]::Error.WriteLine('NO_SCANNER')
    exit 2
}
$dlg = New-Object -ComObject WIA.CommonDialog
try {
    $img = $dlg.ShowAcquireImage(1, 0, 131072, '{B96B3CAF-0728-11D3-9D7B-0000F81EF32E}', $false, $true, $false)
} catch [System.Runtime.InteropServices.COMException] {
    if ($_.Exception.ErrorCode -eq -2145320939) {
        [Console]::Error.WriteLine('NO_SCANNER')
        exit 2
    }
    throw
}
if ($null -eq $img) {
    [Console]::Error.WriteLine('SCAN_CANCELED')
    exit 3
}
$ext = [string]$img.FileExtension
if ([string]::IsNullOrWhiteSpace($ext)) {
    $ext = 'png'
}
$ext = ($ext.Trim().TrimStart('.').ToLowerInvariant()) -replace '[^a-z0-9]', ''
if ([string]::IsNullOrWhiteSpace($ext)) {
    $ext = 'png'
}
$outPath = "$OutBase.$ext"
if (Test-Path -LiteralPath $outPath) {
    Remove-Item -LiteralPath $outPath -Force
}
$img.SaveFile($outPath)
if (-not (Test-Path -LiteralPath $outPath)) {
    throw 'Scanner returned an image but did not write the output file.'
}
[Console]::Out.WriteLine($outPath)
"#;

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(any(target_os = "windows", test))]
fn classify_scan_exit(code: Option<i32>, stderr: &str) -> Result<(), String> {
    let trimmed = stderr.trim();
    if code == Some(2) || trimmed.contains("NO_SCANNER") {
        return Err("NO_SCANNER".to_string());
    }
    if code == Some(3) || trimmed.contains("SCAN_CANCELED") {
        return Err("SCAN_CANCELED".to_string());
    }
    if code == Some(0) {
        return Ok(());
    }
    if trimmed.is_empty() {
        Err("Scanner failed to acquire an image.".to_string())
    } else {
        Err(trimmed.to_string())
    }
}

fn acquire_scanned_image() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let dir = crate::session_temp_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let seq = crate::next_temp_seq();
        let pid = std::process::id();
        let script_path = dir.join(format!("scan_{pid}_{seq}.ps1"));
        let out_base = dir.join(format!("scan_img_{pid}_{seq}"));
        std::fs::write(&script_path, WINDOWS_SCAN_SCRIPT).map_err(|e| e.to_string())?;
        let _script_guard = TempFileGuard(script_path.clone());

        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .arg(&out_base)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to start Windows scanner helper: {e}"))?;

        let stderr = String::from_utf8_lossy(&output.stderr);
        classify_scan_exit(output.status.code(), &stderr)?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let saved = stdout
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .ok_or_else(|| "Scanner did not return an output image path.".to_string())?;
        let img_path = PathBuf::from(saved);
        if !img_path.exists() {
            return Err("Scanner output image could not be found.".to_string());
        }
        Ok(img_path)
    }

    #[cfg(target_os = "linux")]
    {
        let dir = crate::session_temp_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out_path = dir.join(format!(
            "scan_img_{}_{}.png",
            std::process::id(),
            crate::next_temp_seq()
        ));

        let output = std::process::Command::new("scanimage")
            .arg("--format=png")
            .output()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    "SCAN_NO_SANE".to_string()
                } else {
                    format!("Failed to start scanimage: {e}")
                }
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.to_ascii_lowercase().contains("no sane devices") {
                return Err("NO_SCANNER".to_string());
            }
            let msg = stderr.trim();
            return Err(if msg.is_empty() {
                "Scanner failed to acquire an image.".to_string()
            } else {
                msg.to_string()
            });
        }

        if output.stdout.is_empty() {
            return Err("Scanner returned an empty image.".to_string());
        }
        std::fs::write(&out_path, &output.stdout).map_err(|e| e.to_string())?;
        Ok(out_path)
    }

    #[cfg(target_os = "macos")]
    {
        Err("SCAN_MACOS_GUIDE".to_string())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Err("SCAN_UNSUPPORTED".to_string())
    }
}

fn scan_to_pdf_sync() -> Result<String, String> {
    let img_path = acquire_scanned_image()?;
    let _img_guard = TempFileGuard(img_path.clone());

    let dir = crate::session_temp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out_pdf = dir.join(format!(
        "scan_{}_{}.pdf",
        std::process::id(),
        crate::next_temp_seq()
    ));
    images_to_pdf(&[img_path], &out_pdf).map_err(|e| e.to_string())?;
    Ok(out_pdf.to_string_lossy().to_string())
}

fn scan_insert_page_sync(input: &Path, after_page: u32, output: &Path) -> Result<u32, String> {
    let img_path = acquire_scanned_image()?;
    let _img_guard = TempFileGuard(img_path.clone());
    insert_file_pages_after(input, &img_path, after_page, output).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cmd_scan_to_pdf() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(scan_to_pdf_sync)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cmd_scan_insert_page(
    input: String,
    after_page: u32,
    output: String,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_insert_page_sync(&PathBuf::from(input), after_page, &PathBuf::from(output))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_scan_exit_maps_codes_and_messages() {
        assert_eq!(classify_scan_exit(Some(0), ""), Ok(()));
        assert_eq!(
            classify_scan_exit(Some(2), ""),
            Err("NO_SCANNER".to_string())
        );
        assert_eq!(
            classify_scan_exit(Some(1), "NO_SCANNER"),
            Err("NO_SCANNER".to_string())
        );
        assert_eq!(
            classify_scan_exit(Some(3), ""),
            Err("SCAN_CANCELED".to_string())
        );
        assert_eq!(
            classify_scan_exit(Some(1), "SCAN_CANCELED"),
            Err("SCAN_CANCELED".to_string())
        );
        assert_eq!(
            classify_scan_exit(Some(1), "Device busy\r\n"),
            Err("Device busy".to_string())
        );
        assert!(classify_scan_exit(None, "").is_err());

        #[cfg(target_os = "windows")]
        {
            assert!(WINDOWS_SCAN_SCRIPT.contains("WIA.CommonDialog"));
            assert!(WINDOWS_SCAN_SCRIPT.contains("ShowAcquireImage"));
            assert!(WINDOWS_SCAN_SCRIPT.contains("WIA.DeviceManager"));
        }
    }
}
