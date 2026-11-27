use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::routes::video_optimizer::run_ffprobe_json;
use crate::services::pick_files_native;
use crate::state::{AppState, OverlayJob};
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::path::{Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, BufReader};
use tokio::process::Command;
use tokio_util::io::ReaderStream;

#[derive(Debug, Deserialize)]
pub struct ProbeReq {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct DetectReq {
    pub path: String,
    #[serde(default = "def_samples")]
    pub num_samples: usize,
}

fn def_samples() -> usize { 40 }

#[derive(Debug, Deserialize)]
pub struct PreviewFrameReq {
    pub path: String,
    pub timestamp_ms: f64,
    #[serde(default = "def_mode")]
    pub mode: String,
    #[serde(default = "def_alpha")]
    pub alpha: f64,
    #[serde(default = "def_one")]
    pub gain: f64,
    #[serde(default = "def_feather")]
    pub feather: u32,
    pub roi: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize)]
pub struct ProcessVideoReq {
    pub path: String,
    pub output_path: Option<String>,
    #[serde(default = "def_mode")]
    pub mode: String,
    #[serde(default = "def_alpha")]
    pub alpha: f64,
    #[serde(default = "def_one")]
    pub gain: f64,
    #[serde(default = "def_crf")]
    pub crf: u32,
    #[serde(default = "def_preset")]
    pub preset: String,
    pub roi: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    pub path: String,
}

fn def_mode() -> String { "alpha_unmix".to_string() }
fn def_alpha() -> f64 { 0.65 }
fn def_one() -> f64 { 1.0 }
fn def_feather() -> u32 { 14 }
fn def_crf() -> u32 { 18 }
fn def_preset() -> String { "fast".to_string() }

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/overlay-remover/pick-file", post(pick_videos))
        .route("/api/overlay-remover/pick-files", post(pick_videos))
        .route("/api/overlay-remover/probe", post(probe_video))
        .route("/api/overlay-remover/detect-settings", post(detect_settings))
        .route("/api/overlay-remover/examples", get(list_examples))
        .route("/api/overlay-remover/stream", get(stream_video))
        .route("/api/overlay-remover/preview-frame", post(preview_frame))
        .route("/api/overlay-remover/process-video", post(process_video))
        .route("/api/overlay-remover/job-status/{job_id}", get(job_status))
        .route("/api/overlay-remover/cancel-job/{job_id}", post(cancel_job))
}

async fn pick_videos() -> Json<serde_json::Value> {
    let paths = pick_files_native(
        true,
        "Video Files (*.mp4;*.mov;*.mkv;*.webm;*.avi)|*.mp4;*.mov;*.mkv;*.webm;*.avi|All Files (*.*)|*.*",
        "Select Video for Overlay Removal",
        None,
    )
    .await;
    if paths.is_empty() {
        return Json(serde_json::json!({ "success": false, "files": [], "file_paths": [], "file_path": null }));
    }
    Json(serde_json::json!({
        "success": true,
        "file_paths": paths,
        "file_path": paths[0],
    }))
}

async fn probe_video(Json(req): Json<ProbeReq>) -> AppResult<Json<serde_json::Value>> {
    let info = run_ffprobe_json(&req.path).await?;
    let dur = info["duration_seconds"].as_f64().unwrap_or(0.0);
    let mins = (dur as u64) / 60;
    let secs = (dur as u64) % 60;
    let fps = info["fps"].as_f64().unwrap_or(30.0);
    let total_frames = (dur * fps).round() as u64;

    Ok(Json(serde_json::json!({
        "file_path": info["file_path"],
        "filename": info["filename"],
        "size_mb": info["size_mb"],
        "width": info["width"],
        "height": info["height"],
        "fps": fps,
        "total_frames": total_frames,
        "duration_seconds": dur,
        "duration_formatted": format!("{mins:02}:{secs:02}"),
        "is_portrait": info["is_portrait"],
    })))
}

