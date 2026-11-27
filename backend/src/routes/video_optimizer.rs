use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::services::video_optimizer_service::{
    apply_preset_params, run_ffmpeg_encode, run_ffprobe_json, EncodeParams, VideoBatchItemState,
};
use crate::services::{find_binary, open_in_explorer, pick_files_native};
use crate::state::{AppState, VideoBatchJob, VideoJob};
use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::path::Path as StdPath;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
pub struct ProbeRequest {
    pub file_path: String,
}

#[derive(Debug, Deserialize)]
pub struct ProbeBatchRequest {
    pub file_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OptimizeRequest {
    pub file_path: String,
    #[serde(default = "def_preset")]
    pub preset: String,
    #[serde(default = "def_res")]
    pub target_resolution: String,
    #[serde(default = "def_fps")]
    pub target_fps: u32,
    #[serde(default = "def_crf")]
    pub crf: u32,
    #[serde(default = "def_maxrate")]
    pub maxrate: String,
    #[serde(default = "def_bufsize")]
    pub bufsize: String,
    #[serde(default = "def_true")]
    pub tone_map_hdr: bool,
}

#[derive(Debug, Deserialize)]
pub struct OptimizeBatchRequest {
    pub file_paths: Vec<String>,
    #[serde(default = "def_preset")]
    pub preset: String,
    #[serde(default = "def_res")]
    pub target_resolution: String,
    #[serde(default = "def_fps")]
    pub target_fps: u32,
    #[serde(default = "def_crf")]
    pub crf: u32,
    #[serde(default = "def_maxrate")]
    pub maxrate: String,
    #[serde(default = "def_bufsize")]
    pub bufsize: String,
    #[serde(default = "def_true")]
    pub tone_map_hdr: bool,
}

#[derive(Debug, Deserialize)]
pub struct OpenFolderReq {
    pub file_path: Option<String>,
    pub path: Option<String>,
}

fn def_preset() -> String { "custom".to_string() }
fn def_res() -> String { "1080p".to_string() }
fn def_fps() -> u32 { 30 }
fn def_crf() -> u32 { 20 }
fn def_maxrate() -> String { "12M".to_string() }
fn def_bufsize() -> String { "24M".to_string() }
fn def_true() -> bool { true }

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/video/status", get(video_status))
        .route("/api/video/pick-file", post(pick_videos))
        .route("/api/video/pick-files", post(pick_videos))
        .route("/api/video/probe", post(probe_single))
        .route("/api/video/probe-batch", post(probe_batch))
        .route("/api/video/optimize", post(optimize_single))
        .route("/api/video/optimize-batch", post(optimize_batch))
        .route("/api/video/job/{job_id}", get(get_job))
        .route("/api/video/batch/{batch_id}", get(get_batch))
        .route("/api/video/cancel/{job_id}", post(cancel_job))
        .route("/api/video/cancel-batch/{batch_id}", post(cancel_batch))
        .route("/api/video/open-folder", post(open_folder_route))
}

async fn video_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let ffmpeg_ok = find_binary("ffmpeg").is_some();
    let ffprobe_ok = find_binary("ffprobe").is_some();
    let running_jobs = state.video_jobs.read().values().filter(|j| j.status == FsmStatus::Active).count();
    let running_batches = state.video_batches.read().values().filter(|b| b.status == FsmStatus::Active).count();
    Json(serde_json::json!({
        "ffmpeg_available": ffmpeg_ok,
        "ffprobe_available": ffprobe_ok,
        "ready": ffmpeg_ok && ffprobe_ok,
        "active_jobs_count": running_jobs,
        "active_batches_count": running_batches,
    }))
}

async fn pick_videos() -> Json<serde_json::Value> {
    let paths = pick_files_native(
        true,
        "Video Files (*.mov;*.mp4;*.m4v;*.mkv;*.webm;*.avi)|*.mov;*.mp4;*.m4v;*.mkv;*.webm;*.avi|All Files (*.*)|*.*",
        "Select Video Files to Optimize",
        None,
    )
    .await;

    if paths.is_empty() {
        return Json(serde_json::json!({
            "success": false, "files": [], "file_paths": [], "file_path": null,
        }));
    }

    let items: Vec<serde_json::Value> = paths
        .iter()
        .map(|p| {
            let pb = StdPath::new(p);
            let sz = std::fs::metadata(pb).map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
            serde_json::json!({
                "file_path": p,
                "filename": pb.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                "size_mb": (sz * 100.0).round() / 100.0,
            })
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "files": items,
        "file_paths": paths,
        "file_path": paths[0],
    }))
}

async fn probe_single(Json(req): Json<ProbeRequest>) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(run_ffprobe_json(&req.file_path).await?))
}

