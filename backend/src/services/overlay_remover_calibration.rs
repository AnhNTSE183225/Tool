use crate::error::{AppError, AppResult};
use image::{ImageBuffer, Rgb, RgbImage};
use parking_lot::RwLock;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path as StdPath;
use std::sync::OnceLock;
use tokio::process::Command;

#[derive(Clone)]
pub struct OverlayCalibration {
    pub width: usize,
    pub height: usize,
    pub mean_frame: Vec<f32>,
    pub std_map: Vec<f32>,
}

static CALIB_CACHE: OnceLock<RwLock<HashMap<String, OverlayCalibration>>> = OnceLock::new();

fn cache() -> &'static RwLock<HashMap<String, OverlayCalibration>> {
    CALIB_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn get_cached_calibration(path_key: &str) -> Option<OverlayCalibration> {
    cache().read().get(path_key).cloned()
}

pub fn put_cached_calibration(path_key: String, cal: OverlayCalibration) {
    let mut map = cache().write();
    if map.len() > 12 {
        if let Some(k) = map.keys().next().cloned() {
            map.remove(&k);
        }
    }
    map.insert(path_key, cal);
}

#[derive(Serialize)]
pub struct DetectionSummary {
    pub detected: bool,
    pub overlay_type: String,
    pub overlay_label: String,
    pub mode: String,
    pub roi: Option<[i64; 4]>,
    pub roi_pct: Option<[f64; 4]>,
    pub alpha: f64,
    pub gain: f64,
    pub feather: u32,
    pub knee_limiting: bool,
    pub suppress_edges: f64,
    pub denoise_chroma: String,
    pub denoise_luma: String,
    pub ambient_model: String,
    pub confidence: f64,
    pub heatmap: String,
    pub width: usize,
    pub height: usize,
}

pub fn encode_rgb_jpeg_b64(buf: &[u8], w: usize, h: usize, quality: u8) -> AppResult<String> {
    let img: RgbImage = ImageBuffer::from_raw(w as u32, h as u32, buf.to_vec())
        .ok_or_else(|| AppError::Internal("Invalid RGB image buffer".to_string()))?;
    let mut out = Cursor::new(Vec::new());
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode_image(&img)
        .map_err(|e| AppError::Internal(format!("JPEG encode failed: {e}")))?;
    let b64 = crate::services::base64_encode(&out.into_inner());
    Ok(format!("data:image/jpeg;base64,{b64}"))
}

