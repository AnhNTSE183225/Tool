use crate::services::overlay_remover_calibration::OverlayCalibration;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

#[derive(Clone)]
#[allow(dead_code)]
pub struct FrameProcessParams {
    pub mode: String,
    pub alpha: f64,
    pub gain: f64,
    pub feather: usize,
    pub knee_limiting: bool,
    pub suppress_edges: f64,
    pub denoise_chroma: String,
    pub denoise_luma: String,
    pub ambient_model: String,
    pub desaturate: f64,
    pub inpaint_radius: usize,
    pub roi: Option<[i64; 4]>,
}

fn apply_knee(v: f32) -> f32 {
    if v > 220.0 {
        220.0 + 35.0 * (1.0 - (-(v - 220.0) / 35.0).exp())
    } else {
        v
    }
}

pub fn process_rgb_frame(
    frame_rgb: &[u8],
    calib: &OverlayCalibration,
    params: &FrameProcessParams,
) -> Vec<u8> {
    let w = calib.width;
    let h = calib.height;
    let mut out = frame_rgb.to_vec();
    let alpha = params.alpha.clamp(0.05, 0.95) as f32;
    let gain = params.gain.clamp(0.2, 4.0) as f32;
    let denom = (1.0 - alpha).max(0.04);

    let (rx, ry, rw, rh) = match params.roi {
        Some([x, y, bw, bh]) if bw > 2 && bh > 2 => {
            let rx = (x.max(0) as usize).min(w.saturating_sub(1));
            let ry = (y.max(0) as usize).min(h.saturating_sub(1));
            let rw = (bw as usize).min(w - rx).max(1);
            let rh = (bh as usize).min(h - ry).max(1);
            (rx, ry, rw, rh)
        }
        _ => (0, 0, w, h),
    };

    let top_y = ry.saturating_sub(2);
    let bot_y = (ry + rh + 1).min(h.saturating_sub(1));
    let left_x = rx.saturating_sub(2);
    let right_x = (rx + rw + 1).min(w.saturating_sub(1));
    let feather = params.feather.min(rw / 4).min(rh / 4);

    for dy in 0..rh {
        let y = ry + dy;
        let ty = dy as f32 / (rh.saturating_sub(1).max(1) as f32);
        for dx in 0..rw {
            let x = rx + dx;
            let tx = dx as f32 / (rw.saturating_sub(1).max(1) as f32);
            let idx = (y * w + x) * 3;
            let mut restored = [0.0f32; 3];

            if params.mode == "inpaint" {
                let top_i = (top_y * w + x) * 3;
                let bot_i = (bot_y * w + x) * 3;
                let left_i = (y * w + left_x) * 3;
                let right_i = (y * w + right_x) * 3;
                for c in 0..3 {
                    let ry_c = (1.0 - ty) * frame_rgb[top_i + c] as f32 + ty * frame_rgb[bot_i + c] as f32;
                    let rx_c = (1.0 - tx) * frame_rgb[left_i + c] as f32 + tx * frame_rgb[right_i + c] as f32;
                    restored[c] = 0.5 * (ry_c + rx_c);
                }
            } else if params.mode == "demix" {
                let top_i = (top_y * w + x) * 3;
                let bot_i = (bot_y * w + x) * 3;
                let scale = (gain / 2.4).max(0.2);
                for c in 0..3 {
                    let i_val = frame_rgb[idx + c] as f32;
                    let o_val = calib.mean_frame[idx + c];
                    let amb = if params.ambient_model == "flat" {
                        128.0
                    } else {
                        (1.0 - ty) * calib.mean_frame[top_i + c] + ty * calib.mean_frame[bot_i + c]
                    };
                    let mut v = amb + (i_val - o_val) * scale * 2.0;
                    if params.desaturate > 0.05 && calib.std_map[y * w + x] < 12.0 {
                        let d = (params.desaturate as f32).clamp(0.0, 1.0) * 0.4;
                        v = v * (1.0 - d) + amb * d;
                    }
                    restored[c] = v;
                }
            } else {
                let has_roi = params.roi.is_some();
                let top_i = (top_y * w + x) * 3;
                let bot_i = (bot_y * w + x) * 3;
                let left_i = (y * w + left_x) * 3;
                let right_i = (y * w + right_x) * 3;
                for c in 0..3 {
                    let i_val = frame_rgb[idx + c] as f32;
                    let o_val = calib.mean_frame[idx + c];
                    let mut v = if has_roi {
                        let room_y = (1.0 - ty) * frame_rgb[top_i + c] as f32 + ty * frame_rgb[bot_i + c] as f32;
                        let room_x = (1.0 - tx) * frame_rgb[left_i + c] as f32 + tx * frame_rgb[right_i + c] as f32;
                        let b_bar = 0.5 * (room_y + room_x);
                        b_bar + ((i_val - o_val) / denom) * gain
                    } else {
                        ((i_val - alpha * o_val) / denom) * gain
                    };
                    if params.knee_limiting {
                        v = apply_knee(v);
                    }
                    restored[c] = v;
                }
            }

            let weight = if feather > 0 && params.roi.is_some() {
                let dist = dx.min(dy).min(rw - 1 - dx).min(rh - 1 - dy);
                if dist < feather {
                    (dist as f32) / (feather as f32)
                } else {
                    1.0
                }
            } else {
                1.0
            };

            for c in 0..3 {
                let orig = frame_rgb[idx + c] as f32;
                let blended = restored[c] * weight + orig * (1.0 - weight);
                out[idx + c] = blended.clamp(0.0, 255.0) as u8;
            }
        }
    }

    if params.suppress_edges > 0.25 && rw > 4 && rh > 4 {
        let strength = (params.suppress_edges as f32 * 0.25).min(0.25);
        let src = out.clone();
        for dy in 1..rh - 1 {
            let y = ry + dy;
            for dx in 1..rw - 1 {
                let x = rx + dx;
                let idx = (y * w + x) * 3;
                for c in 0..3 {
                    let avg = (src[((y - 1) * w + x) * 3 + c] as f32
                        + src[((y + 1) * w + x) * 3 + c] as f32
                        + src[(y * w + x - 1) * 3 + c] as f32
                        + src[(y * w + x + 1) * 3 + c] as f32)
                        * 0.25;
                    let cur = src[idx + c] as f32;
                    out[idx + c] = (cur * (1.0 - strength) + avg * strength).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    out
}

pub async fn run_full_video_restore<F>(
    input_path: &str,
    output_path: &str,
    fps: f64,
    total_frames: u64,
    calib: OverlayCalibration,
    params: FrameProcessParams,
    crf: u32,
    preset: &str,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f64),
{
    let mut decoder = Command::new("ffmpeg")
        .args(["-i", input_path, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start decoder: {e}"))?;

    let mut encoder = Command::new("ffmpeg")
        .args([
            "-y",
            "-f", "rawvideo",
            "-pix_fmt", "rgb24",
            "-s", &format!("{}x{}", calib.width, calib.height),
            "-r", &format!("{fps:.3}"),
            "-i", "pipe:0",
            "-i", input_path,
            "-map", "0:v:0",
            "-map", "1:a?",
            "-c:v", "libx264",
            "-preset", preset,
            "-crf", &crf.to_string(),
            "-pix_fmt", "yuv420p",
            "-c:a", "copy",
            "-movflags", "+faststart",
            output_path,
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start encoder: {e}"))?;

    let mut dec_stdout = decoder.stdout.take().ok_or("Missing decoder stdout")?;
    let mut enc_stdin = encoder.stdin.take().ok_or("Missing encoder stdin")?;
    let frame_bytes = calib.width * calib.height * 3;
    let mut frame_buf = vec![0u8; frame_bytes];
    let mut idx = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = decoder.kill().await;
            let _ = encoder.kill().await;
            return Err("Cancelled by user".to_string());
        }
        match dec_stdout.read_exact(&mut frame_buf).await {
            Ok(_) => {
                let processed = process_rgb_frame(&frame_buf, &calib, &params);
                tokio::io::AsyncWriteExt::write_all(&mut enc_stdin, &processed)
                    .await
                    .map_err(|e| format!("Encoder pipe error: {e}"))?;
                idx += 1;
                if idx % 5 == 0 || idx == total_frames {
                    let pct = ((idx as f64 / total_frames.max(1) as f64) * 100.0).clamp(0.0, 99.5);
                    on_progress(pct);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Decoder read error: {e}")),
        }
    }

    drop(enc_stdin);
    let _ = decoder.wait().await;
    let status = encoder.wait().await.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("ffmpeg encoder exited with {status}"));
    }
    Ok(())
}