async fn probe_batch(Json(req): Json<ProbeBatchRequest>) -> Json<serde_json::Value> {
    let mut items = Vec::new();
    for path in req.file_paths {
        match run_ffprobe_json(&path).await {
            Ok(val) => items.push(val),
            Err(e) => {
                let pb = StdPath::new(&path);
                let sz = std::fs::metadata(pb).map(|m| ((m.len() as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0).unwrap_or(0.0);
                items.push(serde_json::json!({
                    "file_path": path,
                    "filename": pb.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                    "size_mb": sz,
                    "error": e.to_string(),
                }));
            }
        }
    }
    Json(serde_json::json!({ "items": items }))
}

async fn optimize_single(
    State(state): State<AppState>,
    Json(req): Json<OptimizeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if find_binary("ffmpeg").is_none() {
        return Err(AppError::Internal("FFmpeg is not installed in PATH.".to_string()));
    }
    let (res, fps, crf, maxrate, bufsize) = apply_preset_params(
        &req.preset, &req.target_resolution, req.target_fps, req.crf, &req.maxrate, &req.bufsize,
    );
    let job_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let orig_size = std::fs::metadata(&req.file_path).map(|m| m.len()).unwrap_or(0);

    {
        let mut job = VideoJob {
            job_id: job_id.clone(),
            status: FsmStatus::Idle,
            progress: 0.0,
            stage: "encoding".to_string(),
            message: "Starting optimization...".to_string(),
            input_path: req.file_path.clone(),
            output_path: None,
            original_size: orig_size,
            output_size: None,
            error: None,
            cancel_flag: cancel.clone(),
        };
        transition_status(&format!("video:{job_id}"), &mut job.status, FsmStatus::Active, "Optimization started");
        state.video_jobs.write().insert(job_id.clone(), job);
    }

    let st = state.clone();
    let jid = job_id.clone();
    let params = EncodeParams {
        file_path: req.file_path,
        target_resolution: res,
        target_fps: fps,
        crf,
        maxrate,
        bufsize,
        tone_map_hdr: req.tone_map_hdr,
    };
    tokio::spawn(async move {
        let res = run_ffmpeg_encode(&params, cancel, |pct, _, _, _| {
            if let Some(job) = st.video_jobs.write().get_mut(&jid) {
                job.progress = pct;
                job.message = format!("Encoding... {pct:.0}%");
            }
        })
        .await;
        match res {
            Ok((out_path, out_size, _, _)) => {
                if let Some(job) = st.video_jobs.write().get_mut(&jid) {
                    transition_status(&format!("video:{jid}"), &mut job.status, FsmStatus::Idle, "Optimization completed");
                    job.progress = 100.0;
                    job.stage = "completed".to_string();
                    job.output_path = Some(out_path);
                    job.output_size = Some(out_size);
                    job.message = "Optimization complete!".to_string();
                }
            }
            Err(e) => {
                if let Some(job) = st.video_jobs.write().get_mut(&jid) {
                    transition_status(&format!("video:{jid}"), &mut job.status, FsmStatus::Error, &e);
                    job.stage = "error".to_string();
                    job.error = Some(e.clone());
                    job.message = e;
                }
            }
        }
    });

    Ok(Json(serde_json::json!({ "success": true, "job_id": job_id, "status": "active" })))
}

async fn optimize_batch(
    State(state): State<AppState>,
    Json(req): Json<OptimizeBatchRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if find_binary("ffmpeg").is_none() {
        return Err(AppError::Internal("FFmpeg is not installed in PATH.".to_string()));
    }
    if req.file_paths.is_empty() {
        return Err(AppError::BadRequest("No files provided for batch optimization.".to_string()));
    }

    let (res, fps, crf, maxrate, bufsize) = apply_preset_params(
        &req.preset, &req.target_resolution, req.target_fps, req.crf, &req.maxrate, &req.bufsize,
    );
    let batch_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let total = req.file_paths.len();

    let items_init: Vec<VideoBatchItemState> = req
        .file_paths
        .iter()
        .map(|p| {
            let pb = StdPath::new(p);
            let sz = std::fs::metadata(pb).map(|m| ((m.len() as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0).unwrap_or(0.0);
            VideoBatchItemState {
                file_path: p.clone(),
                filename: pb.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string(),
                size_mb: sz,
                status: "queued".to_string(),
                progress: 0.0,
                output_path: None,
                output_size_mb: 0.0,
                reduction_percent: 0.0,
                error: None,
            }
        })
        .collect();

    {
        let mut batch = VideoBatchJob {
            batch_id: batch_id.clone(),
            status: FsmStatus::Idle,
            total,
            total_files: total,
            completed: 0,
            completed_files: 0,
            failed: 0,
            current_index: 0,
            current_file: items_init.first().map(|i| i.filename.clone()).unwrap_or_default(),
            progress: 0.0,
            overall_progress: 0.0,
            speed: "0x".to_string(),
            current_fps: 0.0,
            eta_seconds: 0,
            total_orig_mb: 0.0,
            total_out_mb: 0.0,
            total_reduction_percent: 0.0,
            items: items_init,
            jobs: Vec::new(),
            cancel_flag: cancel.clone(),
        };
        transition_status(&format!("video_batch:{batch_id}"), &mut batch.status, FsmStatus::Active, "Batch started");
        state.video_batches.write().insert(batch_id.clone(), batch);
    }

    let st = state.clone();
    let bid = batch_id.clone();
    tokio::spawn(async move {
        for (idx, path) in req.file_paths.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let fname = StdPath::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if let Some(b) = st.video_batches.write().get_mut(&bid) {
                b.current_index = idx;
                b.current_file = fname;
                if let Some(it) = b.items.get_mut(idx) {
                    it.status = "processing".to_string();
                }
            }
            let params = EncodeParams {
                file_path: path.clone(),
                target_resolution: res.clone(),
                target_fps: fps,
                crf,
                maxrate: maxrate.clone(),
                bufsize: bufsize.clone(),
                tone_map_hdr: req.tone_map_hdr,
            };
            let result = run_ffmpeg_encode(&params, cancel.clone(), |pct, speed, cfps, eta| {
                if let Some(b) = st.video_batches.write().get_mut(&bid) {
                    if let Some(it) = b.items.get_mut(idx) {
                        it.progress = pct;
                    }
                    b.speed = speed.to_string();
                    b.current_fps = cfps;
                    b.eta_seconds = eta;
                    let overall = (((b.completed_files as f64 + (pct / 100.0)) / total.max(1) as f64) * 100.0).min(99.9);
                    b.progress = overall;
                    b.overall_progress = (overall * 10.0).round() / 10.0;
                }
            })
            .await;

            if let Some(b) = st.video_batches.write().get_mut(&bid) {
                match result {
                    Ok((out_path, _, out_mb, red)) => {
                        if let Some(it) = b.items.get_mut(idx) {
                            it.status = "completed".to_string();
                            it.progress = 100.0;
                            it.output_path = Some(out_path);
                            it.output_size_mb = out_mb;
                            it.reduction_percent = red;
                        }
                        b.completed += 1;
                        b.completed_files += 1;
                    }
                    Err(e) => {
                        if let Some(it) = b.items.get_mut(idx) {
                            it.status = if cancel.load(Ordering::Relaxed) { "canceled".into() } else { "failed".into() };
                            it.error = Some(e);
                        }
                        b.failed += 1;
                    }
                }
            }
        }
        if let Some(b) = st.video_batches.write().get_mut(&bid) {
            let was_cancelled = cancel.load(Ordering::Relaxed);
            transition_status(
                &format!("video_batch:{bid}"),
                &mut b.status,
                FsmStatus::Idle,
                if was_cancelled { "Batch cancelled" } else { "Batch finished" },
            );
            b.progress = 100.0;
            b.overall_progress = 100.0;
            let total_orig: f64 = b.items.iter().map(|i| i.size_mb).sum();
            let total_out: f64 = b.items.iter().filter(|i| i.status == "completed").map(|i| i.output_size_mb).sum();
            let red = if total_orig > 0.0 { (((total_orig - total_out) / total_orig.max(0.1)) * 1000.0).round() / 10.0 } else { 0.0 };
            b.total_orig_mb = (total_orig * 100.0).round() / 100.0;
            b.total_out_mb = (total_out * 100.0).round() / 100.0;
            b.total_reduction_percent = red.max(0.0);
        }
    });

    Ok(Json(serde_json::json!({ "success": true, "batch_id": batch_id, "total_files": total, "status": "active" })))
}

async fn get_job(State(state): State<AppState>, Path(job_id): Path<String>) -> AppResult<Json<VideoJob>> {
    state.video_jobs.read().get(&job_id).cloned().map(Json).ok_or_else(|| AppError::NotFound("Job not found".to_string()))
}

async fn get_batch(State(state): State<AppState>, Path(batch_id): Path<String>) -> AppResult<Json<VideoBatchJob>> {
    state.video_batches.read().get(&batch_id).cloned().map(Json).ok_or_else(|| AppError::NotFound("Batch not found".to_string()))
}

async fn cancel_job(State(state): State<AppState>, Path(job_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(job) = state.video_jobs.read().get(&job_id) {
        job.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}

async fn cancel_batch(State(state): State<AppState>, Path(batch_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(batch) = state.video_batches.read().get(&batch_id) {
        batch.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}

async fn open_folder_route(Json(req): Json<OpenFolderReq>) -> AppResult<Json<serde_json::Value>> {
    let raw = req.file_path.or(req.path).unwrap_or_default();
    if raw.trim().is_empty() {
        return Err(AppError::BadRequest("Path is required".to_string()));
    }
    open_in_explorer(StdPath::new(raw.trim()), true)?;
    Ok(Json(serde_json::json!({ "success": true })))
}
