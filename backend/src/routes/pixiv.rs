use crate::error::{AppError, AppResult};
use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{CookiesRepo, DownloadsRepo, SettingsRepo};
use crate::services::{sanitize_filename, unique_file_path};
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
pub struct CookieRequest {
    pub cookie: String,
}

#[derive(Debug, Deserialize)]
pub struct TargetRequest {
    pub url: String,
    #[serde(default)]
    pub custom_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/pixiv/status", get(pixiv_status))
        .route("/api/pixiv/progress", get(pixiv_progress))
        .route("/api/pixiv/cookie", post(save_pixiv_cookie))
        .route("/api/pixiv/proxy", get(proxy_pixiv))
        .route("/api/pixiv/inspect", post(inspect_pixiv))
        .route("/api/pixiv/download", post(download_pixiv))
}

async fn pixiv_status(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let has_cookie = CookiesRepo::get(&state.pool, "pixiv").await?.is_some();
    let dl_dir = SettingsRepo::get_download_dir(&state.pool).await.0;
    Ok(Json(serde_json::json!({
        "has_cookie": has_cookie,
        "download_dir": dl_dir.to_string_lossy().to_string(),
    })))
}

async fn pixiv_progress(State(state): State<AppState>) -> Json<serde_json::Value> {
    let jobs = state.download_jobs.read();
    if let Some(job) = jobs.get("pixiv") {
        Json(serde_json::to_value(job).unwrap_or_default())
    } else {
        Json(serde_json::json!({
            "status": "idle",
            "progress": 0,
            "total": 0,
            "completed": 0,
            "message": "Ready",
        }))
    }
}

async fn save_pixiv_cookie(
    State(state): State<AppState>,
    Json(req): Json<CookieRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.cookie.trim().is_empty() {
        return Err(AppError::BadRequest("Cookie cannot be empty".to_string()));
    }
    CookiesRepo::set(&state.pool, "pixiv", req.cookie.trim(), "valid").await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn proxy_pixiv(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let resp = state
        .http
        .get(&q.url)
        .header("Referer", "https://www.pixiv.net/")
        .send()
        .await
        .map_err(|e| AppError::Upstream(e.to_string()))?;
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = resp.bytes().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ct)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap())
}

pub fn parse_pixiv_target(url: &str) -> Option<(&'static str, String)> {
    let trimmed = url.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
        return Some(("illust", trimmed.to_string()));
    }
    let series_re = Regex::new(r"pixiv\.net/(?:en/)?user/\d+/series/(\d+)").unwrap();
    if let Some(c) = series_re.captures(trimmed) {
        return Some(("series", c[1].to_string()));
    }
    let illust_re = Regex::new(r"pixiv\.net/(?:en/)?artworks/(\d+)").unwrap();
    if let Some(c) = illust_re.captures(trimmed) {
        return Some(("illust", c[1].to_string()));
    }
    None
}

async fn fetch_pixiv_json(state: &AppState, url: &str) -> Result<serde_json::Value, String> {
    let cookie = CookiesRepo::get(&state.pool, "pixiv").await.ok().flatten().unwrap_or_default();
    let mut req = state.http.get(url).header("Referer", "https://www.pixiv.net/");
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    resp.json::<serde_json::Value>().await.map_err(|e| e.to_string())
}

fn build_pixiv_display_title(body: &serde_json::Value, target_id: &str) -> (String, String) {
    let raw_title = body["title"].as_str().unwrap_or("").trim();
    let series_nav = &body["seriesNavData"];
    let series_title = series_nav["title"].as_str().unwrap_or("").trim();
    let series_order = series_nav["order"].as_u64();

    let display = if !series_title.is_empty() {
        let ord = series_order.map(|o| format!(" #{o:02}")).unwrap_or_default();
        if raw_title.is_empty() || raw_title.eq_ignore_ascii_case(series_title) {
            format!("{series_title}{ord}")
        } else {
            format!("{series_title}{ord} - {raw_title}")
        }
    } else if !raw_title.is_empty() {
        raw_title.to_string()
    } else {
        format!("Artwork #{target_id}")
    };

    let folder = sanitize_filename(&display);
    (display, folder)
}

