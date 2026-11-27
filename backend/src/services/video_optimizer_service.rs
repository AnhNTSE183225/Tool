use crate::error::{AppError, AppResult};
use crate::services::unique_file_path;
use serde::{Deserialize, Serialize};
use std::path::{Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoBatchItemState {
    pub file_path: String,
    pub filename: String,
    pub size_mb: f64,
    pub status: String,
    pub progress: f64,
    pub output_path: Option<String>,
    pub output_size_mb: f64,
    pub reduction_percent: f64,
    pub error: Option<String>,
}

pub fn apply_preset_params(
    preset: &str,
    target_res: &str,
    target_fps: u32,
    crf: u32,
    maxrate: &str,
    bufsize: &str,
) -> (String, u32, u32, String, String) {
    match preset.to_lowercase().as_str() {
        "social" => ("1080p".into(), 30, 20, "12M".into(), "24M".into()),
        "smooth_60" => ("1080p".into(), 60, 20, "16M".into(), "32M".into()),
        "high_4k" => ("4k".into(), 30, 20, "28M".into(), "56M".into()),
        _ => (
            target_res.to_string(),
            target_fps,
            crf,
            maxrate.to_string(),
            bufsize.to_string(),
        ),
    }
}

pub async fn run_ffprobe_json(file_path: &str) -> AppResult<serde_json::Value> {
    let p = StdPath::new(file_path);
    if !p.is_file() {
        return Err(AppError::NotFound(format!("File not found: {file_path}")));
    }

    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-print_format",
            "json",
            file_path,
        ])
        .output()
        .await?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(AppError::BadRequest(format!("ffprobe failed: {err}")));
    }

    let data: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| AppError::Internal(format!("Invalid ffprobe JSON: {e}")))?;

    let streams = data["streams"].as_array().cloned().unwrap_or_default();
    let format_info = &data["format"];
    let video_stream = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("video"))
        .ok_or_else(|| AppError::BadRequest("No video stream detected in this file.".to_string()))?;

    let raw_w = video_stream["width"].as_u64().unwrap_or(0);
    let raw_h = video_stream["height"].as_u64().unwrap_or(0);
    let mut rotation = 0i64;
    if let Some(sd_list) = video_stream["side_data_list"].as_array() {
        for sd in sd_list {
            if let Some(rot) = sd["rotation"].as_f64().or_else(|| sd["rotation"].as_str().and_then(|s| s.parse().ok())) {
                rotation = rot as i64;
                break;
            }
        }
    }
    if rotation == 0 {
        rotation = video_stream["tags"]["rotate"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|v| v as i64)
            .unwrap_or(0);
    }

    let is_transposed = rotation.abs() == 90 || rotation.abs() == 270;
    let display_w = if is_transposed { raw_h } else { raw_w };
    let display_h = if is_transposed { raw_w } else { raw_h };
    let is_portrait = display_h > display_w;

    let fps_str = video_stream["r_frame_rate"].as_str().unwrap_or("30/1");
    let fps = if let Some((n, d)) = fps_str.split_once('/') {
        let num = n.parse::<f64>().unwrap_or(30.0);
        let den = d.parse::<f64>().unwrap_or(1.0);
        if den > 0.0 { ((num / den) * 100.0).round() / 100.0 } else { 30.0 }
    } else {
        30.0
    };

    let bit_rate = format_info["bit_rate"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| video_stream["bit_rate"].as_str().and_then(|s| s.parse::<u64>().ok()))
        .unwrap_or(0);
    let bitrate_mbps = ((bit_rate as f64 / 1_000_000.0) * 100.0).round() / 100.0;
    let duration_seconds = format_info["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let size_bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let size_mb = ((size_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;

    let codec = video_stream["codec_name"].as_str().unwrap_or("unknown");
    let pix_fmt = video_stream["pix_fmt"].as_str().unwrap_or("");
    let color_all = format!(
        "{} {} {}",
        video_stream["color_space"].as_str().unwrap_or(""),
        video_stream["color_transfer"].as_str().unwrap_or(""),
        video_stream["color_primaries"].as_str().unwrap_or("")
    )
    .to_lowercase();
    let is_hdr = ["bt2020", "smpte2084", "arib-std-b67", "hlg", "pq", "dovi"]
        .iter()
        .any(|k| color_all.contains(k))
        || (pix_fmt.contains("10") && pix_fmt.contains("yuv"));

    let has_apac = streams
        .iter()
        .any(|s| s["codec_type"].as_str() == Some("audio") && s["codec_name"].as_str() == Some("apple_apac"));

    let mut warnings = Vec::new();
    if bitrate_mbps > 20.0 {
        warnings.push(format!("Very high bitrate ({bitrate_mbps} Mbps). Social platforms will re-compress heavily."));
    }
    if fps >= 55.0 {
        warnings.push(format!("High frame rate ({fps} FPS). Downscaling to 30 FPS preserves per-frame quality."));
    }
    if is_hdr {
        warnings.push("HDR / Dolby Vision detected; tone-mapping to SDR BT.709 recommended.".to_string());
    }
    if has_apac {
        warnings.push("Apple Spatial Audio (APAC) track detected; converts to stereo AAC.".to_string());
    }
    if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("mov")).unwrap_or(false) {
        warnings.push("QuickTime MOV container converts cleanly to web-safe FastStart MP4.".to_string());
    }

    Ok(serde_json::json!({
        "file_path": file_path,
        "filename": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "width": display_w,
        "height": display_h,
        "display_width": display_w,
        "display_height": display_h,
        "is_portrait": is_portrait,
        "fps": fps,
        "bitrate_mbps": bitrate_mbps,
        "duration_seconds": duration_seconds,
        "size_bytes": size_bytes,
        "size_mb": size_mb,
        "codec": codec,
        "pix_fmt": pix_fmt,
        "is_hdr": is_hdr,
        "has_apac": has_apac,
        "warnings": warnings,
    }))
}

