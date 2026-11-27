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
use std::collections::HashSet;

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

fn scrape_inkbunny_page(html: &str) -> (String, String, Vec<String>, Vec<String>) {
    let mut artist = String::new();
    let mut title = String::new();
    let mut media_urls = Vec::new();
    let mut page_links = Vec::new();

    let og_re = Regex::new(r#"(?i)(?:name|property)=['"]og:title['"]\s+content=['"]([^'"]+)['"]"#).unwrap();
    if let Some(cap) = og_re.captures(html) {
        let raw_og = cap[1].trim();
        if let Some((t_part, a_part)) = raw_og.split_once(" by ") {
            title = t_part.trim().to_string();
            let cleaned_a = a_part.split(['<', '|']).next().unwrap_or("").trim();
            if !cleaned_a.is_empty() {
                artist = cleaned_a.to_string();
            }
        }
    }

    let gallery_re = Regex::new(r#"(?i)href=['"]/gallery/([^'"/?]+)['"]"#).unwrap();
    if let Some(cap) = gallery_re.captures(html) {
        artist = cap[1].trim().to_string();
    }

    if title.is_empty() {
        let h1_re = Regex::new(r#"(?i)<h1[^>]*>([^<]+)</h1>"#).unwrap();
        if let Some(cap) = h1_re.captures(html) {
            let h1 = cap[1].trim();
            if !h1.to_lowercase().contains("inkbunny") {
                title = h1.to_string();
            }
        }
    }
    if title.is_empty() {
        let title_re = Regex::new(r"(?i)<title>([^<]+)</title>").unwrap();
        if let Some(cap) = title_re.captures(html) {
            title = cap[1].split('-').next().unwrap_or("").trim().to_string();
        }
    }

    let patterns = [
        r#"(?i)id=['"]submission-highdefURL['"][^>]*value=['"]([^'"]+)['"]"#,
        r#"(?i)id=['"]jwplayer-file['"][^>]*value=['"]([^'"]+)['"]"#,
        r#"(?i)id=['"]submission-standarddefURL['"][^>]*value=['"]([^'"]+)['"]"#,
        r#"(?i)(?:href|src)=['"]([^'"]+/files/(?:full|screen)/[^'"]+)['"]"#,
        r#"https://[a-z0-9.-]*ib\.metapix\.net/files/full/[^\s"'<>]+"#,
    ];
    for pat in patterns {
        let re = Regex::new(pat).unwrap();
        for cap in re.captures_iter(html) {
            let u = cap.get(1).or_else(|| cap.get(0)).map(|m| m.as_str().trim()).unwrap_or("");
            if !u.is_empty() {
                media_urls.push(u.to_string());
            }
        }
    }

    let page_re = Regex::new(r#"(?i)href=['"](/s/\d+-p\d+-[^'"]*)['"]"#).unwrap();
    for cap in page_re.captures_iter(html) {
        page_links.push(format!("https://inkbunny.net{}", &cap[1]));
    }

    (artist, title, media_urls, page_links)
}

pub async fn inspect_inkbunny_url(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let id_re = Regex::new(r"inkbunny\.net/s/(\d+)").unwrap();
    let sub_id = id_re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "Invalid Inkbunny submission URL".to_string())?;

    let cookie = CookiesRepo::get(&state.pool, "inkbunny").await.ok().flatten().unwrap_or_default();
    let fetch_html = |target: String| {
        let http = state.http.clone();
        let ck = cookie.clone();
        async move {
            let mut req = http.get(&target);
            if !ck.is_empty() {
                req = req.header("Cookie", &ck);
            }
            req.send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())
        }
    };

    let first_html = fetch_html(format!("https://inkbunny.net/s/{sub_id}")).await?;
    let (mut artist, mut title, mut all_media, page_links) = scrape_inkbunny_page(&first_html);

    let mut visited = HashSet::new();
    visited.insert(format!("https://inkbunny.net/s/{sub_id}"));
    for pl in page_links.into_iter().take(20) {
        if visited.insert(pl.clone()) {
            if let Ok(phtml) = fetch_html(pl).await {
                let (pa, pt, pm, _) = scrape_inkbunny_page(&phtml);
                if artist.is_empty() && !pa.is_empty() { artist = pa; }
                if title.is_empty() && !pt.is_empty() { title = pt; }
                all_media.extend(pm);
            }
        }
    }

    if artist.is_empty() { artist = "inkbunny_artist".to_string(); }
    if title.is_empty() { title = format!("Inkbunny #{sub_id}"); }

    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for u in all_media {
        if seen.insert(u.clone()) {
            deduped.push(u);
        }
    }

    let total = deduped.len();
    let items: Vec<serde_json::Value> = deduped
        .into_iter()
        .enumerate()
        .map(|(idx, full_url)| {
            let is_video = full_url.ends_with(".mp4") || full_url.ends_with(".webm");
            let ext = full_url.rsplit('.').next().unwrap_or("jpg").split('?').next().unwrap_or("jpg");
            let enc = urlencoding::encode(&full_url);
            serde_json::json!({
                "id": format!("inkbunny_{sub_id}_{idx}"),
                "platform": "inkbunny",
                "post_id": sub_id,
                "author_name": artist,
                "author_handle": artist,
                "title": title,
                "type": if is_video { "video" } else { "photo" },
                "url": full_url,
                "preview_url": format!("/api/inkbunny/proxy?url={enc}"),
                "filename": format!("inkbunny_{sub_id}_{}.{ext}", idx + 1),
                "total_media_in_post": total,
                "variants": [],
            })
        })
        .collect();

    if items.is_empty() {
        return Err("No downloadable media found on Inkbunny page (may require login cookie).".to_string());
    }
    Ok(items)
}
