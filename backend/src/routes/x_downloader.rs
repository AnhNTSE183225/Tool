use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{CookiesRepo, DownloadsRepo, SettingsRepo};
use crate::services::{build_zip_bytes, find_binary, sanitize_filename, unique_file_path};
use crate::state::{AppState, DownloadJob};
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::process::Command;

#[derive(Debug, Deserialize)]
pub struct InspectRequest {
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadItemRequest {
    pub tweet_id: String,
    pub author_handle: Option<String>,
    pub url: String,
    pub filename: String,
    pub selected_variant_url: Option<String>,
    pub total_media_in_tweet: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadLocalRequest {
    pub items: Vec<DownloadItemRequest>,
    pub custom_dir: Option<String>,
    #[serde(default = "def_smart")]
    pub folder_mode: String,
    #[serde(default)]
    pub include_at_symbol: bool,
}

#[derive(Debug, Deserialize)]
pub struct DownloadZipRequest {
    pub items: Vec<DownloadItemRequest>,
}

#[derive(Debug, Deserialize)]
pub struct CookieRequest {
    pub cookie: String,
}

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

fn def_smart() -> String { "smart".to_string() }

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/x/status", get(x_status))
        .route("/api/x/cookie", post(save_cookie))
        .route("/api/x/clear-cookie", post(clear_cookie))
        .route("/api/x/inspect", post(inspect_x))
        .route("/api/x/download-progress", get(download_progress))
        .route("/api/x/download-local", post(download_local))
        .route("/api/x/download-zip", post(download_zip))
        .route("/api/x/proxy", get(proxy_x))
}

async fn x_status(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let has_cookie = CookiesRepo::get(&state.pool, "x").await?.is_some();
    Ok(Json(serde_json::json!({
        "has_cookie": has_cookie,
        "ffmpeg_available": find_binary("ffmpeg").is_some(),
    })))
}

async fn save_cookie(
    State(state): State<AppState>,
    Json(req): Json<CookieRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.cookie.trim().is_empty() {
        return Err(AppError::BadRequest("Cookie cannot be empty".to_string()));
    }
    CookiesRepo::set(&state.pool, "x", req.cookie.trim(), "valid").await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn clear_cookie(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    CookiesRepo::delete(&state.pool, "x").await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

fn extract_tweet_id(url: &str) -> Option<(String, String)> {
    let re = Regex::new(r"(?:twitter\.com|x\.com)/([^/]+)/status/(\d+)").unwrap();
    if let Some(c) = re.captures(url) {
        return Some((c[1].to_string(), c[2].to_string()));
    }
    let id_re = Regex::new(r"status/(\d+)").unwrap();
    id_re
        .captures(url)
        .map(|c| ("i".to_string(), c[1].to_string()))
}

fn format_x_quality_label(width: Option<u64>, height: Option<u64>, bitrate: Option<u64>, is_gif: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let (Some(w), Some(h)) = (width, height) {
        if w > 0 && h > 0 {
            if h >= 1080 || w >= 1920 {
                parts.push(format!("1080p ({w}x{h})"));
            } else if h >= 720 || w >= 1280 {
                parts.push(format!("720p ({w}x{h})"));
            } else if h >= 480 || w >= 854 {
                parts.push(format!("480p ({w}x{h})"));
            } else if h >= 360 || w >= 640 {
                parts.push(format!("360p ({w}x{h})"));
            } else {
                parts.push(format!("{w}x{h}"));
            }
        }
    }
    if let Some(b) = bitrate.filter(|&b| b > 0) {
        let mbps = b as f64 / 1_000_000.0;
        if mbps >= 1.0 {
            parts.push(format!("{mbps:.1} Mbps"));
        } else {
            parts.push(format!("{} kbps", b / 1000));
        }
    }
    if parts.is_empty() {
        if is_gif { "GIF MP4".to_string() } else { "MP4 Video".to_string() }
    } else {
        parts.join(" - ")
    }
}

fn parse_dimensions_from_url(url: &str) -> (Option<u64>, Option<u64>) {
    let re = Regex::new(r"/(\d{2,4})x(\d{2,4})/").unwrap();
    if let Some(c) = re.captures(url) {
        let w = c[1].parse::<u64>().ok();
        let h = c[2].parse::<u64>().ok();
        return (w, h);
    }
    (None, None)
}

fn build_x_variants(raw_variants: Option<&Vec<serde_json::Value>>, fallback_w: Option<u64>, fallback_h: Option<u64>, is_gif: bool) -> Vec<serde_json::Value> {
    let Some(v_arr) = raw_variants else {
        return Vec::new();
    };
    let mut parsed: Vec<(u64, u64, Option<u64>, Option<u64>, Option<u64>, String)> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    for v in v_arr {
        let Some(vu) = v["url"].as_str().filter(|u| !u.is_empty()) else {
            continue;
        };
        let ct = v["content_type"].as_str().unwrap_or("");
        // Skip HLS (.m3u8) and non-MP4 playlists which lack a fixed bitrate and report 0kbps
        let is_mp4 = if !ct.is_empty() {
            ct.eq_ignore_ascii_case("video/mp4")
        } else {
            !vu.to_lowercase().contains(".m3u8")
        };
        if !is_mp4 || !seen_urls.insert(vu.to_string()) {
            continue;
        }
        let bitrate = v["bitrate"].as_u64().filter(|&b| b > 0);
        let (mut w, mut h) = parse_dimensions_from_url(vu);
        if w.is_none() || h.is_none() {
            w = v["width"].as_u64().or(fallback_w);
            h = v["height"].as_u64().or(fallback_h);
        }
        let area = w.unwrap_or(0) * h.unwrap_or(0);
        parsed.push((bitrate.unwrap_or(0), area, bitrate, w, h, vu.to_string()));
    }

    parsed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let total = parsed.len();

    parsed
        .into_iter()
        .enumerate()
        .map(|(i, (_, _, bitrate, w, h, vu))| {
            let mut label = format_x_quality_label(w, h, bitrate, is_gif);
            if i == 0 && total > 1 {
                label = format!("Best ({label})");
            }
            serde_json::json!({
                "quality": label,
                "url": vu,
                "bitrate": bitrate,
                "width": w,
                "height": h,
            })
        })
        .collect()
}

pub async fn inspect_x_url(state: &AppState, url: &str) -> Result<serde_json::Value, String> {
    let (user, tweet_id) = extract_tweet_id(url)
        .ok_or_else(|| format!("Invalid X/Twitter URL: {url}"))?;

    // Tier 1: FxTwitter public API
    let fx_url = format!("https://api.fxtwitter.com/{user}/status/{tweet_id}");
    if let Ok(resp) = state.http.get(&fx_url).send().await {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(tweet) = json.get("tweet") {
                let author_name = tweet["author"]["name"].as_str().unwrap_or("X User");
                let author_handle = tweet["author"]["screen_name"].as_str().unwrap_or(&user);
                let author_avatar = tweet["author"]["avatar_url"].as_str().unwrap_or("");
                let text = tweet["text"].as_str().unwrap_or("");
                let mention_re = Regex::new(r"@([A-Za-z0-9_]{1,30})").unwrap();
                let mut detected_handles: Vec<String> = Vec::new();
                for cap in mention_re.captures_iter(text) {
                    let h = &cap[1];
                    if !h.eq_ignore_ascii_case(author_handle)
                        && !detected_handles.iter().any(|x| x.eq_ignore_ascii_case(h))
                    {
                        detected_handles.push(h.to_string());
                    }
                }
                let mut media_items = Vec::new();

                if let Some(all_media) = tweet["media"]["all"].as_array() {
                    let total = all_media.len();
                    for (idx, m) in all_media.iter().enumerate() {
                        let m_type = m["type"].as_str().unwrap_or("photo");
                        let m_url = m["url"].as_str().unwrap_or("");
                        let thumb = m["thumbnail_url"].as_str().unwrap_or(m_url);
                        if m_url.is_empty() {
                            continue;
                        }
                        let ext = if m_type == "video" || m_type == "gif" { "mp4" } else { "jpg" };
                        let is_gif = m_type == "gif" || m_type == "animated_gif";
                        let variants = build_x_variants(
                            m["variants"].as_array(),
                            m["width"].as_u64(),
                            m["height"].as_u64(),
                            is_gif,
                        );
                        let best_url = variants
                            .first()
                            .and_then(|v| v["url"].as_str())
                            .unwrap_or(m_url);
                        let enc = urlencoding::encode(thumb);
                        media_items.push(serde_json::json!({
                            "id": format!("x_{tweet_id}_{idx}"),
                            "tweet_id": tweet_id,
                            "platform": "x",
                            "post_id": tweet_id,
                            "author_name": author_name,
                            "author_handle": author_handle,
                            "author_avatar": author_avatar,
                            "title": text.chars().take(120).collect::<String>(),
                            "full_text": text,
                            "detected_handles": detected_handles,
                            "original_author_handle": author_handle,
                            "original_author_name": author_name,
                            "type": if is_gif { "gif" } else { m_type },
                            "url": best_url,
                            "preview_url": format!("/api/x/proxy?url={enc}"),
                            "filename": format!("{author_handle}_{tweet_id}_{}.{ext}", idx + 1),
                            "variants": variants,
                            "total_media_in_tweet": total,
                            "total_media_in_post": total,
                        }));
                    }
                }

                if !media_items.is_empty() {
                    return Ok(serde_json::json!({
                        "tweet_id": tweet_id,
                        "url": url,
                        "author_name": author_name,
                        "author_handle": author_handle,
                        "author_avatar": author_avatar,
                        "text": text,
                        "media": media_items,
                    }));
                }
            }
        }
    }

    // Tier 2: yt-dlp fallback (supports authenticated/NSFW tweets when cookie is available)
    tracing::warn!(tweet_id = %tweet_id, url = %url, "FxTwitter unavailable, trying yt-dlp fallback");
    let mut cmd = Command::new("yt-dlp");
    cmd.args(["-J", "--no-warnings"]);
    if let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "x").await {
        if !cookie.trim().is_empty() {
            cmd.args(["--add-header", &format!("Cookie: {}", cookie.trim())]);
        }
    }
    cmd.arg(url);
    let out = cmd
        .output()
        .await
        .map_err(|e| format!("yt-dlp fallback failed: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        tracing::warn!(tweet_id = %tweet_id, stderr = %stderr.trim(), "yt-dlp X fallback failed");
        return Err("Failed to inspect tweet via FxTwitter and yt-dlp".to_string());
    }

    let info: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid yt-dlp JSON: {e}"))?;
    let title = info["title"].as_str().unwrap_or("X Post");
    let uploader = info["uploader_id"].as_str().unwrap_or(&user);
    let thumb = info["thumbnail"].as_str().unwrap_or("");
    let enc = urlencoding::encode(thumb);

    let mut ytdlp_formats: Vec<serde_json::Value> = Vec::new();
    if let Some(fmts) = info["formats"].as_array() {
        for f in fmts {
            if f["ext"].as_str() == Some("mp4") {
                if let Some(u) = f["url"].as_str() {
                    let bitrate = f["tbr"].as_f64().map(|t| (t * 1000.0) as u64);
                    ytdlp_formats.push(serde_json::json!({
                        "url": u,
                        "content_type": "video/mp4",
                        "bitrate": bitrate,
                        "width": f["width"].as_u64(),
                        "height": f["height"].as_u64(),
                    }));
                }
            }
        }
    }
    let variants = build_x_variants(
        Some(&ytdlp_formats),
        info["width"].as_u64(),
        info["height"].as_u64(),
        false,
    );
    let media_url = variants
        .first()
        .and_then(|v| v["url"].as_str())
        .or_else(|| info["url"].as_str())
        .unwrap_or("");

    Ok(serde_json::json!({
        "tweet_id": tweet_id,
        "url": url,
        "author_name": info["uploader"].as_str().unwrap_or(uploader),
        "author_handle": uploader,
        "text": title,
        "media": [{
            "id": format!("x_{tweet_id}_0"),
            "tweet_id": tweet_id,
            "platform": "x",
            "post_id": tweet_id,
            "author_name": info["uploader"].as_str().unwrap_or(uploader),
            "author_handle": uploader,
            "title": title,
            "type": "video",
            "url": media_url,
            "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/x/proxy?url={enc}")) },
            "filename": format!("{uploader}_{tweet_id}_1.mp4"),
            "variants": variants,
            "total_media_in_tweet": 1,
            "total_media_in_post": 1,
        }]
    }))
}