fn jet_color(t: f32) -> [u8; 3] {
    let v = (t.clamp(0.0, 1.0)) * 4.0;
    let r = (v - 1.5).min(4.5 - v).clamp(0.0, 1.0);
    let g = (v - 0.5).min(3.5 - v).clamp(0.0, 1.0);
    let b = (v + 0.5).min(2.5 - v).clamp(0.0, 1.0);
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

pub async fn sample_video_calibration(
    video_path: &StdPath,
    width: usize,
    height: usize,
    duration_sec: f64,
    num_samples: usize,
) -> AppResult<(OverlayCalibration, DetectionSummary)> {
    let target_fps = ((num_samples.max(10) as f64) / duration_sec.max(1.0)).clamp(0.5, 12.0);
    let out = Command::new("ffmpeg")
        .args([
            "-y",
            "-i", &video_path.to_string_lossy(),
            "-vf", &format!("fps={target_fps:.3}"),
            "-frames:v", &num_samples.clamp(8, 45).to_string(),
            "-f", "rawvideo",
            "-pix_fmt", "rgb24",
            "pipe:1",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .await?;

    let frame_bytes = width * height * 3;
    if frame_bytes == 0 || out.stdout.len() < frame_bytes {
        return Err(AppError::BadRequest(
            "Could not extract sufficient frames for overlay calibration.".to_string(),
        ));
    }

    let mut active_frames: Vec<&[u8]> = Vec::new();
    for chunk in out.stdout.chunks_exact(frame_bytes) {
        let sum: u64 = chunk.iter().step_by(32).map(|&b| b as u64).sum();
        let mean_luma = sum as f64 / (chunk.len() / 32).max(1) as f64;
        if mean_luma > 15.0 {
            active_frames.push(chunk);
        }
    }
    if active_frames.len() < 3 {
        active_frames = out.stdout.chunks_exact(frame_bytes).collect();
    }

    let n = active_frames.len() as f32;
    let npix = width * height;
    let mut sum_rgb = vec![0.0f32; frame_bytes];
    let mut sum_sq_rgb = vec![0.0f32; frame_bytes];

    for frame in &active_frames {
        for i in 0..frame_bytes {
            let v = frame[i] as f32;
            sum_rgb[i] += v;
            sum_sq_rgb[i] += v * v;
        }
    }

    let mut mean_frame = vec![0.0f32; frame_bytes];
    let mut std_map = vec![0.0f32; npix];
    for p in 0..npix {
        let base = p * 3;
        let mut ch_std = 0.0f32;
        for c in 0..3 {
            let idx = base + c;
            let mu = sum_rgb[idx] / n;
            mean_frame[idx] = mu;
            ch_std += (sum_sq_rgb[idx] / n - mu * mu).max(0.0).sqrt();
        }
        std_map[p] = ch_std / 3.0;
    }

    let luma = |x: usize, y: usize| -> f32 {
        let idx = (y * width + x) * 3;
        0.299 * mean_frame[idx] + 0.587 * mean_frame[idx + 1] + 0.114 * mean_frame[idx + 2]
    };
    let mut v_proj = vec![0.0f32; width];
    let mut h_proj = vec![0.0f32; height];
    for y in 1..height.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            v_proj[x] += (luma(x + 1, y) - luma(x - 1, y)).abs();
            h_proj[y] += (luma(x, y + 1) - luma(x, y - 1)).abs();
        }
    }

    let rx1 = if width > 20 { (1..((width * 35) / 100)).max_by(|a, b| v_proj[*a].total_cmp(&v_proj[*b])).unwrap_or(0) } else { 0 };
    let rx2 = if width > 20 { (((width * 65) / 100)..width.saturating_sub(1)).max_by(|a, b| v_proj[*a].total_cmp(&v_proj[*b])).unwrap_or(width) } else { width };
    let ry1 = if height > 20 { (1..((height * 35) / 100)).max_by(|a, b| h_proj[*a].total_cmp(&h_proj[*b])).unwrap_or(0) } else { 0 };
    let ry2 = if height > 20 { (((height * 65) / 100)..height.saturating_sub(1)).max_by(|a, b| h_proj[*a].total_cmp(&h_proj[*b])).unwrap_or(height) } else { height };

    let box_w = rx2.saturating_sub(rx1).max(1);
    let box_h = ry2.saturating_sub(ry1).max(1);
    let v_mean = (v_proj.iter().sum::<f32>() / width.max(1) as f32).max(1e-3);
    let h_mean = (h_proj.iter().sum::<f32>() / height.max(1) as f32).max(1e-3);
    let v_peak = v_proj.get(rx1).copied().unwrap_or(0.0).max(v_proj.get(rx2).copied().unwrap_or(0.0));
    let h_peak = h_proj.get(ry1).copied().unwrap_or(0.0).max(h_proj.get(ry2).copied().unwrap_or(0.0));

    let has_photo_box = v_peak > 2.0 * v_mean
        && h_peak > 1.8 * h_mean
        && box_w as f64 > width as f64 * 0.35
        && box_h as f64 > height as f64 * 0.35;

    let (roi, overlay_type, overlay_label, mode, suggested_alpha, confidence) = if has_photo_box {
        (
            Some([rx1 as i64, ry1 as i64, box_w as i64, box_h as i64]),
            "photo_overlay".to_string(),
            "Central Bounded Photo Overlay".to_string(),
            "alpha_unmix".to_string(),
            0.65,
            0.94,
        )
    } else {
        let cw = (width as f64 * 0.35) as usize;
        let ch = (height as f64 * 0.25) as usize;
        let corners = [
            [0, 0, cw, ch],
            [width.saturating_sub(cw), 0, cw, ch],
            [0, height.saturating_sub(ch), cw, ch],
            [width.saturating_sub(cw), height.saturating_sub(ch), cw, ch],
        ];
        let mut best_corner = corners[3];
        let mut min_std = f32::MAX;
        for c in corners {
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            for y in c[1]..(c[1] + c[3]).min(height) {
                for x in c[0]..(c[0] + c[2]).min(width) {
                    sum += std_map[y * width + x];
                    cnt += 1;
                }
            }
            let avg = sum / cnt.max(1) as f32;
            if avg < min_std {
                min_std = avg;
                best_corner = c;
            }
        }
        if min_std < 8.0 {
            (
                Some([best_corner[0] as i64, best_corner[1] as i64, best_corner[2] as i64, best_corner[3] as i64]),
                "corner_watermark".to_string(),
                "Corner Watermark Stamp".to_string(),
                "inpaint".to_string(),
                0.90,
                0.86,
            )
        } else {
            (
                None,
                "subtle_watermark".to_string(),
                "Subtle / Full-Frame Watermark".to_string(),
                "alpha_unmix".to_string(),
                0.45,
                0.75,
            )
        }
    };

    let mut sorted_std = std_map.clone();
    sorted_std.sort_by(|a, b| a.total_cmp(b));
    let p95 = sorted_std[(sorted_std.len() * 95 / 100).min(sorted_std.len().saturating_sub(1))].max(1.0);
    let mut heat_img = RgbImage::new(width as u32, height as u32);
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = jet_color(std_map[y * width + x] / p95);
            heat_img.put_pixel(x as u32, y as u32, Rgb([r, g, b]));
        }
    }
    if let Some([bx, by, bw, bh]) = roi {
        let x0 = bx.clamp(0, width as i64 - 1) as u32;
        let y0 = by.clamp(0, height as i64 - 1) as u32;
        let x1 = (bx + bw).clamp(0, width as i64 - 1) as u32;
        let y1 = (by + bh).clamp(0, height as i64 - 1) as u32;
        for x in x0..=x1 {
            heat_img.put_pixel(x, y0, Rgb([0, 255, 255]));
            heat_img.put_pixel(x, y1, Rgb([0, 255, 255]));
        }
        for y in y0..=y1 {
            heat_img.put_pixel(x0, y, Rgb([0, 255, 255]));
            heat_img.put_pixel(x1, y, Rgb([0, 255, 255]));
        }
    }
    let heatmap = encode_rgb_jpeg_b64(heat_img.as_raw(), width, height, 75)?;

    let roi_pct = roi.map(|[x, y, rw, rh]| {
        [
            ((x as f64 / width.max(1) as f64) * 1000.0).round() / 10.0,
            ((y as f64 / height.max(1) as f64) * 1000.0).round() / 10.0,
            ((rw as f64 / width.max(1) as f64) * 1000.0).round() / 10.0,
            ((rh as f64 / height.max(1) as f64) * 1000.0).round() / 10.0,
        ]
    });

    Ok((
        OverlayCalibration { width, height, mean_frame, std_map },
        DetectionSummary {
            detected: true,
            overlay_type,
            overlay_label,
            mode,
            roi,
            roi_pct,
            alpha: suggested_alpha,
            gain: 1.0,
            feather: 14,
            knee_limiting: true,
            suppress_edges: 0.70,
            denoise_chroma: "medium".to_string(),
            denoise_luma: "subtle".to_string(),
            ambient_model: "surface".to_string(),
            confidence,
            heatmap,
            width,
            height,
        },
    ))
}