pub struct EncodeParams {
    pub file_path: String,
    pub target_resolution: String,
    pub target_fps: u32,
    pub crf: u32,
    pub maxrate: String,
    pub bufsize: String,
    pub tone_map_hdr: bool,
}

pub async fn run_ffmpeg_encode<F>(
    params: &EncodeParams,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(String, u64, f64, f64), String>
where
    F: FnMut(f64, &str, f64, u64),
{
    let probe = run_ffprobe_json(&params.file_path)
        .await
        .map_err(|e| e.to_string())?;
    let total_dur = probe["duration_seconds"].as_f64().unwrap_or(0.0).max(0.1);
    let is_hdr = probe["is_hdr"].as_bool().unwrap_or(false);
    let orig_mb = probe["size_mb"].as_f64().unwrap_or(0.0);

    let src = PathBuf::from(&params.file_path);
    let out_dir = src.parent().unwrap_or_else(|| StdPath::new(".")).join("optimized");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
    let out_path = unique_file_path(&out_dir, &format!("{stem}_optimized.mp4"));

    let mut filters = Vec::new();
    if params.tone_map_hdr && is_hdr {
        filters.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709:t=bt709:m=bt709:r=tv,format=yuv420p".to_string());
    }
    match params.target_resolution.to_lowercase().as_str() {
        "1080p" => filters.push("scale='if(gt(iw,ih),min(1920,iw),-2)':'if(gt(iw,ih),-2,min(1920,ih))'".to_string()),
        "720p" => filters.push("scale='if(gt(iw,ih),min(1280,iw),-2)':'if(gt(iw,ih),-2,min(1280,ih))'".to_string()),
        "4k" => filters.push("scale='if(gt(iw,ih),min(3840,iw),-2)':'if(gt(iw,ih),-2,min(3840,ih))'".to_string()),
        _ => filters.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string()),
    }
    filters.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string());
    let vf = filters.join(",");

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-i", &params.file_path, "-map", "0:v:0", "-map", "0:a:0?", "-vf", &vf]);
    if params.target_fps > 0 {
        cmd.args(["-r", &params.target_fps.to_string()]);
    }
    cmd.args([
        "-c:v", "libx264", "-preset", "slow", "-crf", &params.crf.to_string(),
        "-pix_fmt", "yuv420p", "-maxrate", &params.maxrate, "-bufsize", &params.bufsize,
        "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
        "-progress", "pipe:1", "-nostats",
        &out_path.to_string_lossy(),
    ]);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());

    let started = std::time::Instant::now();
    let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn ffmpeg: {e}"))?;
    let mut current_fps = 0.0f64;

    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                return Err("Cancelled by user".to_string());
            }
            if let Some(fps_str) = line.strip_prefix("fps=") {
                if let Ok(v) = fps_str.trim().parse::<f64>() {
                    current_fps = v;
                }
            } else if let Some(us_str) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = us_str.trim().parse::<f64>() {
                    let secs = us / 1_000_000.0;
                    let pct = ((secs / total_dur) * 100.0).clamp(0.0, 99.0);
                    let elapsed = started.elapsed().as_secs_f64().max(0.01);
                    let rate = secs / elapsed;
                    let eta = ((total_dur - secs) / rate.max(0.1)).max(0.0) as u64;
                    let speed_label = format!("{rate:.2}x");
                    on_progress(pct, &speed_label, current_fps, eta);
                }
            }
        }
    }

    let status = child.wait().await.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("ffmpeg exited with status {status}"));
    }

    let out_size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    let out_mb = ((out_size as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
    let reduction = if orig_mb > 0.0 {
        (((orig_mb - out_mb) / orig_mb.max(0.1)) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    Ok((out_path.to_string_lossy().to_string(), out_size, out_mb, reduction.max(0.0)))
}
