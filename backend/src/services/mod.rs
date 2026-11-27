pub mod artist_matcher_service;
pub mod browser_auth;
pub mod overlay_remover_calibration;
pub mod overlay_remover_service;
pub mod pixiv_service;
pub mod unified_downloader_service;
pub mod video_optimizer_service;

use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Sanitize a filename or folder component for Windows filesystems.
pub fn sanitize_filename(name: &str) -> String {
    let invalid = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let mut out: String = name
        .chars()
        .map(|c| if invalid.contains(&c) || c.is_control() { '_' } else { c })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        "untitled".to_string()
    } else if out.len() > 180 {
        out.chars().take(180).collect()
    } else {
        out
    }
}

/// Find an executable in PATH or common Windows install locations.
pub fn find_binary(name: &str) -> Option<String> {
    let exe_name = if name.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// Open a native Windows folder picker dialog via STA PowerShell WinForms.
pub async fn pick_folder_native(initial_dir: &str) -> Option<String> {
    let escaped = initial_dir.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Select Directory'; \
         if (Test-Path '{escaped}') {{ $d.SelectedPath = '{escaped}' }}; \
         $d.ShowNewFolderButton = $true; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-Sta", "-NonInteractive", "-Command", &script])
        .output()
        .await
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Open a native Windows file picker dialog (single or multi-select).
pub async fn pick_files_native(
    multi: bool,
    filter: &str,
    title: &str,
    initial_dir: Option<&str>,
) -> Vec<String> {
    let init = initial_dir.unwrap_or("").replace('\'', "''");
    let filter_esc = filter.replace('\'', "''");
    let title_esc = title.replace('\'', "''");
    let multi_str = if multi { "$true" } else { "$false" };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = '{title_esc}'; \
         $d.Filter = '{filter_esc}'; \
         $d.Multiselect = {multi_str}; \
         if ('{init}' -and (Test-Path '{init}')) {{ $d.InitialDirectory = '{init}' }}; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ \
           $d.FileNames | ForEach-Object {{ Write-Output $_ }} \
         }}"
    );
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-Sta", "-NonInteractive", "-Command", &script])
        .output()
        .await
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Open a folder or select a file in Windows Explorer.
pub fn open_in_explorer(path: &Path, select_file: bool) -> std::io::Result<()> {
    if select_file && path.is_file() {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.to_string_lossy()))
            .spawn()?;
    } else {
        let dir = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = std::fs::create_dir_all(dir);
        std::process::Command::new("explorer.exe")
            .arg(dir.to_string_lossy().to_string())
            .spawn()?;
    }
    Ok(())
}

/// Build an in-memory ZIP archive from (filename, bytes) pairs.
pub fn build_zip_bytes(entries: Vec<(String, Vec<u8>)>) -> anyhow::Result<Vec<u8>> {
    use std::io::Write;
    let buf = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(buf);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    for (name, data) in entries {
        zip.start_file(name, options)?;
        zip.write_all(&data)?;
    }
    let cursor = zip.finish()?;
    Ok(cursor.into_inner())
}

/// Compute a unique non-colliding file path inside `dir`.
pub fn unique_file_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = candidate
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    for i in 1..1000 {
        let next = dir.join(format!("{stem}_{i}{ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}_{}{ext}", uuid::Uuid::new_v4()))
}

/// Zero-dependency standard Base64 encoder.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Zero-dependency standard Base64 decoder (ignores ASCII whitespace).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for &b in input.as_bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("Invalid base64 character"),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Minimal HTML entity unescape helper for scraped page titles/authors.
pub fn html_unescape(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}
