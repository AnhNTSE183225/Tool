use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::services::{find_binary, open_in_explorer, pick_files_native, unique_file_path};
use crate::state::{AppState, VideoBatchJob, VideoJob};
use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::path::{Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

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
    pub path: String,
}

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

async fn video_status() -> Json<serde_json::Value> {
    let ffmpeg_ok = find_binary("ffmpeg").is_some();
    let ffprobe_ok = find_binary("ffprobe").is_some();
    Json(serde_json::json!({
        "ffmpeg_available": ffmpeg_ok,
        "ffprobe_available": ffprobe_ok,
        "ready": ffmpeg_ok && ffprobe_ok,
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
            "success": false,
            "files": [],
            "file_paths": [],
            "file_path": null,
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
    let rotation = video_stream["tags"]["rotate"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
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

    let mut warnings = Vec::new();
    if bitrate_mbps > 20.0 {
        warnings.push(format!("Very high bitrate ({bitrate_mbps} Mbps)."));
    }
    if is_hdr {
        warnings.push("HDR color space detected; tone-mapping to SDR BT.709 recommended.".to_string());
    }

    Ok(serde_json::json!({
        "file_path": file_path,
        "filename": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "width": display_w,
        "height": display_h,
        "is_portrait": is_portrait,
        "fps": fps,
        "bitrate_mbps": bitrate_mbps,
        "duration_seconds": duration_seconds,
        "size_bytes": size_bytes,
        "size_mb": size_mb,
        "codec": codec,
        "pix_fmt": pix_fmt,
        "is_hdr": is_hdr,
        "warnings": warnings,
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
            Err(e) => items.push(serde_json::json!({
                "file_path": path,
                "error": e.to_string(),
            })),
        }
    }
    Json(serde_json::json!({ "items": items }))
}

async fn execute_ffmpeg_job(
    state: AppState,
    job_id: String,
    req: OptimizeRequest,
    cancel: Arc<AtomicBool>,
) -> Result<(String, u64), String> {
    let probe = run_ffprobe_json(&req.file_path)
        .await
        .map_err(|e| e.to_string())?;
    let total_dur = probe["duration_seconds"].as_f64().unwrap_or(0.0).max(0.1);
    let is_hdr = probe["is_hdr"].as_bool().unwrap_or(false);

    let src = PathBuf::from(&req.file_path);
    let out_dir = src.parent().unwrap_or_else(|| StdPath::new(".")).join("optimized");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
    let out_path = unique_file_path(&out_dir, &format!("{stem}_optimized.mp4"));

    let mut filters = Vec::new();
    if req.tone_map_hdr && is_hdr {
        filters.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709:t=bt709:m=bt709:r=tv,format=yuv420p".to_string());
    }
    match req.target_resolution.to_lowercase().as_str() {
        "1080p" => filters.push("scale='if(gt(iw,ih),min(1920,iw),-2)':'if(gt(iw,ih),-2,min(1920,ih))'".to_string()),
        "720p" => filters.push("scale='if(gt(iw,ih),min(1280,iw),-2)':'if(gt(iw,ih),-2,min(1280,ih))'".to_string()),
        "4k" => filters.push("scale='if(gt(iw,ih),min(3840,iw),-2)':'if(gt(iw,ih),-2,min(3840,ih))'".to_string()),
        _ => filters.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string()),
    }
    filters.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string());
    let vf = filters.join(",");

    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-y",
        "-i",
        &req.file_path,
        "-map",
        "0:v:0",
        "-map",
        "0:a:0?",
        "-vf",
        &vf,
    ]);
    if req.target_fps > 0 {
        cmd.args(["-r", &req.target_fps.to_string()]);
    }
    cmd.args([
        "-c:v",
        "libx264",
        "-preset",
        "slow",
        "-crf",
        &req.crf.to_string(),
        "-pix_fmt",
        "yuv420p",
        "-maxrate",
        &req.maxrate,
        "-bufsize",
        &req.bufsize,
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        "-progress",
        "pipe:1",
        "-nostats",
        &out_path.to_string_lossy(),
    ]);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::inherit());

    let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn ffmpeg: {e}"))?;
    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                return Err("Cancelled by user".to_string());
            }
            if let Some(us_str) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = us_str.trim().parse::<f64>() {
                    let secs = us / 1_000_000.0;
                    let pct = ((secs / total_dur) * 100.0).clamp(0.0, 99.0);
                    if let Some(job) = state.video_jobs.write().get_mut(&job_id) {
                        job.progress = pct;
                        job.message = format!("Encoding... {pct:.0}%");
                    }
                }
            }
        }
    }

    let status = child.wait().await.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("ffmpeg exited with status {status}"));
    }

    let out_size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok((out_path.to_string_lossy().to_string(), out_size))
}

