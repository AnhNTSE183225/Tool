use crate::error::{AppError, AppResult};
use crate::repositories::{DownloadsRepo, SettingsRepo};
use crate::services::{build_zip_bytes, find_binary, sanitize_filename, unique_file_path};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
pub struct InspectRequest {
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadItemRequest {
    pub author_handle: Option<String>,
    pub url: String,
    pub filename: String,
    pub selected_variant_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadLocalRequest {
    pub items: Vec<DownloadItemRequest>,
    pub custom_dir: Option<String>,
    #[serde(default = "def_smart")]
    pub folder_mode: String,
}

#[derive(Debug, Deserialize)]
pub struct DownloadZipRequest {
    pub items: Vec<DownloadItemRequest>,
}

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

fn def_smart() -> String { "smart".to_string() }

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/tiktok/status", get(tiktok_status))
        .route("/api/tiktok/inspect", post(inspect_tiktok))
        .route("/api/tiktok/download-progress", get(download_progress))
        .route("/api/tiktok/download-local", post(download_local))
        .route("/api/tiktok/download-zip", post(download_zip))
        .route("/api/tiktok/proxy", get(proxy_tiktok))
}

async fn tiktok_status() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ready": true,
        "ffmpeg_available": find_binary("ffmpeg").is_some(),
    }))
}

pub async fn inspect_tiktok_url(state: &AppState, url: &str) -> Result<serde_json::Value, String> {
    let api_url = format!("https://www.tikwm.com/api/?url={}", urlencoding::encode(url));
    let resp = state.http.get(&api_url).send().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if json["code"].as_i64().unwrap_or(-1) != 0 {
        return Err(json["msg"].as_str().unwrap_or("TikTok inspection failed").to_string());
    }
    let data = &json["data"];
    let post_id = data["id"].as_str().unwrap_or("tiktok");
    let author_name = data["author"]["nickname"].as_str().unwrap_or("TikTok Creator");
    let author_handle = data["author"]["unique_id"].as_str().unwrap_or("tiktok_user");
    let title = data["title"].as_str().unwrap_or("TikTok Post");
    let cover = data["cover"].as_str().unwrap_or("");
    let enc_cover = urlencoding::encode(cover);
    let mut media = Vec::new();

    if let Some(images) = data["images"].as_array() {
        let total = images.len();
        for (idx, img) in images.iter().enumerate() {
            if let Some(u) = img.as_str() {
                let enc = urlencoding::encode(u);
                media.push(serde_json::json!({
                    "id": format!("tt_{post_id}_{idx}"),
                    "platform": "tiktok",
                    "post_id": post_id,
                    "author_name": author_name,
                    "author_handle": author_handle,
                    "title": title,
                    "type": "photo",
                    "url": u,
                    "preview_url": format!("/api/tiktok/proxy?url={enc}"),
                    "filename": format!("{author_handle}_{post_id}_{}.jpg", idx + 1),
                    "total_media_in_post": total,
                    "variants": [],
                }));
            }
        }
    } else if let Some(play) = data["play"].as_str() {
        media.push(serde_json::json!({
            "id": format!("tt_{post_id}_0"),
            "platform": "tiktok",
            "post_id": post_id,
            "author_name": author_name,
            "author_handle": author_handle,
            "title": title,
            "type": "video",
            "url": play,
            "preview_url": if cover.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/tiktok/proxy?url={enc_cover}")) },
            "filename": format!("{author_handle}_{post_id}.mp4"),
            "total_media_in_post": 1,
            "variants": [
                { "quality": "No Watermark (HD)", "url": data["hdplay"].as_str().unwrap_or(play) },
                { "quality": "Standard", "url": play }
            ],
        }));
    }

    Ok(serde_json::json!({
        "post_id": post_id,
        "url": url,
        "author_name": author_name,
        "author_handle": author_handle,
        "title": title,
        "media": media,
    }))
}

async fn inspect_tiktok(
    State(state): State<AppState>,
    Json(req): Json<InspectRequest>,
) -> Json<serde_json::Value> {
    let mut urls = req.urls.unwrap_or_default();
    if let Some(u) = req.url {
        if !u.trim().is_empty() {
            urls.push(u);
        }
    }
    let mut posts = Vec::new();
    let mut total_media = 0usize;
    let mut failed_count = 0usize;

    for u in &urls {
        match inspect_tiktok_url(&state, u.trim()).await {
            Ok(p) => {
                total_media += p["media"].as_array().map(|a| a.len()).unwrap_or(0);
                posts.push(p);
            }
            Err(_) => failed_count += 1,
        }
    }

    Json(serde_json::json!({
        "success": !posts.is_empty(),
        "posts": posts,
        "total_media": total_media,
        "total_requested": urls.len(),
        "failed_count": failed_count,
    }))
}

async fn download_progress(State(state): State<AppState>) -> Json<serde_json::Value> {
    if let Some(job) = state.download_jobs.read().get("tiktok") {
        Json(serde_json::to_value(job).unwrap_or_default())
    } else {
        Json(serde_json::json!({ "status": "idle", "progress": 0, "total": 0, "completed": 0 }))
    }
}

async fn download_local(
    State(state): State<AppState>,
    Json(req): Json<DownloadLocalRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let base_dir = match req.custom_dir {
        Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d.trim()),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0,
    };

    let mut saved = Vec::new();
    for item in &req.items {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let author = sanitize_filename(item.author_handle.as_deref().unwrap_or("tiktok"));
        let dir = if req.folder_mode == "flat" { base_dir.clone() } else { base_dir.join(&author) };
        std::fs::create_dir_all(&dir)?;
        let fname = sanitize_filename(&item.filename);
        let dest = unique_file_path(&dir, &fname);

        if let Ok(resp) = state.http.get(dl_url).send().await {
            if let Ok(bytes) = resp.bytes().await {
                if tokio::fs::write(&dest, &bytes).await.is_ok() {
                    let dest_str = dest.to_string_lossy().to_string();
                    let _ = DownloadsRepo::record(&state.pool, "tiktok", &author, dl_url, &fname, &dest_str, bytes.len() as i64, "completed").await;
                    saved.push(dest_str);
                }
            }
        }
    }

    Ok(Json(serde_json::json!({ "success": true, "saved": saved.len(), "files": saved })))
}

async fn download_zip(
    State(state): State<AppState>,
    Json(req): Json<DownloadZipRequest>,
) -> AppResult<Response> {
    let mut entries = Vec::new();
    let mut used = HashSet::new();
    for (idx, item) in req.items.iter().enumerate() {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        if let Ok(resp) = state.http.get(dl_url).send().await {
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
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"tiktok_media.zip\"")
        .body(Body::from(zip_bytes))
        .unwrap())
}

async fn proxy_tiktok(State(state): State<AppState>, Query(q): Query<ProxyQuery>) -> AppResult<Response> {
    let resp = state.http.get(&q.url).send().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    let ct = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_string();
    let bytes = resp.bytes().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ct)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(bytes))
        .unwrap())
}
