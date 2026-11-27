use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{CookiesRepo, DownloadsRepo, SettingsRepo};
use crate::routes::{furaffinity, inkbunny, pixiv, tiktok_downloader, x_downloader};
use crate::services::{build_zip_bytes, find_binary, sanitize_filename, unique_file_path};
use crate::state::{AppState, DownloadJob};
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

#[derive(Debug, Deserialize)]
pub struct ClearJobsQuery {
    pub job_id: Option<String>,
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

fn sanitize_artist_name(name: &str) -> String {
    let replaced = name
        .replace('(', "[")
        .replace(')', "]")
        .replace('（', "[")
        .replace('）', "]");
    sanitize_filename(&replaced)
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
    let webpage_url = info["webpage_url"].as_str().unwrap_or(url);
    let desc = info["description"].as_str().unwrap_or("");
    let clean_title = sanitize_filename(title);

    if platform == "youtube" {
        Ok(vec![serde_json::json!({
            "id": format!("youtube_{id}_0"),
            "platform": "youtube",
            "post_id": id,
            "author_name": uploader,
            "author_handle": uploader,
            "title": title.chars().take(120).collect::<String>(),
            "post_folder_name": clean_title,
            "full_text": desc.chars().take(500).collect::<String>(),
            "type": "video",
            "url": webpage_url,
            "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(thumb) },
            "filename": format!("{clean_title}.mp4"),
            "duration": info["duration"],
            "variants": [
                { "quality": "Video (MP4)", "url": "mp4" },
                { "quality": "Audio (MP3)", "url": "mp3" }
            ],
            "selected_variant_url": "mp4",
            "total_media_in_post": 1,
        })])
    } else {
        let dl_url = info["url"].as_str().unwrap_or(webpage_url);
        let ext = info["ext"].as_str().unwrap_or("mp4");
        Ok(vec![serde_json::json!({
            "id": format!("{platform}_{id}"),
            "platform": platform,
            "post_id": id,
            "author_name": uploader,
            "author_handle": uploader,
            "title": title,
            "post_folder_name": clean_title,
            "full_text": desc.chars().take(500).collect::<String>(),
            "type": "video",
            "url": dl_url,
            "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/media/proxy?url={}", urlencoding::encode(thumb))) },
            "filename": format!("{clean_title}.{ext}"),
            "duration": info["duration"],
            "variants": [],
            "total_media_in_post": 1,
        })])
    }
}

async fn inspect_unified(
    State(state): State<AppState>,
    Json(req): Json<InspectRequest>,
) -> Json<serde_json::Value> {
    let mut chunks = Vec::new();
    if let Some(u) = &req.url {
        for part in u.split_whitespace() {
            let trimmed = part.trim().trim_matches(|c| matches!(c, '<' | '>' | '"' | '\''));
            if !trimmed.is_empty() {
                chunks.push(trimmed.to_string());
            }
        }
    }
    if let Some(urls) = &req.urls {
        for u in urls {
            for part in u.split_whitespace() {
                let trimmed = part.trim().trim_matches(|c| matches!(c, '<' | '>' | '"' | '\''));
                if !trimmed.is_empty() {
                    chunks.push(trimmed.to_string());
                }
            }
        }
    }
    if chunks.is_empty() {
        return Json(serde_json::json!({ "success": false, "items": [], "error": "No valid URLs provided." }));
    }

    let mut all_items = Vec::new();
    let mut errors = Vec::new();
    let mut summary = HashMap::from([
        ("x", 0usize),
        ("pixiv", 0usize),
        ("tiktok", 0usize),
        ("inkbunny", 0usize),
        ("furaffinity", 0usize),
        ("youtube", 0usize),
        ("generic", 0usize),
        ("failed", 0usize),
    ]);

    let total_urls = chunks.len();
    for u in chunks {
        let platform = detect_platform(&u);
        let res = match platform {
            "x" => x_downloader::inspect_x_url(&state, &u)
                .await
                .map(|t| t["media"].as_array().cloned().unwrap_or_default()),
            "pixiv" => pixiv::inspect_pixiv_unified(&state, &u).await,
            "tiktok" => tiktok_downloader::inspect_tiktok_url(&state, &u)
                .await
                .map(|p| p["media"].as_array().cloned().unwrap_or_default()),
            "inkbunny" => inkbunny::inspect_inkbunny_url(&state, &u).await,
            "furaffinity" => furaffinity::inspect_fa_url(&state, &u).await,
            _ => inspect_youtube_or_generic(&u, platform).await,
        };

        match res {
            Ok(items) => {
                *summary.entry(platform).or_insert(0) += items.len();
                all_items.extend(items);
            }
            Err(e) => {
                tracing::warn!(url = %u, platform, error = %e, "Unified inspect failed");
                *summary.entry("failed").or_insert(0) += 1;
                errors.push(format!("{u}: {e}"));
            }
        }
    }

    let failed_count = *summary.get("failed").unwrap_or(&0);
    tracing::info!(
        total_urls,
        total_media = all_items.len(),
        failed = failed_count,
        "Unified inspect completed"
    );

    Json(serde_json::json!({
        "success": !all_items.is_empty(),
        "items": all_items,
        "total_media": all_items.len(),
        "total": all_items.len(),
        "summary": summary,
        "errors": errors,
        "error": if all_items.is_empty() { errors.first().cloned() } else { None },
    }))
}