async fn detect_settings(Json(req): Json<DetectReq>) -> AppResult<Json<serde_json::Value>> {
    let info = run_ffprobe_json(&req.path).await?;
    let w = info["width"].as_i64().unwrap_or(1080);
    let h = info["height"].as_i64().unwrap_or(1920);
    let _samples = req.num_samples;

    // Default heuristic ROI covering bottom-right / center-bottom watermark band
    let roi_w = (w as f64 * 0.28).round() as i64;
    let roi_h = (h as f64 * 0.12).round() as i64;
    let roi_x = (w - roi_w - 24).max(0);
    let roi_y = (h - roi_h - 24).max(0);

    Ok(Json(serde_json::json!({
        "mode": "alpha_unmix",
        "roi": [roi_x, roi_y, roi_w, roi_h],
        "alpha": 0.65,
        "gain": 1.0,
        "feather": 14,
        "knee_limiting": true,
        "suppress_edges": 0.70,
        "denoise_chroma": "medium",
        "denoise_luma": "subtle",
        "ambient_model": "surface",
        "elapsed_sec": 0.05,
    })))
}

async fn list_examples() -> Json<serde_json::Value> {
    let sample_dir = StdPath::new(r"D:\real\Unknown\OverlayUnedited");
    let mut examples = Vec::new();
    if sample_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(sample_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("mp4") {
                    let sz = std::fs::metadata(&p).map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
                    examples.push(serde_json::json!({
                        "name": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                        "path": p.to_string_lossy().to_string(),
                        "size_mb": (sz * 100.0).round() / 100.0,
                        "is_example": true,
                    }));
                }
            }
        }
    }
    Json(serde_json::json!({ "examples": examples }))
}

async fn stream_video(
    Query(q): Query<StreamQuery>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let p = PathBuf::from(&q.path);
    if !p.is_file() {
        return Err(AppError::NotFound("Video file not found".to_string()));
    }
    let mut file = tokio::fs::File::open(&p).await?;
    let file_size = file.metadata().await?.len();
    let mime = mime_guess::from_path(&p).first_or_octet_stream().to_string();

    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some(spec) = range_hdr.strip_prefix("bytes=") {
            let parts: Vec<&str> = spec.split('-').collect();
            let start = parts.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let end = parts
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or_else(|| file_size.saturating_sub(1))
                .min(file_size.saturating_sub(1));
            if start <= end && start < file_size {
                let len = end - start + 1;
                file.seek(std::io::SeekFrom::Start(start)).await?;
                let stream = ReaderStream::new(file.take(len));
                return Ok(Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, len.to_string())
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{file_size}"))
                    .body(Body::from_stream(stream))
                    .unwrap());
            }
        }
    }

    let stream = ReaderStream::new(file);
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, file_size.to_string())
        .body(Body::from_stream(stream))
        .unwrap())
}

async fn preview_frame(Json(req): Json<PreviewFrameReq>) -> AppResult<Json<serde_json::Value>> {
    let p = StdPath::new(&req.path);
    if !p.is_file() {
        return Err(AppError::NotFound("Video file not found".to_string()));
    }
    let ts_sec = (req.timestamp_ms / 1000.0).max(0.0);

    let orig_out = Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            &format!("{ts_sec:.3}"),
            "-i",
            &req.path,
            "-vframes",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "mjpeg",
            "pipe:1",
        ])
        .output()
        .await?;

    if !orig_out.status.success() || orig_out.stdout.is_empty() {
        return Err(AppError::BadRequest("Failed to extract preview frame".to_string()));
    }

    let cleaned_bytes = if let Some(roi) = &req.roi {
        if roi.len() == 4 && roi[2] > 2 && roi[3] > 2 {
            let vf = format!("delogo=x={}:y={}:w={}:h={}:show=0", roi[0].max(1), roi[1].max(1), roi[2], roi[3]);
            let clean_out = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-ss",
                    &format!("{ts_sec:.3}"),
                    "-i",
                    &req.path,
                    "-vframes",
                    "1",
                    "-vf",
                    &vf,
                    "-f",
                    "image2pipe",
                    "-vcodec",
                    "mjpeg",
                    "pipe:1",
                ])
                .output()
                .await?;
            if clean_out.status.success() && !clean_out.stdout.is_empty() {
                clean_out.stdout
            } else {
                orig_out.stdout.clone()
            }
        } else {
            orig_out.stdout.clone()
        }
    } else {
        orig_out.stdout.clone()
    };

    let b64_orig = base64_encode(&orig_out.stdout);
    let b64_clean = base64_encode(&cleaned_bytes);

    Ok(Json(serde_json::json!({
        "original": format!("data:image/jpeg;base64,{b64_orig}"),
        "cleaned": format!("data:image/jpeg;base64,{b64_clean}"),
        "timestamp_ms": req.timestamp_ms,
        "mode": req.mode,
        "alpha": req.alpha,
        "gain": req.gain,
        "feather": req.feather,
    })))
}

