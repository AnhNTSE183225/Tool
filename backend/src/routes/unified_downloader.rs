use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{DownloadsRepo, SettingsRepo};
use crate::routes::{furaffinity, inkbunny, pixiv, tiktok_downloader, x_downloader};
use crate::services::{build_zip_bytes, find_binary, sanitize_filename, unique_file_path};
use crate::state::{AppState, DownloadJob};
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::process::Command;

#[derive(Debug, Deserialize)]
pub struct InspectRequest {
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedMediaItem {
    pub id: String,
    pub platform: String,
    pub post_id: String,
    pub author_name: String,
    pub author_handle: String,
    pub author_avatar: Option<String>,
    pub title: String,
    pub post_folder_name: Option<String>,
    pub full_text: Option<String>,
    pub r#type: String,
    pub url: String,
    pub preview_url: Option<String>,
    pub filename: String,
    pub selected_variant_url: Option<String>,
    #[serde(default)]
    pub extract_audio: bool,
    pub total_media_in_post: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct UnifiedDownloadRequest {
    pub items: Vec<UnifiedMediaItem>,
    pub custom_dir: Option<String>,
    pub subfolder: Option<String>,
    #[serde(default = "def_smart")]
    pub folder_mode: String,
    #[serde(default)]
    pub include_at_symbol: bool,
}

fn def_smart() -> String { "smart".to_string() }

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/downloader/inspect", post(inspect_unified))
        .route("/api/downloader/download-local", post(download_local))
        .route("/api/downloader/download-zip", post(download_zip))
        .route("/api/downloader/progress", get(get_progress))
        .route("/api/downloader/cancel/{job_id}", post(cancel_job))
        .route("/api/downloader/jobs/clear", post(clear_jobs))
        .route("/api/downloader/history", get(get_history))
}

fn detect_platform(url: &str) -> &'static str {
    let u = url.to_lowercase();
    if u.contains("twitter.com") || u.contains("x.com") || u.contains("t.co") {
        "x"
    } else if u.contains("pixiv.net") || u.contains("pximg.net") {
        "pixiv"
    } else if u.contains("tiktok.com") {
        "tiktok"
    } else if u.contains("inkbunny.net") {
        "inkbunny"
    } else if u.contains("furaffinity.net") || u.contains("facdn.net") {
        "furaffinity"
    } else if u.contains("youtube.com") || u.contains("youtu.be") {
        "youtube"
    } else {
        "generic"
    }
}

async fn inspect_youtube_or_generic(url: &str, platform: &str) -> Result<Vec<serde_json::Value>, String> {
    let out = Command::new("yt-dlp")
        .args(["-J", "--no-warnings", "--no-playlist", url])
        .output()
        .await
        .map_err(|e| format!("Failed to invoke yt-dlp: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let id = info["id"].as_str().unwrap_or("video");
    let title = info["title"].as_str().unwrap_or("Media");
    let uploader = info["uploader"]
        .as_str()
        .or_else(|| info["channel"].as_str())
        .unwrap_or("Creator");
    let thumb = info["thumbnail"].as_str().unwrap_or("");
    let dl_url = info["url"].as_str().unwrap_or(url);
    let ext = info["ext"].as_str().unwrap_or("mp4");

    Ok(vec![serde_json::json!({
        "id": format!("{platform}_{id}"),
        "platform": platform,
        "post_id": id,
        "author_name": uploader,
        "author_handle": uploader,
        "title": title,
        "type": "video",
        "url": dl_url,
        "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/media/proxy?url={}", urlencoding::encode(thumb))) },
        "filename": format!("{}.{ext}", sanitize_filename(title)),
        "duration": info["duration"],
        "variants": [],
        "total_media_in_post": 1,
    })])
}

async fn inspect_unified(
    State(state): State<AppState>,
    Json(req): Json<InspectRequest>,
) -> Json<serde_json::Value> {
    let mut urls = req.urls.unwrap_or_default();
    if let Some(u) = req.url {
        if !u.trim().is_empty() {
            urls.push(u);
        }
    }
    if urls.is_empty() {
        return Json(serde_json::json!({ "success": false, "items": [], "error": "No URLs provided" }));
    }

    let mut all_items = Vec::new();
    let mut errors = Vec::new();

    for raw in urls {
        let u = raw.trim();
        let platform = detect_platform(u);
        let res = match platform {
            "x" => x_downloader::inspect_x_url(&state, u)
                .await
                .map(|t| t["media"].as_array().cloned().unwrap_or_default()),
            "pixiv" => pixiv::inspect_pixiv_unified(&state, u).await,
            "tiktok" => tiktok_downloader::inspect_tiktok_url(&state, u)
                .await
                .map(|p| p["media"].as_array().cloned().unwrap_or_default()),
            "inkbunny" => inkbunny::inspect_inkbunny_url(&state, u).await,
            "furaffinity" => furaffinity::inspect_fa_url(&state, u).await,
            _ => inspect_youtube_or_generic(u, platform).await,
        };

        match res {
            Ok(items) => all_items.extend(items),
            Err(e) => errors.push(format!("{u}: {e}")),
        }
    }

    Json(serde_json::json!({
        "success": !all_items.is_empty(),
        "items": all_items,
        "total": all_items.len(),
        "errors": errors,
    }))
}

