use crate::error::{AppError, AppResult};
use crate::repositories::CookiesRepo;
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
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct FAInspectRequest {
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/furaffinity/inspect", post(inspect_fa))
        .route("/api/furaffinity/proxy", get(proxy_fa))
}

pub async fn inspect_fa_url(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let id_re = Regex::new(r"furaffinity\.net/(?:view|full)/(\d+)").unwrap();
    let sub_id = id_re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "Invalid FurAffinity submission URL".to_string())?;

    let cookie = CookiesRepo::get(&state.pool, "furaffinity").await.ok().flatten().unwrap_or_default();
    let mut req = state.http.get(format!("https://www.furaffinity.net/view/{sub_id}/"));
    if !cookie.is_empty() {
        req = req.header("Cookie", &cookie);
    }
    let html = req
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let dl_re = Regex::new(r#"(?:https?:)?//d\.(?:furaffinity\.net|facdn\.net)/art/[^\s"'<>\)]+"#).unwrap();
    let raw_url = dl_re
        .find(&html)
        .map(|m| {
            let s = m.as_str();
            if s.starts_with("//") { format!("https:{s}") } else { s.to_string() }
        })
        .ok_or_else(|| "Could not find FurAffinity download link (login cookie or Cloudflare clearance may be needed).".to_string())?;

    let mut title = String::new();
    let mut artist = String::new();

    // Priority 1: og:title "Title by Artist -- Fur Affinity"
    let og_re = Regex::new(r#"(?i)(?:property|name)=['"]og:title['"]\s+content=['"]([^'"]+)['"]"#).unwrap();
    if let Some(cap) = og_re.captures(&html) {
        let raw_og = cap[1].trim();
        let by_re = Regex::new(r"^(.*?)\s+by\s+([a-zA-Z0-9_\-\.]+)(?:\s+--|\s*\||$)").unwrap();
        if let Some(m) = by_re.captures(raw_og) {
            title = m[1].trim().to_string();
            artist = m[2].trim().to_string();
        }
    }
    if title.is_empty() {
        let title_re = Regex::new(r#"(?i)<div class="submission-title">\s*<h2[^>]*>([^<]+)</h2>"#).unwrap();
        if let Some(cap) = title_re.captures(&html) {
            title = cap[1].trim().to_string();
        }
    }
    if artist.is_empty() {
        let art_re = Regex::new(r"/art/([a-zA-Z0-9_\-\.]+)/").unwrap();
        if let Some(cap) = art_re.captures(&raw_url) {
            artist = cap[1].trim().to_string();
        }
    }
    if artist.is_empty() {
        let user_re = Regex::new(r#"/user/([^/"]+)/"#).unwrap();
        if let Some(cap) = user_re.captures(&html) {
            artist = cap[1].trim().to_string();
        }
    }

    if title.is_empty() { title = format!("Submission_{sub_id}"); }
    if artist.is_empty() { artist = format!("fa_artist_{sub_id}"); }

    let prev_re = Regex::new(r#"(?i)data-preview-src=['"]([^'"]+)['"]"#).unwrap();
    let preview_src = prev_re
        .captures(&html)
        .map(|c| {
            let s = c[1].trim();
            if s.starts_with("//") { format!("https:{s}") } else { s.to_string() }
        })
        .unwrap_or_else(|| raw_url.clone());

    let fname = reqwest::Url::parse(&raw_url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|s| s.last()).map(str::to_string))
        .filter(|s| s.contains('.'))
        .unwrap_or_else(|| format!("{sub_id}_{artist}.jpg"));

    let low = fname.to_lowercase();
    let media_type = if low.ends_with(".mp4") || low.ends_with(".webm") || low.ends_with(".mov") {
        "video"
    } else if low.ends_with(".mp3") || low.ends_with(".wav") || low.ends_with(".ogg") {
        "audio"
    } else {
        "photo"
    };

    let enc = urlencoding::encode(&preview_src);

    Ok(vec![serde_json::json!({
        "id": format!("furaffinity_{sub_id}_0"),
        "platform": "furaffinity",
        "post_id": sub_id,
        "author_name": artist,
        "author_handle": artist,
        "title": title,
        "type": media_type,
        "url": raw_url,
        "preview_url": format!("/api/furaffinity/proxy?url={enc}"),
        "filename": fname,
        "total_media_in_post": 1,
        "variants": [],
    })])
}

async fn inspect_fa(
    State(state): State<AppState>,
    Json(req): Json<FAInspectRequest>,
) -> Json<serde_json::Value> {
    match inspect_fa_url(&state, &req.url).await {
        Ok(items) => Json(serde_json::json!({ "success": true, "items": items })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
    }
}

async fn proxy_fa(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let cookie = CookiesRepo::get(&state.pool, "furaffinity").await?.unwrap_or_default();
    let mut req = state
        .http
        .get(&q.url)
        .header("Referer", "https://www.furaffinity.net/");
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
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
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(bytes))
        .unwrap())
}
