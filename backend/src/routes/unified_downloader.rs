use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{DownloadsRepo, SettingsRepo};
use crate::routes::{furaffinity, inkbunny, pixiv, tiktok_downloader, x_downloader};
use crate::services::unified_downloader_service::{
    detect_platform, fetch_platform_media_bytes, inspect_youtube_or_generic, resolve_item_rel_folder,
    run_unified_download_job, sanitize_artist_name, UnifiedMediaItem,
};
use crate::services::{build_zip_bytes, sanitize_filename};
use crate::state::{AppState, DownloadJob};
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
pub struct InspectRequest {
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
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

async fn inspect_unified(
    State(state): State<AppState>,
    Json(req): Json<InspectRequest>,
) -> Json<serde_json::Value> {
    let mut chunks = Vec::new();
    for raw in req.url.iter().chain(req.urls.iter().flatten()) {
        for part in raw.split_whitespace() {
            let trimmed = part.trim().trim_matches(|c| matches!(c, '<' | '>' | '"' | '\''));
            if !trimmed.is_empty() {
                chunks.push(trimmed.to_string());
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
    tracing::info!(total_urls, total_media = all_items.len(), failed = failed_count, "Unified inspect completed");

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
        if order.len() > 50 { order.truncate(50); }
    }

    tracing::info!(
        job_id = %job_id,
        total,
        folder_mode = %req.folder_mode,
        include_at_symbol = req.include_at_symbol,
        target_dir = %base_dir.display(),
        "Unified download started"
    );

    tokio::spawn(run_unified_download_job(
        state.clone(),
        job_id.clone(),
        req.items,
        base_dir.clone(),
        req.folder_mode,
        req.include_at_symbol,
        cancel,
    ));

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

        if let Some(bytes) = fetch_platform_media_bytes(&state, item, dl_url).await {
            let clean_fname = sanitize_filename(&item.filename);
            let mut zip_path = if rel_str.is_empty() { clean_fname } else { format!("{rel_str}/{clean_fname}") };
            while !used.insert(zip_path.clone()) {
                zip_path = format!("{idx}_{zip_path}");
            }
            entries.push((zip_path, bytes));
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
    let jobs: Vec<DownloadJob> = order.iter().filter_map(|id| map.get(id).cloned()).collect();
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

async fn clear_jobs(State(state): State<AppState>, Query(q): Query<ClearJobsQuery>) -> Json<serde_json::Value> {
    let mut map = state.download_jobs.write();
    let mut order = state.download_job_order.write();
    if let Some(target_id) = q.job_id {
        if map.get(&target_id).is_some_and(|j| j.status != FsmStatus::Active) {
            map.remove(&target_id);
            order.retain(|id| id != &target_id);
        }
    } else {
        let keep: HashSet<String> = map.iter().filter(|(_, j)| j.status == FsmStatus::Active).map(|(id, _)| id.clone()).collect();
        map.retain(|id, _| keep.contains(id));
        order.retain(|id| keep.contains(id));
    }
    Json(serde_json::json!({ "success": true }))
}

async fn get_history(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows = DownloadsRepo::list_recent(&state.pool, 100).await?;
    Ok(Json(serde_json::json!({ "items": rows })))
}
