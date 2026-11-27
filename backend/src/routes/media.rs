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
    if [".mp4", ".webm", ".mkv", ".mov", ".avi", ".m4v", ".flv", ".wmv", ".ogv", ".3gp", ".m3u8"]
        .iter()
        .any(|ext| low.contains(ext))
    {
        "video".to_string()
    } else if [".mp3", ".wav", ".ogg", ".flac"].iter().any(|ext| low.contains(ext)) {
        "audio".to_string()
    } else {
        "image".to_string()
    }
}

fn filename_from_url(url: &str, idx: usize) -> String {
    if url.starts_with("data:image/") {
        let ext = url
            .split(';')
            .next()
            .and_then(|s| s.split('/').nth(1))
            .map(|e| e.replace("+xml", ""))
            .filter(|e| !e.is_empty() && e.len() <= 5)
            .unwrap_or_else(|| "png".to_string());
        return format!("embedded_{idx}.{ext}");
    }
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

fn push_candidate(
    raw: &str,
    base_url: &str,
    include_data_uri: bool,
    source: &str,
    force_check_ext: bool,
    seen: &mut HashSet<String>,
    items: &mut Vec<MediaItemModel>,
) {
    let Some(resolved) = resolve_url(base_url, raw) else {
        return;
    };
    if resolved.starts_with("data:") {
        if !include_data_uri || !resolved.starts_with("data:image/") {
            return;
        }
    } else if force_check_ext {
        let low = resolved.to_lowercase();
        let is_media = [
            ".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".svg", ".bmp", ".ico", ".tiff",
            ".heic", ".mp4", ".webm", ".mkv", ".mov", ".avi", ".m4v", ".m3u8", ".mp3", ".wav",
        ]
        .iter()
        .any(|ext| low.contains(ext));
        if !is_media {
            return;
        }
    }
    if seen.insert(resolved.clone()) {
        let idx = items.len() + 1;
        items.push(MediaItemModel {
            id: Some(format!("media_{idx}")),
            r#type: guess_media_type(&resolved),
            filename: Some(filename_from_url(&resolved, idx)),
            source: Some(source.to_string()),
            url: resolved,
        });
    }
}

async fn fetch_url_bytes(state: &AppState, url: &str) -> Option<Vec<u8>> {
    if let Some(rest) = url.strip_prefix("data:") {
        if let Some((_, encoded)) = rest.split_once(',') {
            return crate::services::base64_decode(encoded.trim()).ok();
        }
        return None;
    }
    let mut req = state.http.get(url);
    if let Ok(parsed) = reqwest::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            req = req.header("Referer", format!("{}://{}/", parsed.scheme(), host));
        }
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.bytes().await.ok().map(|b| b.to_vec())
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
        (req.html.unwrap_or_default(), req.base_url.unwrap_or_default().trim().to_string())
    };

    if html_content.trim().is_empty() {
        return Json(serde_json::json!({ "success": false, "error": "No HTML content provided" }));
    }

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    let attr_re = Regex::new(
        r#"(?i)(?:src|data-src|data-original|data-lazy-src|data-url|data-full-url|data-zoom-image|poster|content)\s*=\s*["']([^"']+)["']"#
    ).unwrap();
    for cap in attr_re.captures_iter(&html_content) {
        if let Some(m) = cap.get(1) {
            push_candidate(m.as_str(), &base_url, req.include_data_uri, "dom", true, &mut seen, &mut items);
        }
    }

    let srcset_re = Regex::new(r#"(?i)srcset\s*=\s*["']([^"']+)["']"#).unwrap();
    for cap in srcset_re.captures_iter(&html_content) {
        if let Some(m) = cap.get(1) {
            for entry in m.as_str().split(',') {
                if let Some(u) = entry.split_whitespace().next() {
                    push_candidate(u, &base_url, req.include_data_uri, "srcset", false, &mut seen, &mut items);
                }
            }
        }
    }

    if req.include_backgrounds {
        let bg_re = Regex::new(r#"(?i)url\(\s*['"]?([^'")]+)['"]?\s*\)"#).unwrap();
        for cap in bg_re.captures_iter(&html_content) {
            if let Some(m) = cap.get(1) {
                push_candidate(m.as_str(), &base_url, req.include_data_uri, "css", false, &mut seen, &mut items);
            }
        }
    }

    if req.deep_regex {
        let url_re = Regex::new(
            r#"(?i)https?://[^\s"'<>\\()]+?\.(?:jpg|jpeg|png|webp|gif|svg|avif|bmp|mp4|webm|mkv|mov|m4v|m3u8|mp3)(?:[?#][^\s"'<>\\()]*)?"#
        ).unwrap();
        for m in url_re.find_iter(&html_content) {
            let u = m.as_str().trim_end_matches(|c| matches!(c, '\\' | '.' | ',' | ';' | ':' | ')'));
            push_candidate(u, &base_url, req.include_data_uri, "regex", false, &mut seen, &mut items);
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
        if let Some(bytes) = fetch_url_bytes(&state, &item.url).await {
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

    let dir_str = dir.to_string_lossy().to_string();
    Ok(Json(serde_json::json!({
        "success": true,
        "saved": saved,
        "saved_count": saved,
        "failed": failed,
        "dir": dir_str,
        "target_folder": dir_str,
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
        if let Some(bytes) = fetch_url_bytes(&state, &item.url).await {
            let mut fname = item
                .filename
                .as_deref()
                .map(sanitize_filename)
                .unwrap_or_else(|| filename_from_url(&item.url, idx + 1));
            while !used.insert(fname.clone()) {
                fname = format!("{idx}_{fname}");
            }
            entries.push((fname, bytes));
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
    if let Some(rest) = q.url.strip_prefix("data:") {
        if let Some((meta, encoded)) = rest.split_once(',') {
            let ct = meta.split(';').next().unwrap_or("image/png");
            if let Ok(bytes) = crate::services::base64_decode(encoded.trim()) {
                return Ok(Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, ct)
                    .body(Body::from(bytes))
                    .unwrap());
            }
        }
        return Err(AppError::BadRequest("Invalid data URI".to_string()));
    }

    let mut req = state.http.get(&q.url);
    if let Ok(parsed) = reqwest::Url::parse(&q.url) {
        if let Some(host) = parsed.host_str() {
            req = req.header("Referer", format!("{}://{}/", parsed.scheme(), host));
        }
    }
    let resp = req.send().await.map_err(|e| AppError::Upstream(e.to_string()))?;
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
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Body::from(bytes))
        .unwrap())
}
