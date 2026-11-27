use crate::error::{AppError, AppResult};
use crate::repositories::SettingsRepo;
use crate::services::{build_zip_bytes, sanitize_filename, unique_file_path};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
pub struct ExtractRequest {
    #[serde(default = "def_mode")]
    pub mode: String,
    pub url: Option<String>,
    pub html: Option<String>,
    pub base_url: Option<String>,
    #[serde(default = "def_true")]
    pub deep_regex: bool,
    #[serde(default = "def_true")]
    pub include_backgrounds: bool,
    #[serde(default)]
    pub include_data_uri: bool,
}

fn def_mode() -> String { "url".to_string() }
fn def_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItemModel {
    pub id: Option<String>,
    pub url: String,
    #[serde(default = "def_img")]
    pub r#type: String,
    pub filename: Option<String>,
    pub source: Option<String>,
}

fn def_img() -> String { "image".to_string() }

#[derive(Debug, Deserialize)]
pub struct BatchMediaRequest {
    pub items: Vec<MediaItemModel>,
    pub custom_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/media/extract", post(extract_media))
        .route("/api/media/save-local", post(save_local))
        .route("/api/media/download-zip", post(download_zip))
        .route("/api/media/proxy", get(proxy_media))
}

fn resolve_url(base: &str, raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("javascript:") {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("data:") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("//") {
        return Some(format!("https:{trimmed}"));
    }
    if let Ok(base_parsed) = reqwest::Url::parse(base) {
        if let Ok(joined) = base_parsed.join(trimmed) {
            return Some(joined.to_string());
        }
    }
    None
}

fn guess_media_type(url: &str) -> String {
    let low = url.to_lowercase();
    if low.contains(".mp4") || low.contains(".webm") || low.contains(".mov") || low.contains(".m3u8") {
        "video".to_string()
    } else if low.contains(".mp3") || low.contains(".wav") || low.contains(".ogg") || low.contains(".flac") {
        "audio".to_string()
    } else {
        "image".to_string()
    }
}

fn filename_from_url(url: &str, idx: usize) -> String {
    if let Ok(parsed) = reqwest::Url::parse(url) {
        if let Some(seg) = parsed.path_segments().and_then(|s| s.last()) {
            let clean = sanitize_filename(seg.split('?').next().unwrap_or(seg));
            if !clean.is_empty() && clean != "untitled" {
                return clean;
            }
        }
    }
    format!("media_{idx}.jpg")
}

async fn extract_media(
    State(state): State<AppState>,
    Json(req): Json<ExtractRequest>,
) -> Json<serde_json::Value> {
    let (html_content, base_url) = if req.mode == "url" {
        let mut target = req.url.unwrap_or_default().trim().to_string();
        if target.is_empty() {
            return Json(serde_json::json!({ "success": false, "error": "URL is required" }));
        }
        if !target.starts_with("http://") && !target.starts_with("https://") {
            target = format!("https://{target}");
        }
        match state.http.get(&target).send().await {
            Ok(resp) => match resp.text().await {
                Ok(txt) => (txt, target),
                Err(e) => {
                    return Json(serde_json::json!({ "success": false, "error": format!("Failed to read response: {e}") }));
                }
            },
            Err(e) => {
                return Json(serde_json::json!({ "success": false, "error": format!("Failed to fetch webpage: {e}") }));
            }
        }
    } else {
        (req.html.unwrap_or_default(), req.base_url.unwrap_or_default())
    };

    if html_content.trim().is_empty() {
        return Json(serde_json::json!({ "success": false, "error": "No HTML content provided" }));
    }

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    let attr_re = Regex::new(r#"(?i)(?:src|data-src|data-original|poster|content)\s*=\s*["']([^"']+)["']"#).unwrap();
    for cap in attr_re.captures_iter(&html_content) {
        if let Some(m) = cap.get(1) {
            if let Some(resolved) = resolve_url(&base_url, m.as_str()) {
                if resolved.starts_with("data:") && !req.include_data_uri {
                    continue;
                }
                let low = resolved.to_lowercase();
                let is_media = [".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".svg", ".mp4", ".webm", ".mov", ".mp3"]
                    .iter()
                    .any(|ext| low.contains(ext));
                if is_media && seen.insert(resolved.clone()) {
                    let idx = items.len() + 1;
                    items.push(MediaItemModel {
                        id: Some(format!("media_{idx}")),
                        r#type: guess_media_type(&resolved),
                        filename: Some(filename_from_url(&resolved, idx)),
                        source: Some("html".to_string()),
                        url: resolved,
                    });
                }
            }
        }
    }

    if req.include_backgrounds {
        let bg_re = Regex::new(r#"(?i)url\(\s*['"]?([^'")]+)['"]?\s*\)"#).unwrap();
        for cap in bg_re.captures_iter(&html_content) {
            if let Some(m) = cap.get(1) {
                if let Some(resolved) = resolve_url(&base_url, m.as_str()) {
                    if seen.insert(resolved.clone()) {
                        let idx = items.len() + 1;
                        items.push(MediaItemModel {
                            id: Some(format!("media_{idx}")),
                            r#type: guess_media_type(&resolved),
                            filename: Some(filename_from_url(&resolved, idx)),
                            source: Some("css".to_string()),
                            url: resolved,
                        });
                    }
                }
            }
        }
    }

    if req.deep_regex {
        let url_re = Regex::new(r#"https?://[^\s"'<>\\]+\.(?:jpg|jpeg|png|webp|gif|mp4|webm|mov|mp3)(?:\?[^\s"'<>\\]*)?"#).unwrap();
        for m in url_re.find_iter(&html_content) {
            let u = m.as_str().to_string();
            if seen.insert(u.clone()) {
                let idx = items.len() + 1;
                items.push(MediaItemModel {
                    id: Some(format!("media_{idx}")),
                    r#type: guess_media_type(&u),
                    filename: Some(filename_from_url(&u, idx)),
                    source: Some("regex".to_string()),
                    url: u,
                });
            }
        }
    }

    let total = items.len();
    Json(serde_json::json!({
        "success": true,
        "items": items,
        "total": total,
    }))
}

async fn save_local(
    State(state): State<AppState>,
    Json(req): Json<BatchMediaRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.items.is_empty() {
        return Ok(Json(serde_json::json!({ "success": false, "error": "No items provided" })));
    }
    let dir = match req.custom_dir {
        Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d.trim()),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0.join("MediaExtractor"),
    };
    std::fs::create_dir_all(&dir)?;

    let mut saved = 0usize;
    let mut failed = 0usize;
    for (idx, item) in req.items.iter().enumerate() {
        match state.http.get(&item.url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    let fname = item
                        .filename
                        .as_deref()
                        .map(sanitize_filename)
                        .unwrap_or_else(|| filename_from_url(&item.url, idx + 1));
                    let path = unique_file_path(&dir, &fname);
                    if tokio::fs::write(&path, &bytes).await.is_ok() {
                        saved += 1;
                        continue;
                    }
                }
                failed += 1;
            }
            _ => failed += 1,
        }
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "saved": saved,
        "failed": failed,
        "dir": dir.to_string_lossy().to_string(),
    })))
}

async fn download_zip(
    State(state): State<AppState>,
    Json(req): Json<BatchMediaRequest>,
) -> AppResult<Response> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("No items provided".to_string()));
    }
    let mut entries = Vec::new();
    let mut used = HashSet::new();

    for (idx, item) in req.items.iter().enumerate() {
        if let Ok(resp) = state.http.get(&item.url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    let mut fname = item
                        .filename
                        .as_deref()
                        .map(sanitize_filename)
                        .unwrap_or_else(|| filename_from_url(&item.url, idx + 1));
                    while !used.insert(fname.clone()) {
                        fname = format!("{idx}_{fname}");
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
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"extracted_media.zip\"")
        .body(Body::from(zip_bytes))
        .unwrap())
}

async fn proxy_media(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let resp = state
        .http
        .get(&q.url)
        .send()
        .await
        .map_err(|e| AppError::Upstream(e.to_string()))?;
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = resp.bytes().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ct)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(bytes))
        .unwrap())
}