fn resolve_item_rel_folder(
    item: &UnifiedMediaItem,
    folder_mode: &str,
    include_at_symbol: bool,
    post_counts: &HashMap<String, usize>,
) -> std::path::PathBuf {
    let raw_handle = if !item.author_handle.trim().is_empty() {
        item.author_handle.trim()
    } else if !item.author_name.trim().is_empty() {
        item.author_name.trim()
    } else {
        "author"
    }
    .trim_start_matches('@');
    let handle = sanitize_artist_name(raw_handle);
    let author_dir = if include_at_symbol { format!("@{handle}") } else { handle };

    let post_sub = item
        .post_folder_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_filename)
        .unwrap_or_else(|| {
            if item.platform == "pixiv" && !item.title.trim().is_empty() {
                sanitize_filename(&item.title)
            } else {
                sanitize_filename(&item.post_id)
            }
        });

    let is_multi = item.total_media_in_post.unwrap_or(1) > 1
        || post_counts.get(&item.post_id).copied().unwrap_or(0) > 1;

    match folder_mode {
        "flat" => std::path::PathBuf::new(),
        "author" => std::path::PathBuf::from(&author_dir),
        "author_tweet" | "author_post" => std::path::PathBuf::from(&author_dir).join(&post_sub),
        _ => {
            if is_multi {
                std::path::PathBuf::from(&author_dir).join(&post_sub)
            } else {
                std::path::PathBuf::from(&author_dir)
            }
        }
    }
}

async fn download_youtube_item(
    url: &str,
    folder: &std::path::Path,
    clean_fname: &str,
    is_mp3: bool,
) -> Option<std::path::PathBuf> {
    let stem = std::path::Path::new(clean_fname)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let out_tmpl = folder.join(format!("{stem}.%(ext)s"));

    let mut cmd = Command::new("yt-dlp");
    cmd.args(["--no-warnings", "--no-playlist", "-o", &out_tmpl.to_string_lossy()]);
    if is_mp3 {
        cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
    } else {
        cmd.args(["-f", "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b", "--merge-output-format", "mp4"]);
    }
    cmd.arg(url);

    let out = cmd.output().await.ok()?;
    if !out.status.success() {
        tracing::warn!(stderr = %String::from_utf8_lossy(&out.stderr), "yt-dlp failed");
        return None;
    }

    let expected = folder.join(format!("{stem}.{}", if is_mp3 { "mp3" } else { "mp4" }));
    if expected.is_file() {
        return Some(expected);
    }
    None
}

