use crate::error::{AppError, AppResult};
use crate::repositories::CookiesRepo;
use crate::services::html_unescape;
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
    pub url: Option<String>,
    pub urls: Option<Vec<String>>,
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

fn parse_fa_id(input: &str) -> Option<String> {
    let s = input.trim();
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(s.to_string());
    }
    Regex::new(r"(?i)furaffinity\.net/(?:view|full)/(\d+)")
        .unwrap()
        .captures(s)
        .map(|c| c[1].to_string())
}

fn normalize_proto(u: &str) -> String {
    let t = u.trim();
    if t.starts_with("//") { format!("https:{t}") } else { t.to_string() }
}

pub async fn inspect_fa_url(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let sub_id = parse_fa_id(url).ok_or_else(|| "Invalid FurAffinity submission URL".to_string())?;
    let cookie = CookiesRepo::get(&state.pool, "furaffinity").await.ok().flatten().unwrap_or_default();
    let mut req = state
        .http
        .get(format!("https://www.furaffinity.net/view/{sub_id}/"))
        .header("Referer", "https://www.furaffinity.net/")
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9");
    if !cookie.is_empty() {
        req = req.header("Cookie", &cookie);
    }
    let html = req.send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;

    let low_html = html.to_lowercase();
    if html.contains("You must be logged in to view this submission") || low_html.contains("registered users only") {
        return Err(format!("Submission {sub_id} requires an authenticated FurAffinity session cookie."));
    }
    if html.contains("Just a moment") && html.contains("cf-chl") {
        return Err(format!("Submission {sub_id} encountered Cloudflare challenge. Re-login via Browser Auth."));
    }

    // Match legacy priority: Download anchor -> submissionImg data-fullview-src/src -> any CDN art link
    let dl_anchor_dl = Regex::new(r#"(?i)href=['"]((?:https?:)?//d\.(?:furaffinity\.net|facdn\.net)/art/[^'"]+)['"][^>]*>Download"#).unwrap();
    let dl_anchor = Regex::new(r#"(?i)href=['"]((?:https?:)?//d\.(?:furaffinity\.net|facdn\.net)/art/[^'"]+)['"]"#).unwrap();
    let img_full = Regex::new(r#"(?i)id=['"]submissionImg['"][^>]*data-fullview-src=['"]([^'"]+)['"]"#).unwrap();
    let img_full_rev = Regex::new(r#"(?i)data-fullview-src=['"]([^'"]+)['"][^>]*id=['"]submissionImg['"]"#).unwrap();
    let img_src = Regex::new(r#"(?i)id=['"]submissionImg['"][^>]*src=['"]([^'"]+)['"]"#).unwrap();
    let cdn_any = Regex::new(r#"(?i)(?:https?:)?//d\.(?:furaffinity\.net|facdn\.net)/art/[^\s"'<>\)]+"#).unwrap();

    let raw_url = dl_anchor_dl.captures(&html).map(|c| c[1].to_string())
        .or_else(|| dl_anchor.captures(&html).map(|c| c[1].to_string()))
        .or_else(|| img_full.captures(&html).map(|c| c[1].to_string()))
        .or_else(|| img_full_rev.captures(&html).map(|c| c[1].to_string()))
        .or_else(|| img_src.captures(&html).map(|c| c[1].to_string()))
        .or_else(|| cdn_any.find(&html).map(|m| m.as_str().to_string()))
        .map(|s| normalize_proto(&s))
        .ok_or_else(|| "Could not find FurAffinity download link (login cookie or Cloudflare clearance may be needed).".to_string())?;

    let mut title = String::new();
    let mut artist = String::new();
    let og_re = Regex::new(r#"(?i)(?:property|name)=['"]og:title['"]\s+content=['"]([^'"]+)['"]"#).unwrap();
    let by_re = Regex::new(r"(?i)^(.*?)\s+by\s+([a-zA-Z0-9_\-\.]+)(?:\s+--|\s*\||$)").unwrap();
    if let Some(cap) = og_re.captures(&html) {
        let raw_og = html_unescape(cap[1].trim());
        if let Some(m) = by_re.captures(&raw_og) {
            title = m[1].trim().to_string();
            artist = m[2].trim().to_string();
        } else if let Some((t, a)) = raw_og.split_once(" by ") {
            title = t.trim().to_string();
            artist = a.split("--").next().unwrap_or("").split('|').next().unwrap_or("").trim().to_string();
        }
    }
    if title.is_empty() || artist.is_empty() {
        let title_tag = Regex::new(r"(?i)<title>([^<]+)</title>").unwrap();
        if let Some(cap) = title_tag.captures(&html) {
            let raw_t = html_unescape(cap[1].trim());
            if let Some(m) = by_re.captures(&raw_t) {
                if title.is_empty() { title = m[1].trim().to_string(); }
                if artist.is_empty() { artist = m[2].trim().to_string(); }
            }
        }
    }
    if artist.is_empty() {
        if let Some(cap) = Regex::new(r"/art/([a-zA-Z0-9_\-\.]+)/").unwrap().captures(&raw_url) {
            artist = cap[1].trim().to_string();
        }
    }
    if artist.is_empty() {
        if let Some(cap) = Regex::new(r#"/user/([a-zA-Z0-9_\-\.]+)/?"#).unwrap().captures(&html) {
            artist = cap[1].trim().to_string();
        }
    }
    if title.is_empty() { title = format!("Submission_{sub_id}"); }
    if artist.is_empty() { artist = format!("fa_artist_{sub_id}"); }

    let prev_re = Regex::new(r#"(?i)data-preview-src=['"]([^'"]+)['"]"#).unwrap();
    let t_re = Regex::new(r#"https?://t\.furaffinity\.net/[^\s"'<>\)]+"#).unwrap();
    let preview_src = prev_re
        .captures(&html)
        .map(|c| normalize_proto(&c[1]))
        .or_else(|| t_re.find(&html).map(|m| m.as_str().to_string()))
        .unwrap_or_else(|| raw_url.clone());

    let fname = reqwest::Url::parse(&raw_url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|s| s.last()).map(str::to_string))
        .filter(|s| s.contains('.'))
        .unwrap_or_else(|| format!("{sub_id}_{artist}.jpg"));

    let low = fname.to_lowercase();
    let media_type = if [".mp4", ".webm", ".swf", ".mov"].iter().any(|e| low.ends_with(e)) {
        "video"
    } else if [".mp3", ".wav", ".mid", ".ogg"].iter().any(|e| low.ends_with(e)) {
        "audio"
    } else {
        "photo"
    };

    Ok(vec![serde_json::json!({
        "id": format!("furaffinity_{sub_id}_0"),
        "platform": "furaffinity",
        "post_id": sub_id,
        "author_name": artist,
        "author_handle": artist,
        "title": title,
        "type": media_type,
        "url": raw_url,
        "preview_url": format!("/api/furaffinity/proxy?url={}", urlencoding::encode(&preview_src)),
        "filename": fname,
        "total_media_in_post": 1,
        "variants": [],
    })])
}

async fn inspect_fa(
    State(state): State<AppState>,
    Json(req): Json<FAInspectRequest>,
) -> Json<serde_json::Value> {
    let mut targets = req.urls.unwrap_or_default();
    if let Some(u) = req.url {
        if !u.trim().is_empty() { targets.push(u); }
    }
    let mut items = Vec::new();
    let mut last_err = None;
    for t in targets {
        match inspect_fa_url(&state, &t).await {
            Ok(mut found) => items.append(&mut found),
            Err(e) => last_err = Some(e),
        }
    }
    if items.is_empty() {
        Json(serde_json::json!({ "success": false, "items": [], "error": last_err.unwrap_or_else(|| "No FurAffinity media found".to_string()) }))
    } else {
        Json(serde_json::json!({ "success": true, "count": items.len(), "items": items }))
    }
}

async fn proxy_fa(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let parsed = reqwest::Url::parse(&q.url)
        .map_err(|_| AppError::BadRequest("Invalid URL".to_string()))?;
    let host = parsed.host_str().unwrap_or("");
    if !host.contains("furaffinity.net") && !host.contains("facdn.net") {
        return Err(AppError::BadRequest("Invalid proxy domain".to_string()));
    }
    let cookie = CookiesRepo::get(&state.pool, "furaffinity").await?.unwrap_or_default();
    let mut req = state.http.get(&q.url).header("Referer", "https://www.furaffinity.net/");
    if !cookie.is_empty() { req = req.header("Cookie", cookie); }
    let resp = req.send().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    let ct = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_string();
    let bytes = resp.bytes().await.map_err(|e| AppError::Upstream(e.to_string()))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ct)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap())
}
