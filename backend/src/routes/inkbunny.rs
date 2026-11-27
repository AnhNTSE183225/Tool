use crate::error::{AppError, AppResult};
use crate::repositories::CookiesRepo;
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use regex::Regex;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ProxyQuery {
    pub url: String,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/api/inkbunny/proxy", get(proxy_inkbunny))
}

async fn proxy_inkbunny(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let cookie = CookiesRepo::get(&state.pool, "inkbunny").await?.unwrap_or_default();
    let mut req = state
        .http
        .get(&q.url)
        .header("Referer", "https://inkbunny.net/");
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

pub async fn inspect_inkbunny_url(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let id_re = Regex::new(r"inkbunny\.net/s/(\d+)").unwrap();
    let sub_id = id_re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "Invalid Inkbunny submission URL".to_string())?;

    let cookie = CookiesRepo::get(&state.pool, "inkbunny").await.ok().flatten().unwrap_or_default();
    let mut req = state.http.get(format!("https://inkbunny.net/s/{sub_id}"));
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

    let title_re = Regex::new(r"<title>([^<]+)</title>").unwrap();
    let title = title_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().replace(" - Inkbunny", "").trim().to_string())
        .unwrap_or_else(|| format!("Inkbunny #{sub_id}"));

    let file_re = Regex::new(r#"https://[a-z0-9.-]*ib\.metapix\.net/files/full/[^\s"'<>]+"#).unwrap();
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (idx, m) in file_re.find_iter(&html).enumerate() {
        let full_url = m.as_str().to_string();
        if !seen.insert(full_url.clone()) {
            continue;
        }
        let is_video = full_url.ends_with(".mp4") || full_url.ends_with(".webm");
        let ext = full_url.rsplit('.').next().unwrap_or("jpg").split('?').next().unwrap_or("jpg");
        let enc = urlencoding::encode(&full_url);
        items.push(serde_json::json!({
            "id": format!("ib_{sub_id}_{idx}"),
            "platform": "inkbunny",
            "post_id": sub_id,
            "author_name": "Inkbunny Artist",
            "author_handle": "inkbunny",
            "title": title,
            "type": if is_video { "video" } else { "photo" },
            "url": full_url,
            "preview_url": format!("/api/inkbunny/proxy?url={enc}"),
            "filename": format!("inkbunny_{sub_id}_{}.{ext}", idx + 1),
            "variants": [],
        }));
    }

    if items.is_empty() {
        return Err("No downloadable media found on Inkbunny page (may require login cookie).".to_string());
    }
    Ok(items)
}