async fn download_local(
    State(state): State<AppState>,
    Json(req): Json<UnifiedDownloadRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("No items selected for download.".to_string()));
    }
    let mut base_dir = match req.custom_dir {
        Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d.trim()),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0,
    };
    if let Some(sf) = req.subfolder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        base_dir = base_dir.join(sanitize_filename(sf));
    }
    std::fs::create_dir_all(&base_dir)?;

    let mut authors = Vec::new();
    for it in &req.items {
        let a = sanitize_artist_name(it.author_handle.trim_start_matches('@'));
        if !a.is_empty() && !authors.contains(&a) {
            authors.push(a);
        }
    }
    let total = req.items.len();
    let label = match authors.len() {
        0 => format!("Batch ({total} files)"),
        1 => format!("{} ({total} file{})", authors[0], if total == 1 { "" } else { "s" }),
        _ => format!("{} +{} more ({total} files)", authors[0], authors.len() - 1),
    };

    let job_id = format!("dl_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = DownloadJob {
            job_id: job_id.clone(),
            status: FsmStatus::Idle,
            progress: 0.0,
            current: 0,
            total,
            success_count: 0,
            failed_count: 0,
            completed: 0,
            current_file: String::new(),
            message: format!("Starting download of {total} item(s)..."),
            saved_path: base_dir.to_string_lossy().to_string(),
            label,
            error: None,
            saved_files: Vec::new(),
            cancel_flag: cancel.clone(),
        };
        transition_status(&format!("unified:{job_id}"), &mut job.status, FsmStatus::Active, "Unified download started");
        state.download_jobs.write().insert(job_id.clone(), job);
        let mut order = state.download_job_order.write();
        order.insert(0, job_id.clone());
        if order.len() > 50 {
            order.truncate(50);
        }
    }

    let st = state.clone();
    let jid = job_id.clone();
    let target_root = base_dir.clone();
    tracing::info!(
        job_id = %job_id,
        total,
        folder_mode = %req.folder_mode,
        include_at_symbol = req.include_at_symbol,
        target_dir = %base_dir.display(),
        "Unified download started"
    );
    tokio::spawn(async move {
        let mut post_counts = HashMap::new();
        for it in &req.items {
            *post_counts.entry(it.post_id.clone()).or_insert(0usize) += 1;
        }

        let mut saved = Vec::new();
        let mut success_count = 0usize;
        let mut failed_count = 0usize;
        let mut cancelled = false;

        for (idx, item) in req.items.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let rel_folder = resolve_item_rel_folder(item, &req.folder_mode, req.include_at_symbol, &post_counts);
            let target_dir = target_root.join(rel_folder);
            let _ = std::fs::create_dir_all(&target_dir);

            let fname = sanitize_filename(&item.filename);
            if let Some(j) = st.download_jobs.write().get_mut(&jid) {
                j.current = idx;
                j.current_file = fname.clone();
                j.message = format!("Downloading {}/{}: {}", idx + 1, total, fname);
                j.saved_path = target_dir.to_string_lossy().to_string();
            }

            let dl_url = if item.platform == "youtube" {
                item.url.as_str()
            } else {
                item.selected_variant_url.as_deref().unwrap_or(&item.url)
            };

            let mut saved_dest: Option<(String, i64)> = None;

            if item.platform == "youtube" {
                let is_mp3 = item.selected_variant_url.as_deref() == Some("mp3")
                    || item.extract_audio
                    || fname.to_lowercase().ends_with(".mp3");
                if let Some(path) = download_youtube_item(dl_url, &target_dir, &fname, is_mp3).await {
                    let sz = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                    saved_dest = Some((path.to_string_lossy().to_string(), sz));
                }
            } else {
                let dest = unique_file_path(&target_dir, &fname);
                let mut req_builder = st.http.get(dl_url);
                if item.platform == "pixiv" {
                    req_builder = req_builder.header("Referer", "https://www.pixiv.net/");
                } else if item.platform == "furaffinity" {
                    req_builder = req_builder.header("Referer", "https://www.furaffinity.net/");
                    if let Ok(Some(ck)) = CookiesRepo::get(&st.pool, "furaffinity").await {
                        req_builder = req_builder.header("Cookie", ck);
                    }
                } else if item.platform == "inkbunny" {
                    req_builder = req_builder.header("Referer", "https://inkbunny.net/");
                    if let Ok(Some(ck)) = CookiesRepo::get(&st.pool, "inkbunny").await {
                        req_builder = req_builder.header("Cookie", ck);
                    }
                }

                if let Ok(resp) = req_builder.send().await {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes().await {
                            if tokio::fs::write(&dest, &bytes).await.is_ok() {
                                let mut final_path = dest.clone();
                                if item.extract_audio && find_binary("ffmpeg").is_some() {
                                    let mp3_path = dest.with_extension("mp3");
                                    let status = Command::new("ffmpeg")
                                        .args(["-y", "-i", &dest.to_string_lossy(), "-vn", "-ab", "320k", &mp3_path.to_string_lossy()])
                                        .status()
                                        .await;
                                    if status.map(|s| s.success()).unwrap_or(false) {
                                        let _ = std::fs::remove_file(&dest);
                                        final_path = mp3_path;
                                    }
                                }
                                let sz = std::fs::metadata(&final_path).map(|m| m.len() as i64).unwrap_or(bytes.len() as i64);
                                saved_dest = Some((final_path.to_string_lossy().to_string(), sz));
                            }
                        }
                    }
                }
            }

            if let Some((final_str, sz)) = saved_dest {
                success_count += 1;
                let _ = DownloadsRepo::record(
                    &st.pool,
                    &item.platform,
                    &item.author_handle,
                    dl_url,
                    &item.title,
                    &final_str,
                    sz,
                    "completed",
                )
                .await;
                saved.push(final_str);
            } else {
                failed_count += 1;
            }

            if let Some(j) = st.download_jobs.write().get_mut(&jid) {
                j.current = idx + 1;
                j.completed = idx + 1;
                j.success_count = success_count;
                j.failed_count = failed_count;
                j.progress = ((idx + 1) as f64 / total.max(1) as f64) * 100.0;
                j.saved_files = saved.clone();
            }
        }

        if let Some(j) = st.download_jobs.write().get_mut(&jid) {
            let next_status = if cancelled || success_count > 0 || total == 0 {
                FsmStatus::Idle
            } else {
                FsmStatus::Error
            };
            let reason = if cancelled {
                "Cancelled by user"
            } else if next_status == FsmStatus::Idle {
                "Unified download completed"
            } else {
                "All download items failed"
            };
            transition_status(&format!("unified:{jid}"), &mut j.status, next_status, reason);
            j.progress = 100.0;
            j.current_file.clear();
            j.message = if cancelled {
                format!("Cancelled! Saved {success_count}/{total} files.")
            } else {
                format!("Completed! Downloaded {success_count}/{total} file(s).")
            };
            if next_status == FsmStatus::Error {
                j.error = Some(j.message.clone());
            }
            tracing::info!(
                job_id = %jid,
                success_count,
                failed_count,
                cancelled,
                "Unified download finished"
            );
        }
    });

    Ok(Json(serde_json::json!({
        "success": true,
        "job_id": job_id,
        "message": format!("Started download of {total} items in background."),
        "target_dir": base_dir.to_string_lossy().to_string(),
    })))
}