pub async fn inspect_pixiv_unified(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let (target_type, target_id) =
        parse_pixiv_target(url).ok_or_else(|| "Invalid Pixiv URL or ID".to_string())?;

    let mut illust_ids = Vec::new();
    if target_type == "series" {
        let s_data = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/series/{target_id}?p=1")).await?;
        if s_data["error"].as_bool().unwrap_or(false) {
            return Err(s_data["message"].as_str().unwrap_or("Series not found").to_string());
        }
        if let Some(arr) = s_data["body"]["page"]["series"].as_array() {
            for entry in arr {
                if let Some(wid) = entry["workId"].as_str().or_else(|| entry["workId"].as_u64().map(|_| "")) {
                    if !wid.is_empty() {
                        illust_ids.push(wid.to_string());
                    } else if let Some(n) = entry["workId"].as_u64() {
                        illust_ids.push(n.to_string());
                    }
                }
            }
        }
    } else {
        illust_ids.push(target_id);
    }

    let mut items = Vec::new();
    for wid in illust_ids {
        let info = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/illust/{wid}")).await?;
        if info["error"].as_bool().unwrap_or(false) {
            continue;
        }
        let body = &info["body"];
        let (title, pixiv_folder) = build_pixiv_display_title(body, &wid);
        let author = body["userName"]
            .as_str()
            .or_else(|| body["userAccount"].as_str())
            .unwrap_or("Unknown");

        let pages = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/illust/{wid}/pages")).await?;
        let page_list = pages["body"].as_array().cloned().unwrap_or_default();
        let total_pages = page_list.len().max(1);

        for (idx, p) in page_list.iter().enumerate() {
            let orig = p["urls"]["original"].as_str().unwrap_or("");
            let thumb = p["urls"]["small"]
                .as_str()
                .or_else(|| p["urls"]["regular"].as_str())
                .unwrap_or(orig);
            if orig.is_empty() {
                continue;
            }
            let ext = orig.rsplit('.').next().unwrap_or("jpg");
            let enc_thumb = urlencoding::encode(thumb);
            items.push(serde_json::json!({
                "id": format!("pixiv_{wid}_{idx}"),
                "platform": "pixiv",
                "post_id": wid,
                "author_name": author,
                "author_handle": author,
                "title": title,
                "post_folder_name": pixiv_folder,
                "type": "photo",
                "url": orig,
                "preview_url": format!("/api/pixiv/proxy?url={enc_thumb}"),
                "filename": format!("{wid}_p{idx:02}.{ext}"),
                "total_media_in_post": total_pages,
                "variants": [],
            }));
        }
    }

    if items.is_empty() {
        return Err("No artworks found for Pixiv URL".to_string());
    }
    Ok(items)
}