async fn download_local(
    State(state): State<AppState>,
    Json(req): Json<UnifiedDownloadRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let mut base_dir = match req.custom_dir {
        Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d.trim()),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0,
    };
    if let Some(sf) = req.subfolder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        base_dir = base_dir.join(sanitize_filename(sf));
    }

    let job_id = uuid::Uuid::new_v4().to_string()[..8].to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let total = req.items.len();

    {
        let mut job = DownloadJob {
            job_id: job_id.clone(),
            status: FsmStatus::Idle,
            progress: 0.0,
            total,
            completed: 0,
            current_file: String::new(),
            message: "Starting download...".to_string(),
            error: None,
            saved_files: Vec::new(),
            cancel_flag: cancel.clone(),
        };
        transition_status(&format!("unified:{job_id}"), &mut job.status, FsmStatus::Active, "Unified download started");
        state.download_jobs.write().insert(job_id.clone(), job);
    }

    let st = state.clone();
    let jid = job_id.clone();
    tokio::spawn(async move {
        let mut saved = Vec::new();
        for (idx, item) in req.items.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
            let author = sanitize_filename(&item.author_handle);
            let author_dir = if req.include_at_symbol { format!("@{author}") } else { author.clone() };
            let target_dir = match req.folder_mode.as_str() {
                "flat" => base_dir.clone(),
                "author" => base_dir.join(&author_dir),
                "author_post" => base_dir.join(&author_dir).join(&item.post_id),
                _ => {
                    if item.total_media_in_post.unwrap_or(1) > 1 {
                        base_dir.join(&author_dir).join(&item.post_id)
                    } else {
                        base_dir.join(&author_dir)
                    }
                }
            };
            let _ = std::fs::create_dir_all(&target_dir);
            let fname = sanitize_filename(&item.filename);
            let dest = unique_file_path(&target_dir, &fname);

            let mut req_builder = st.http.get(dl_url);
            if item.platform == "pixiv" {
                req_builder = req_builder.header("Referer", "https://www.pixiv.net/");
            } else if item.platform == "furaffinity" {
                req_builder = req_builder.header("Referer", "https://www.furaffinity.net/");
            }

            if let Ok(resp) = req_builder.send().await {
                if let Ok(bytes) = resp.bytes().await {
                    if tokio::fs::write(&dest, &bytes).await.is_ok() {
                        let mut final_path = dest.clone();
                        if item.extract_audio && find_binary("ffmpeg").is_some() {
                            let mp3_path = dest.with_extension("mp3");
                            let status = Command::new("ffmpeg")
                                .args(["-y", "-i", &dest.to_string_lossy(), "-vn", "-ab", "192k", &mp3_path.to_string_lossy()])
                                .status()
                                .await;
                            if status.map(|s| s.success()).unwrap_or(false) {
                                let _ = std::fs::remove_file(&dest);
                                final_path = mp3_path;
                            }
                        }
                        let final_str = final_path.to_string_lossy().to_string();
                        let _ = DownloadsRepo::record(
                            &st.pool,
                            &item.platform,
                            &item.author_handle,
                            dl_url,
                            &item.title,
                            &final_str,
                            bytes.len() as i64,
                            "completed",
                        )
                        .await;
                        saved.push(final_str);
                    }
                }
            }

            if let Some(j) = st.download_jobs.write().get_mut(&jid) {
                j.completed = idx + 1;
                j.progress = ((idx + 1) as f64 / total.max(1) as f64) * 100.0;
                j.current_file = fname;
                j.saved_files = saved.clone();
            }
        }

        if let Some(j) = st.download_jobs.write().get_mut(&jid) {
            transition_status(&format!("unified:{jid}"), &mut j.status, FsmStatus::Idle, "Unified download finished");
            j.progress = 100.0;
            j.message = format!("Saved {} file(s)", saved.len());
        }
    });

    Ok(Json(serde_json::json!({ "success": true, "job_id": job_id })))
}

async fn download_zip(
    State(state): State<AppState>,
    Json(req): Json<UnifiedDownloadRequest>,
) -> AppResult<Response> {
    let mut entries = Vec::new();
    let mut used = HashSet::new();
    for (idx, item) in req.items.iter().enumerate() {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let mut r = state.http.get(dl_url);
        if item.platform == "pixiv" {
            r = r.header("Referer", "https://www.pixiv.net/");
        }
        if let Ok(resp) = r.send().await {
            if let Ok(bytes) = resp.bytes().await {
                let mut fname = sanitize_filename(&item.filename);
                while !used.insert(fname.clone()) {
                    fname = format!("{idx}_{fname}");
                }
                entries.push((fname, bytes.to_vec()));
            }
        }
    }
    let zip_bytes = build_zip_bytes(entries).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"tools_suite_media.zip\"")
        .body(Body::from(zip_bytes))
        .unwrap())
}

async fn get_progress(State(state): State<AppState>) -> Json<serde_json::Value> {
    let jobs: Vec<_> = state.download_jobs.read().values().cloned().collect();
    Json(serde_json::json!({ "jobs": jobs }))
}

async fn cancel_job(State(state): State<AppState>, Path(job_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(j) = state.download_jobs.read().get(&job_id) {
        j.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}

async fn clear_jobs(State(state): State<AppState>) -> Json<serde_json::Value> {
    state.download_jobs.write().clear();
    Json(serde_json::json!({ "success": true }))
}

async fn get_history(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows = DownloadsRepo::list_recent(&state.pool, 100).await?;
    Ok(Json(serde_json::json!({ "items": rows })))
}