async fn inspect_x(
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
        return Json(serde_json::json!({ "success": false, "tweets": [], "error": "No URLs provided" }));
    }

    let mut tweets = Vec::new();
    let mut total_media = 0usize;
    let mut failed_count = 0usize;

    for u in &urls {
        match inspect_x_url(&state, u.trim()).await {
            Ok(t) => {
                total_media += t["media"].as_array().map(|a| a.len()).unwrap_or(0);
                tweets.push(t);
            }
            Err(e) => {
                tracing::warn!(url = %u, error = %e, "X inspect failed");
                failed_count += 1;
            }
        }
    }

    Json(serde_json::json!({
        "success": !tweets.is_empty(),
        "tweets": tweets,
        "total_media": total_media,
        "total_requested": urls.len(),
        "failed_count": failed_count,
    }))
}

async fn download_progress(State(state): State<AppState>) -> Json<serde_json::Value> {
    if let Some(job) = state.download_jobs.read().get("x") {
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
    let cancel = Arc::new(AtomicBool::new(false));
    let total = req.items.len();

    {
        let mut job = DownloadJob {
            job_id: "x".to_string(),
            status: FsmStatus::Idle,
            progress: 0.0,
            current: 0,
            total,
            success_count: 0,
            failed_count: 0,
            completed: 0,
            current_file: String::new(),
            message: "Starting X download...".to_string(),
            saved_path: base_dir.to_string_lossy().to_string(),
            label: format!("X ({total} files)"),
            error: None,
            saved_files: Vec::new(),
            cancel_flag: cancel.clone(),
        };
        transition_status("download:x", &mut job.status, FsmStatus::Active, "X download started");
        state.download_jobs.write().insert("x".to_string(), job);
    }

    let mut saved = Vec::new();
    for (idx, item) in req.items.iter().enumerate() {
        let dl_url = item.selected_variant_url.as_deref().unwrap_or(&item.url);
        let author = sanitize_filename(item.author_handle.as_deref().unwrap_or("x_user"));
        let author_folder = if req.include_at_symbol { format!("@{author}") } else { author.clone() };
        let target_dir = match req.folder_mode.as_str() {
            "flat" => base_dir.clone(),
            "author" => base_dir.join(&author_folder),
            "author_tweet" => base_dir.join(&author_folder).join(&item.tweet_id),
            _ => {
                if item.total_media_in_tweet.unwrap_or(1) > 1 {
                    base_dir.join(&author_folder).join(&item.tweet_id)
                } else {
                    base_dir.join(&author_folder)
                }
            }
        };
        std::fs::create_dir_all(&target_dir)?;
        let fname = sanitize_filename(&item.filename);
        let dest = unique_file_path(&target_dir, &fname);

        if let Ok(resp) = state.http.get(dl_url).send().await {
            if let Ok(bytes) = resp.bytes().await {
                if tokio::fs::write(&dest, &bytes).await.is_ok() {
                    let dest_str = dest.to_string_lossy().to_string();
                    let _ = DownloadsRepo::record(&state.pool, "x", &author, dl_url, &fname, &dest_str, bytes.len() as i64, "completed").await;
                    saved.push(dest_str);
                }
            }
        }
        if let Some(j) = state.download_jobs.write().get_mut("x") {
            j.completed = idx + 1;
            j.progress = ((idx + 1) as f64 / total.max(1) as f64) * 100.0;
        }
    }

    if let Some(j) = state.download_jobs.write().get_mut("x") {
        transition_status("download:x", &mut j.status, FsmStatus::Idle, "X download finished");
        j.progress = 100.0;
        j.saved_files = saved.clone();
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
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"x_media.zip\"")
        .body(Body::from(zip_bytes))
        .unwrap())
}

async fn proxy_x(State(state): State<AppState>, Query(q): Query<ProxyQuery>) -> AppResult<Response> {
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
