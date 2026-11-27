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

    let dl_re = Regex::new(r#"(?:https?:)?//d\.furaffinity\.net/art/[^\s"'<>]+"#).unwrap();
    let raw_url = dl_re
        .find(&html)
        .map(|m| {
            let s = m.as_str();
            if s.starts_with("//") { format!("https:{s}") } else { s.to_string() }
        })
        .ok_or_else(|| "Could not find FurAffinity download link (login cookie or Cloudflare clearance may be needed).".to_string())?;

    let title_re = Regex::new(r#"<div class="submission-title">\s*<h2[^>]*>([^<]+)</h2>"#).unwrap();
    let title = title_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_else(|| format!("FA #{sub_id}"));

    let author_re = Regex::new(r#"/user/([^/"]+)/"#).unwrap();
    let author = author_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| "furaffinity".to_string());

    let ext = raw_url.rsplit('.').next().unwrap_or("jpg").split('?').next().unwrap_or("jpg");
    let is_video = ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("webm");
    let enc = urlencoding::encode(&raw_url);

    Ok(vec![serde_json::json!({
        "id": format!("fa_{sub_id}"),
        "platform": "furaffinity",
        "post_id": sub_id,
        "author_name": author,
        "author_handle": author,
        "title": title,
        "type": if is_video { "video" } else { "photo" },
        "url": raw_url,
        "preview_url": format!("/api/furaffinity/proxy?url={enc}"),
        "filename": format!("fa_{sub_id}.{ext}"),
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
