use crate::error::{AppError, AppResult};
use crate::repositories::{DownloadsRepo, SettingsRepo};
use crate::services::{build_zip_bytes, find_binary, sanitize_filename, unique_file_path};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use regex::Regex;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Deserialize)]
pub struct InspectRequest {
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadItemRequest {
    pub post_id: Option<String>,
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
    #[serde(default = "def_smart")]
    pub folder_mode: String,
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
        "status": "ok",
        "ready": true,
        "engine": "TikWM Engine Active",
        "ffmpeg_available": find_binary("ffmpeg").is_some(),
    }))
}

async fn resolve_canonical_tiktok_url(state: &AppState, input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.len() >= 15 && trimmed.len() <= 22 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        return format!("https://www.tiktok.com/@user/video/{trimmed}");
    }
    let low = trimmed.to_lowercase();
    if low.contains("vt.tiktok.com") || low.contains("vm.tiktok.com") || low.contains("tiktok.com/t/") {
        if let Ok(resp) = state
            .http
            .head(trimmed)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
        {
            let resolved = resp.url().to_string();
            if resolved != trimmed {
                return resolved;
            }
        }
    }
    trimmed.to_string()
}

pub async fn inspect_tiktok_url(state: &AppState, url: &str) -> Result<serde_json::Value, String> {
    let canonical = resolve_canonical_tiktok_url(state, url).await;
    let api_url = format!("https://www.tikwm.com/api/?url={}", urlencoding::encode(&canonical));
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
    let cover = data["origin_cover"].as_str().or_else(|| data["cover"].as_str()).unwrap_or("");
    let enc_cover = urlencoding::encode(cover);
    let mut media = Vec::new();

    if let Some(images) = data["images"].as_array().filter(|a| !a.is_empty()) {
        let total = images.len();
        for (idx, img) in images.iter().enumerate() {
            if let Some(u) = img.as_str() {
                media.push(serde_json::json!({
                    "id": format!("tt_{post_id}_slide_{}", idx + 1),
                    "platform": "tiktok",
                    "post_id": post_id,
                    "author_name": author_name,
                    "author_handle": author_handle,
                    "title": title,
                    "type": "photo",
                    "url": u,
                    "preview_url": format!("/api/tiktok/proxy?url={}", urlencoding::encode(u)),
                    "filename": format!("{author_handle}_{post_id}_slide_{:02}.jpeg", idx + 1),
                    "total_media_in_post": total,
                    "variants": [{ "quality": "Original", "url": u }],
                }));
            }
        }
    } else if let Some(play) = data["hdplay"].as_str().or_else(|| data["play"].as_str()) {
        let mut variants = Vec::new();
        if let Some(hd) = data["hdplay"].as_str().filter(|s| !s.is_empty()) {
            variants.push(serde_json::json!({ "id": "hd", "quality": "HD Clean (No Watermark)", "url": hd }));
        }
        if let Some(nowm) = data["play"].as_str().filter(|s| !s.is_empty()) {
            variants.push(serde_json::json!({ "id": "nowm", "quality": "Standard (No Watermark)", "url": nowm }));
        }
        if let Some(wm) = data["wmplay"].as_str().filter(|s| !s.is_empty()) {
            variants.push(serde_json::json!({ "id": "wm", "quality": "Watermarked Video", "url": wm }));
        }
        media.push(serde_json::json!({
            "id": format!("tt_{post_id}_video"),
            "platform": "tiktok",
            "post_id": post_id,
            "author_name": author_name,
            "author_handle": author_handle,
            "title": title,
            "type": "video",
            "url": play,
            "preview_url": if cover.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/tiktok/proxy?url={enc_cover}")) },
            "filename": format!("{author_handle}_{post_id}_nowm.mp4"),
            "duration": data["duration"],
            "total_media_in_post": 1,
            "variants": variants,
        }));
    }

    Ok(serde_json::json!({
        "post_id": post_id,
        "url": canonical,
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
        for part in u.split_whitespace() {
            let trimmed = part.trim().trim_end_matches(|c| matches!(c, '.' | ',' | ';' | '!' | '?' | ':'));
            if !trimmed.is_empty() { urls.push(trimmed.to_string()); }
        }
    }
    let id_re = Regex::new(r"\b(\d{15,22})\b").unwrap();
    if urls.is_empty() {
        return Json(serde_json::json!({ "success": false, "posts": [], "total_media": 0, "error": "No valid TikTok URLs or IDs found." }));
    }
    let _ = id_re;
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
        _ => SettingsRepo::get_download_dir(&state.pool).await.0.join("tiktok"),
    };
    let mut post_counts = HashMap::new();
    for it in &req.items {
        if let Some(pid) = &it.post_id {
            *post_counts.entry(pid.clone()).or_insert(0usize) += 1;
        }
    }
    let mut saved = Vec::new();
    for item in &req.items {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let author = sanitize_filename(item.author_handle.as_deref().unwrap_or("tiktok_user").trim_start_matches('@'));
        let pid = item.post_id.as_deref().unwrap_or("");
        let dir = match req.folder_mode.as_str() {
            "flat" => base_dir.clone(),
            "author_video" if !pid.is_empty() => base_dir.join(&author).join(sanitize_filename(pid)),
            "smart" if !pid.is_empty() && post_counts.get(pid).copied().unwrap_or(0) > 1 => base_dir.join(&author).join(sanitize_filename(pid)),
            _ => base_dir.join(&author),
        };
        std::fs::create_dir_all(&dir)?;
        let fname = sanitize_filename(&item.filename);
        let dest = unique_file_path(&dir, &fname);
        if let Ok(resp) = state.http.get(dl_url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if tokio::fs::write(&dest, &bytes).await.is_ok() {
                        let dest_str = dest.to_string_lossy().to_string();
                        let _ = DownloadsRepo::record(&state.pool, "tiktok", &author, dl_url, &fname, &dest_str, bytes.len() as i64, "completed").await;
                        saved.push(dest_str);
                    }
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
    let mut post_counts = HashMap::new();
    for it in &req.items {
        if let Some(pid) = &it.post_id {
            *post_counts.entry(pid.clone()).or_insert(0usize) += 1;
        }
    }
    let mut entries = Vec::new();
    let mut used = HashSet::new();
    for (idx, item) in req.items.iter().enumerate() {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let author = sanitize_filename(item.author_handle.as_deref().unwrap_or("tiktok_user").trim_start_matches('@'));
        let pid = item.post_id.as_deref().unwrap_or("");
        let prefix = match req.folder_mode.as_str() {
            "flat" => "tiktok".to_string(),
            "author_video" if !pid.is_empty() => format!("tiktok/{author}/{}", sanitize_filename(pid)),
            "smart" if !pid.is_empty() && post_counts.get(pid).copied().unwrap_or(0) > 1 => format!("tiktok/{author}/{}", sanitize_filename(pid)),
            _ => format!("tiktok/{author}"),
        };
        if let Ok(resp) = state.http.get(dl_url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    let clean_name = sanitize_filename(&item.filename);
                    let mut fname = format!("{prefix}/{clean_name}");
                    while !used.insert(fname.clone()) {
                        fname = format!("{prefix}/{idx}_{clean_name}");
                    }
                    entries.push((fname, bytes.to_vec()));
                }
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

async fn proxy_tiktok(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
    req_headers: HeaderMap,
) -> AppResult<Response> {
    let mut req = state.http.get(&q.url).header("Referer", "https://www.tiktok.com/");
    if let Some(range) = req_headers.get(header::RANGE) {
        req = req.header(header::RANGE, range);
    }
    let resp = req.send().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut builder = Response::builder()
        .status(status)
        .header("Access-Control-Allow-Origin", "*")
        .header("Accept-Ranges", "bytes");
    for h in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE] {
        if let Some(val) = resp.headers().get(&h) {
            builder = builder.header(&h, val);
        }
    }
    let bytes = resp.bytes().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    Ok(builder.body(Body::from(bytes)).unwrap())
}