async fn inspect_pixiv(
    State(state): State<AppState>,
    Json(req): Json<TargetRequest>,
) -> Json<serde_json::Value> {
    let Some((target_type, target_id)) = parse_pixiv_target(&req.url) else {
        return Json(serde_json::json!({
            "success": false,
            "error": "Invalid Pixiv URL or ID format."
        }));
    };

    if target_type == "illust" {
        match fetch_pixiv_json(&state, &format!("https://www.pixiv.net/ajax/illust/{target_id}")).await {
            Ok(data) => {
                if data["error"].as_bool().unwrap_or(false) {
                    return Json(serde_json::json!({
                        "success": false,
                        "error": data["message"].as_str().unwrap_or("Artwork not found")
                    }));
                }
                let body = &data["body"];
                let pages = fetch_pixiv_json(&state, &format!("https://www.pixiv.net/ajax/illust/{target_id}/pages"))
                    .await
                    .ok();
                let previews: Vec<String> = pages
                    .as_ref()
                    .and_then(|p| p["body"].as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                p["urls"]["small"]
                                    .as_str()
                                    .or_else(|| p["urls"]["regular"].as_str())
                                    .map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                Json(serde_json::json!({
                    "success": true,
                    "type": "illust",
                    "id": target_id,
                    "title": body["title"].as_str().unwrap_or(""),
                    "author": body["userName"].as_str().unwrap_or("Unknown"),
                    "page_count": body["pageCount"].as_u64().unwrap_or(1),
                    "is_r18": body["xRestrict"].as_u64().unwrap_or(0) > 0,
                    "previews": previews,
                    "input_url": req.url,
                }))
            }
            Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
        }
    } else {
        match fetch_pixiv_json(&state, &format!("https://www.pixiv.net/ajax/series/{target_id}?p=1")).await {
            Ok(data) => {
                if data["error"].as_bool().unwrap_or(false) {
                    return Json(serde_json::json!({
                        "success": false,
                        "error": data["message"].as_str().unwrap_or("Series not found")
                    }));
                }
                let body = &data["body"];
                let title = body["extraData"]["meta"]["title"]
                    .as_str()
                    .unwrap_or("Pixiv Series");
                let works = body["page"]["series"].as_array().cloned().unwrap_or_default();
                Json(serde_json::json!({
                    "success": true,
                    "type": "series",
                    "id": target_id,
                    "title": title,
                    "works": works,
                    "input_url": req.url,
                }))
            }
            Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
        }
    }
}

async fn download_pixiv(
    State(state): State<AppState>,
    Json(req): Json<TargetRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let items = inspect_pixiv_unified(&state, &req.url)
        .await
        .map_err(AppError::BadRequest)?;
    let base_dir = match req.custom_dir {
        Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d.trim()),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0,
    };

    let job_id = "pixiv".to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let total = items.len();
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
            message: "Starting Pixiv download...".to_string(),
            saved_path: base_dir.to_string_lossy().to_string(),
            label: format!("Pixiv ({total} files)"),
            error: None,
            saved_files: Vec::new(),
            cancel_flag: cancel.clone(),
        };
        transition_status("download:pixiv", &mut job.status, FsmStatus::Active, "Pixiv download started");
        state.download_jobs.write().insert(job_id.clone(), job);
    }

    let st = state.clone();
    tokio::spawn(async move {
        let mut saved = Vec::new();
        for (idx, item) in items.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let url = item["url"].as_str().unwrap_or("");
            let author = sanitize_filename(item["author_name"].as_str().unwrap_or("pixiv"));
            let fname = sanitize_filename(item["filename"].as_str().unwrap_or("image.jpg"));
            let dir = base_dir.join(&author);
            let _ = std::fs::create_dir_all(&dir);
            let dest = unique_file_path(&dir, &fname);

            if let Ok(resp) = st
                .http
                .get(url)
                .header("Referer", "https://www.pixiv.net/")
                .send()
                .await
            {
                if let Ok(bytes) = resp.bytes().await {
                    if tokio::fs::write(&dest, &bytes).await.is_ok() {
                        let dest_str = dest.to_string_lossy().to_string();
                        let _ = DownloadsRepo::record(
                            &st.pool,
                            "pixiv",
                            &author,
                            url,
                            item["title"].as_str().unwrap_or(""),
                            &dest_str,
                            bytes.len() as i64,
                            "completed",
                        )
                        .await;
                        saved.push(dest_str);
                    }
                }
            }
            if let Some(j) = st.download_jobs.write().get_mut("pixiv") {
                j.completed = idx + 1;
                j.progress = ((idx + 1) as f64 / total.max(1) as f64) * 100.0;
                j.current_file = fname;
                j.saved_files = saved.clone();
            }
        }
        if let Some(j) = st.download_jobs.write().get_mut("pixiv") {
            transition_status("download:pixiv", &mut j.status, FsmStatus::Idle, "Pixiv download completed");
            j.progress = 100.0;
            j.message = format!("Downloaded {} file(s)", saved.len());
        }
    });

    Ok(Json(serde_json::json!({ "success": true, "message": "Download started" })))
}