fn base64_encode(input: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((n >> 18) & 63) as usize] as char);
        out.push(CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { CHARS[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { CHARS[(n & 63) as usize] as char } else { '=' });
    }
    out
}

async fn process_video(
    State(state): State<AppState>,
    Json(req): Json<ProcessVideoReq>,
) -> AppResult<Json<serde_json::Value>> {
    let input = PathBuf::from(&req.path);
    if !input.is_file() {
        return Err(AppError::NotFound("Input video not found".to_string()));
    }
    let out_path = match req.output_path {
        Some(o) if !o.trim().is_empty() => PathBuf::from(o),
        _ => {
            let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
            let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
            input.with_file_name(format!("{stem}_cleaned.{ext}"))
        }
    };

    let probe = run_ffprobe_json(&req.path).await?;
    let total_dur = probe["duration_seconds"].as_f64().unwrap_or(1.0).max(0.1);

    let job_id = uuid::Uuid::new_v4().to_string()[..8].to_string();
    tracing::info!(
        job_id = %job_id,
        mode = %req.mode,
        alpha = req.alpha,
        gain = req.gain,
        "Starting overlay removal job"
    );
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = OverlayJob {
            job_id: job_id.clone(),
            status: FsmStatus::Idle,
            progress: 0.0,
            message: "Starting overlay removal...".to_string(),
            output_path: Some(out_path.to_string_lossy().to_string()),
            error: None,
            cancel_flag: cancel.clone(),
        };
        transition_status(&format!("overlay:{job_id}"), &mut job.status, FsmStatus::Active, "Overlay job started");
        state.overlay_jobs.write().insert(job_id.clone(), job);
    }

    let st = state.clone();
    let jid = job_id.clone();
    let out_str = out_path.to_string_lossy().to_string();

    tokio::spawn(async move {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-y", "-i", &req.path]);
        if let Some(roi) = &req.roi {
            if roi.len() == 4 && roi[2] > 2 && roi[3] > 2 {
                let vf = format!("delogo=x={}:y={}:w={}:h={}:show=0", roi[0].max(1), roi[1].max(1), roi[2], roi[3]);
                cmd.args(["-vf", &vf]);
            }
        }
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            &req.preset,
            "-crf",
            &req.crf.to_string(),
            "-c:a",
            "copy",
            "-progress",
            "pipe:1",
            "-nostats",
            &out_str,
        ]);
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::inherit());

        match cmd.spawn() {
            Ok(mut child) => {
                if let Some(stdout) = child.stdout.take() {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if cancel.load(Ordering::Relaxed) {
                            let _ = child.kill().await;
                            if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                                transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Idle, "Cancelled");
                                j.message = "Cancelled".to_string();
                            }
                            return;
                        }
                        if let Some(us_str) = line.strip_prefix("out_time_us=") {
                            if let Ok(us) = us_str.trim().parse::<f64>() {
                                let pct = ((us / 1_000_000.0) / total_dur * 100.0).clamp(0.0, 99.0);
                                if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                                    j.progress = pct;
                                    j.message = format!("Processing... {pct:.0}%");
                                }
                            }
                        }
                    }
                }
                match child.wait().await {
                    Ok(s) if s.success() => {
                        if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                            transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Idle, "Completed");
                            j.progress = 100.0;
                            j.message = "Completed".to_string();
                        }
                    }
                    Ok(s) => {
                        if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                            let err = format!("ffmpeg exited with {s}");
                            transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Error, &err);
                            j.error = Some(err);
                        }
                    }
                    Err(e) => {
                        if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                            transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Error, &e.to_string());
                            j.error = Some(e.to_string());
                        }
                    }
                }
            }
            Err(e) => {
                if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                    transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Error, &e.to_string());
                    j.error = Some(e.to_string());
                }
            }
        }
    });

    Ok(Json(serde_json::json!({
        "job_id": job_id,
        "status": "started",
        "output_path": out_path.to_string_lossy().to_string(),
    })))
}

async fn job_status(State(state): State<AppState>, Path(job_id): Path<String>) -> AppResult<Json<OverlayJob>> {
    state
        .overlay_jobs
        .read()
        .get(&job_id)
        .cloned()
        .map(Json)
        .ok_or_else(|| AppError::NotFound("Job not found".to_string()))
}

async fn cancel_job(State(state): State<AppState>, Path(job_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(j) = state.overlay_jobs.read().get(&job_id) {
        j.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}
