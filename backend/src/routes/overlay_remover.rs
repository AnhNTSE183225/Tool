use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::services::overlay_remover_calibration::{
    encode_rgb_jpeg_b64, get_cached_calibration, put_cached_calibration, sample_video_calibration,
};
use crate::services::overlay_remover_service::{
    process_rgb_frame, run_full_video_restore, FrameProcessParams,
};
use crate::services::video_optimizer_service::run_ffprobe_json;
use crate::services::{open_in_explorer, pick_files_native};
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
use tokio::io::{AsyncReadExt, AsyncSeekExt};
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

fn def_samples() -> usize { 35 }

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
    pub feather: usize,
    #[serde(default = "def_true")]
    pub knee_limiting: bool,
    #[serde(default = "def_suppress")]
    pub suppress_edges: f64,
    #[serde(default = "def_med")]
    pub denoise_chroma: String,
    #[serde(default = "def_subtle")]
    pub denoise_luma: String,
    #[serde(default = "def_surface")]
    pub ambient_model: String,
    #[serde(default = "def_desat")]
    pub desaturate: f64,
    #[serde(default = "def_rad")]
    pub inpaint_radius: usize,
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
    #[serde(default = "def_feather")]
    pub feather: usize,
    #[serde(default = "def_true")]
    pub knee_limiting: bool,
    #[serde(default = "def_suppress")]
    pub suppress_edges: f64,
    #[serde(default = "def_med")]
    pub denoise_chroma: String,
    #[serde(default = "def_subtle")]
    pub denoise_luma: String,
    #[serde(default = "def_surface")]
    pub ambient_model: String,
    #[serde(default = "def_desat")]
    pub desaturate: f64,
    #[serde(default = "def_rad")]
    pub inpaint_radius: usize,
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

#[derive(Debug, Deserialize)]
pub struct OpenFolderReq {
    pub path: String,
}

fn def_mode() -> String { "alpha_unmix".to_string() }
fn def_alpha() -> f64 { 0.65 }
fn def_one() -> f64 { 1.0 }
fn def_feather() -> usize { 14 }
fn def_true() -> bool { true }
fn def_suppress() -> f64 { 0.70 }
fn def_med() -> String { "medium".to_string() }
fn def_subtle() -> String { "subtle".to_string() }
fn def_surface() -> String { "surface".to_string() }
fn def_desat() -> f64 { 0.75 }
fn def_rad() -> usize { 3 }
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
        .route("/api/overlay-remover/open-folder", post(open_folder_route))
}

fn to_roi_arr(roi: Option<&Vec<i64>>) -> Option<[i64; 4]> {
    roi.filter(|r| r.len() == 4 && r[2] > 2 && r[3] > 2)
        .map(|r| [r[0], r[1], r[2], r[3]])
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
    let fname = StdPath::new(&paths[0]).file_name().and_then(|n| n.to_str()).unwrap_or("");
    Json(serde_json::json!({
        "success": true,
        "filename": fname,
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
    let p = StdPath::new(req.path.trim());
    if !p.is_file() {
        return Err(AppError::NotFound("Video file not found".to_string()));
    }
    let started = std::time::Instant::now();
    let info = run_ffprobe_json(&req.path).await?;
    let w = info["width"].as_u64().unwrap_or(720) as usize;
    let h = info["height"].as_u64().unwrap_or(1280) as usize;
    let dur = info["duration_seconds"].as_f64().unwrap_or(5.0);

    let key = p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_string();
    let (calib, summary) = sample_video_calibration(p, w, h, dur, req.num_samples).await?;
    put_cached_calibration(key, calib);

    let elapsed = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    let mut val = serde_json::to_value(summary).unwrap();
    val["elapsed_sec"] = serde_json::json!(elapsed);
    Ok(Json(val))
}

async fn list_examples() -> Json<serde_json::Value> {
    let dirs = [r"D:\OverlayUnedited", r"D:\real\Unknown\OverlayUnedited"];
    let mut examples = Vec::new();
    for dir_str in dirs {
        let sample_dir = StdPath::new(dir_str);
        if sample_dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(sample_dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("mp4")).unwrap_or(false) {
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
            if !examples.is_empty() {
                break;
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
                return Ok(Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, len.to_string())
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{file_size}"))
                    .body(Body::from_stream(ReaderStream::new(file.take(len))))
                    .unwrap());
            }
        }
    }

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, file_size.to_string())
        .body(Body::from_stream(ReaderStream::new(file)))
        .unwrap())
}