async fn download_zip(
    State(state): State<AppState>,
    Json(req): Json<UnifiedDownloadRequest>,
) -> AppResult<Response> {
    let mut post_counts = HashMap::new();
    for it in &req.items {
        *post_counts.entry(it.post_id.clone()).or_insert(0usize) += 1;
    }

    let mut entries = Vec::new();
    let mut used = HashSet::new();
    for (idx, item) in req.items.iter().enumerate() {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let rel_folder = resolve_item_rel_folder(item, &req.folder_mode, req.include_at_symbol, &post_counts);
        let rel_str = rel_folder.to_string_lossy().replace('\\', "/");

        let mut r = state.http.get(dl_url);
        if item.platform == "pixiv" {
            r = r.header("Referer", "https://www.pixiv.net/");
        } else if item.platform == "inkbunny" {
            r = r.header("Referer", "https://inkbunny.net/");
            if let Ok(Some(ck)) = CookiesRepo::get(&state.pool, "inkbunny").await {
                r = r.header("Cookie", ck);
            }
        } else if item.platform == "furaffinity" {
            r = r.header("Referer", "https://www.furaffinity.net/");
            if let Ok(Some(ck)) = CookiesRepo::get(&state.pool, "furaffinity").await {
                r = r.header("Cookie", ck);
            }
        }

        if let Ok(resp) = r.send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    let clean_fname = sanitize_filename(&item.filename);
                    let mut zip_path = if rel_str.is_empty() {
                        clean_fname
                    } else {
                        format!("{rel_str}/{clean_fname}")
                    };
                    while !used.insert(zip_path.clone()) {
                        zip_path = format!("{idx}_{zip_path}");
                    }
                    entries.push((zip_path, bytes.to_vec()));
                }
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
    let map = state.download_jobs.read();
    let order = state.download_job_order.read();
    let jobs: Vec<DownloadJob> = order
        .iter()
        .filter_map(|id| map.get(id).cloned())
        .collect();

    let active: Vec<&DownloadJob> = jobs.iter().filter(|j| j.status == FsmStatus::Active).collect();
    if !active.is_empty() {
        let total: usize = active.iter().map(|j| j.total).sum();
        let current: usize = active.iter().map(|j| j.current).sum();
        let primary = active[0];
        let msg = if active.len() == 1 {
            primary.message.clone()
        } else {
            format!(
                "{} active downloads ({}/{} files) — {}",
                active.len(),
                current,
                total,
                if primary.current_file.is_empty() { &primary.label } else { &primary.current_file }
            )
        };
        return Json(serde_json::json!({
            "status": FsmStatus::Active,
            "active_count": active.len(),
            "current": current,
            "total": total,
            "current_file": primary.current_file,
            "message": msg,
            "saved_path": primary.saved_path,
            "error": primary.error,
            "jobs": jobs,
        }));
    }

    let latest = jobs.first();
    Json(serde_json::json!({
        "status": latest.map(|j| j.status).unwrap_or(FsmStatus::Idle),
        "active_count": 0,
        "current": latest.map(|j| j.current).unwrap_or(0),
        "total": latest.map(|j| j.total).unwrap_or(0),
        "current_file": "",
        "message": latest.map(|j| j.message.as_str()).unwrap_or(""),
        "saved_path": latest.map(|j| j.saved_path.as_str()).unwrap_or(""),
        "error": latest.and_then(|j| j.error.clone()),
        "jobs": jobs,
    }))
}