async fn optimize_single(
    State(state): State<AppState>,
    Json(req): Json<OptimizeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if find_binary("ffmpeg").is_none() {
        return Err(AppError::Internal("FFmpeg is not installed in PATH.".to_string()));
    }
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
    tokio::spawn(async move {
        match execute_ffmpeg_job(st.clone(), jid.clone(), req, cancel).await {
            Ok((out_path, out_size)) => {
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

    Ok(Json(serde_json::json!({ "job_id": job_id, "status": "active" })))
}

async fn optimize_batch(
    State(state): State<AppState>,
    Json(req): Json<OptimizeBatchRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if find_binary("ffmpeg").is_none() {
        return Err(AppError::Internal("FFmpeg is not installed in PATH.".to_string()));
    }
    let batch_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let total = req.file_paths.len();

    {
        let mut batch = VideoBatchJob {
            batch_id: batch_id.clone(),
            status: FsmStatus::Idle,
            total,
            completed: 0,
            failed: 0,
            current_file: String::new(),
            progress: 0.0,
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
            let jid = uuid::Uuid::new_v4().to_string();
            if let Some(b) = st.video_batches.write().get_mut(&bid) {
                b.current_file = path.clone();
                b.jobs.push(jid.clone());
                b.progress = (idx as f64 / total.max(1) as f64) * 100.0;
            }
            let single_req = OptimizeRequest {
                file_path: path.clone(),
                target_resolution: req.target_resolution.clone(),
                target_fps: req.target_fps,
                crf: req.crf,
                maxrate: req.maxrate.clone(),
                bufsize: req.bufsize.clone(),
                tone_map_hdr: req.tone_map_hdr,
            };
            let orig_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            st.video_jobs.write().insert(
                jid.clone(),
                VideoJob {
                    job_id: jid.clone(),
                    status: FsmStatus::Active,
                    progress: 0.0,
                    stage: "encoding".to_string(),
                    message: "Encoding...".to_string(),
                    input_path: path.clone(),
                    output_path: None,
                    original_size: orig_size,
                    output_size: None,
                    error: None,
                    cancel_flag: cancel.clone(),
                },
            );
            match execute_ffmpeg_job(st.clone(), jid.clone(), single_req, cancel.clone()).await {
                Ok((out_path, out_size)) => {
                    if let Some(j) = st.video_jobs.write().get_mut(&jid) {
                        transition_status(&format!("video:{jid}"), &mut j.status, FsmStatus::Idle, "Batch item completed");
                        j.progress = 100.0;
                        j.output_path = Some(out_path);
                        j.output_size = Some(out_size);
                    }
                    if let Some(b) = st.video_batches.write().get_mut(&bid) {
                        b.completed += 1;
                    }
                }
                Err(e) => {
                    if let Some(j) = st.video_jobs.write().get_mut(&jid) {
                        transition_status(&format!("video:{jid}"), &mut j.status, FsmStatus::Error, &e);
                        j.error = Some(e);
                    }
                    if let Some(b) = st.video_batches.write().get_mut(&bid) {
                        b.failed += 1;
                    }
                }
            }
        }
        if let Some(b) = st.video_batches.write().get_mut(&bid) {
            transition_status(&format!("video_batch:{bid}"), &mut b.status, FsmStatus::Idle, "Batch finished");
            b.progress = 100.0;
        }
    });

    Ok(Json(serde_json::json!({ "batch_id": batch_id, "status": "active" })))
}

async fn get_job(State(state): State<AppState>, Path(job_id): Path<String>) -> AppResult<Json<VideoJob>> {
    state
        .video_jobs
        .read()
        .get(&job_id)
        .cloned()
        .map(Json)
        .ok_or_else(|| AppError::NotFound("Job not found".to_string()))
}

async fn get_batch(State(state): State<AppState>, Path(batch_id): Path<String>) -> AppResult<Json<VideoBatchJob>> {
    state
        .video_batches
        .read()
        .get(&batch_id)
        .cloned()
        .map(Json)
        .ok_or_else(|| AppError::NotFound("Batch not found".to_string()))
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
    let p = StdPath::new(&req.path);
    open_in_explorer(p, true)?;
    Ok(Json(serde_json::json!({ "success": true })))
}