async fn preview_frame(Json(req): Json<PreviewFrameReq>) -> AppResult<Json<serde_json::Value>> {
    let t0 = std::time::Instant::now();
    let p = StdPath::new(req.path.trim());
    if !p.is_file() {
        return Err(AppError::NotFound("Video file not found".to_string()));
    }
    let key = p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_string();
    let calib = if let Some(c) = get_cached_calibration(&key) {
        c
    } else {
        let info = run_ffprobe_json(&req.path).await?;
        let w = info["width"].as_u64().unwrap_or(720) as usize;
        let h = info["height"].as_u64().unwrap_or(1280) as usize;
        let dur = info["duration_seconds"].as_f64().unwrap_or(5.0);
        let (c, _) = sample_video_calibration(p, w, h, dur, 24).await?;
        put_cached_calibration(key, c.clone());
        c
    };

    let ts_sec = (req.timestamp_ms / 1000.0).max(0.0);
    let raw_out = Command::new("ffmpeg")
        .args([
            "-y",
            "-ss", &format!("{ts_sec:.3}"),
            "-i", &req.path,
            "-vframes", "1",
            "-f", "rawvideo",
            "-pix_fmt", "rgb24",
            "pipe:1",
        ])
        .output()
        .await?;

    let expected = calib.width * calib.height * 3;
    if !raw_out.status.success() || raw_out.stdout.len() < expected {
        return Err(AppError::BadRequest("Failed to extract preview frame".to_string()));
    }

    let orig_rgb = &raw_out.stdout[..expected];
    let params = FrameProcessParams {
        mode: req.mode.clone(),
        alpha: req.alpha,
        gain: req.gain,
        feather: req.feather,
        knee_limiting: req.knee_limiting,
        suppress_edges: req.suppress_edges,
        denoise_chroma: req.denoise_chroma.clone(),
        denoise_luma: req.denoise_luma.clone(),
        ambient_model: req.ambient_model.clone(),
        desaturate: req.desaturate,
        inpaint_radius: req.inpaint_radius,
        roi: to_roi_arr(req.roi.as_ref()),
    };
    let clean_rgb = process_rgb_frame(orig_rgb, &calib, &params);
    let orig_uri = encode_rgb_jpeg_b64(orig_rgb, calib.width, calib.height, 85)?;
    let clean_uri = encode_rgb_jpeg_b64(&clean_rgb, calib.width, calib.height, 85)?;
    let latency_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;

    Ok(Json(serde_json::json!({
        "original": orig_uri,
        "cleaned": clean_uri,
        "original_image": orig_uri,
        "preview_image": clean_uri,
        "timestamp_ms": req.timestamp_ms,
        "latency_ms": latency_ms,
        "width": calib.width,
        "height": calib.height,
    })))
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
    let w = probe["width"].as_u64().unwrap_or(720) as usize;
    let h = probe["height"].as_u64().unwrap_or(1280) as usize;
    let dur = probe["duration_seconds"].as_f64().unwrap_or(1.0).max(0.1);
    let fps = probe["fps"].as_f64().unwrap_or(30.0);
    let total_frames = (dur * fps).round().max(1.0) as u64;

    let key = input.canonicalize().unwrap_or_else(|_| input.clone()).to_string_lossy().to_string();
    let calib = if let Some(c) = get_cached_calibration(&key) {
        c
    } else {
        let (c, _) = sample_video_calibration(&input, w, h, dur, 24).await?;
        put_cached_calibration(key, c.clone());
        c
    };

    let job_id = uuid::Uuid::new_v4().to_string()[..8].to_string();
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
    let in_str = req.path.clone();
    let preset = req.preset.clone();
    let crf = req.crf;
    let params = FrameProcessParams {
        mode: req.mode,
        alpha: req.alpha,
        gain: req.gain,
        feather: req.feather,
        knee_limiting: req.knee_limiting,
        suppress_edges: req.suppress_edges,
        denoise_chroma: req.denoise_chroma,
        denoise_luma: req.denoise_luma,
        ambient_model: req.ambient_model,
        desaturate: req.desaturate,
        inpaint_radius: req.inpaint_radius,
        roi: to_roi_arr(req.roi.as_ref()),
    };

    tokio::spawn(async move {
        let res = run_full_video_restore(
            &in_str,
            &out_str,
            fps,
            total_frames,
            calib,
            params,
            crf,
            &preset,
            cancel.clone(),
            |pct| {
                if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
                    j.progress = pct;
                    j.message = format!("Processing... {pct:.0}%");
                }
            },
        )
        .await;

        if let Some(j) = st.overlay_jobs.write().get_mut(&jid) {
            match res {
                Ok(_) => {
                    transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Idle, "Completed");
                    j.progress = 100.0;
                    j.message = "Completed".to_string();
                }
                Err(e) if cancel.load(Ordering::Relaxed) => {
                    transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Idle, "Cancelled");
                    j.message = e;
                }
                Err(e) => {
                    transition_status(&format!("overlay:{jid}"), &mut j.status, FsmStatus::Error, &e);
                    j.error = Some(e);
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
    state.overlay_jobs.read().get(&job_id).cloned().map(Json).ok_or_else(|| AppError::NotFound("Job not found".to_string()))
}

async fn cancel_job(State(state): State<AppState>, Path(job_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(j) = state.overlay_jobs.read().get(&job_id) {
        j.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}

async fn open_folder_route(Json(req): Json<OpenFolderReq>) -> AppResult<Json<serde_json::Value>> {
    open_in_explorer(StdPath::new(req.path.trim()), true)?;
    Ok(Json(serde_json::json!({ "success": true })))
}