async fn cancel_job(State(state): State<AppState>, Path(job_id): Path<String>) -> Json<serde_json::Value> {
    if let Some(j) = state.download_jobs.read().get(&job_id) {
        j.cancel_flag.store(true, Ordering::Relaxed);
        return Json(serde_json::json!({ "success": true }));
    }
    Json(serde_json::json!({ "success": false }))
}

async fn clear_jobs(
    State(state): State<AppState>,
    Query(q): Query<ClearJobsQuery>,
) -> Json<serde_json::Value> {
    let mut map = state.download_jobs.write();
    let mut order = state.download_job_order.write();
    if let Some(target_id) = q.job_id {
        if let Some(j) = map.get(&target_id) {
            if j.status != FsmStatus::Active {
                map.remove(&target_id);
                order.retain(|id| id != &target_id);
            }
        }
    } else {
        let keep: HashSet<String> = map
            .iter()
            .filter(|(_, j)| j.status == FsmStatus::Active)
            .map(|(id, _)| id.clone())
            .collect();
        map.retain(|id, _| keep.contains(id));
        order.retain(|id| keep.contains(id));
    }
    Json(serde_json::json!({ "success": true }))
}

async fn get_history(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows = DownloadsRepo::list_recent(&state.pool, 100).await?;
    Ok(Json(serde_json::json!({ "items": rows })))
}
