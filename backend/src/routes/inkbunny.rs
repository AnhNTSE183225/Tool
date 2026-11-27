use crate::error::{AppError, AppResult};
use crate::repositories::CookiesRepo;
use crate::services::html_unescape;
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

fn parse_submission_id(input: &str) -> Option<String> {
    let s = input.trim();
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(s.to_string());
    }
    if let Some(c) = Regex::new(r"(?i)inkbunny\.net/s/(\d+)").unwrap().captures(s) {
        return Some(c[1].to_string());
    }
    if let Some(c) = Regex::new(r"(?i)submissionview\.php\?.*?id=(\d+)").unwrap().captures(s) {
        return Some(c[1].to_string());
    }
    None
}

async fn proxy_inkbunny(
    State(state): State<AppState>,
    Query(q): Query<ProxyQuery>,
) -> AppResult<Response> {
    let parsed = reqwest::Url::parse(&q.url)
        .map_err(|_| AppError::BadRequest("Invalid URL".to_string()))?;
    let host = parsed.host_str().unwrap_or("");
    if !host.contains("metapix.net") && !host.contains("inkbunny.net") {
        return Err(AppError::BadRequest("Invalid proxy domain".to_string()));
    }

    let cookie = CookiesRepo::get(&state.pool, "inkbunny").await?.unwrap_or_default();
    let fetch_url = |target: &str| {
        let mut req = state.http.get(target).header("Referer", "https://inkbunny.net/");
        if !cookie.is_empty() {
            req = req.header("Cookie", &cookie);
        }
        req.send()
    };

    let mut resp = fetch_url(&q.url).await.map_err(|e| AppError::Upstream(e.to_string()))?;
    if (resp.status() == StatusCode::NOT_FOUND || resp.status() == StatusCode::FORBIDDEN)
        && q.url.contains("/files/full/")
    {
        let fallback = q.url.replace("/files/full/", "/files/screen/");
        resp = fetch_url(&fallback).await.map_err(|e| AppError::Upstream(e.to_string()))?;
    }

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
        .body(Body::from(bytes))
        .unwrap())
}

fn scrape_inkbunny_page(html: &str, sub_id: &str) -> (String, String, Vec<String>, Vec<usize>) {
    let mut artist = String::new();
    let mut title = String::new();
    let mut media_urls = Vec::new();
    let mut page_nums = Vec::new();

    let og_re = Regex::new(r#"(?i)(?:name|property)=['"]og:title['"]\s+content=['"]([^'"]+)['"]"#).unwrap();
    if let Some(cap) = og_re.captures(html) {
        let raw_og = html_unescape(cap[1].trim());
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
            let h1 = html_unescape(cap[1].trim());
            if !h1.to_lowercase().contains("inkbunny") {
                title = h1;
            }
        }
    }
    if title.is_empty() {
        let title_re = Regex::new(r"(?i)<title>([^<]+)</title>").unwrap();
        if let Some(cap) = title_re.captures(html) {
            title = html_unescape(cap[1].split('-').next().unwrap_or("").trim());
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

    let page_re = Regex::new(&format!(r#"/s/{sub_id}-p(\d+)-"#)).unwrap();
    for cap in page_re.captures_iter(html) {
        if let Ok(n) = cap[1].parse::<usize>() {
            if n > 1 {
                page_nums.push(n);
            }
        }
    }

    (artist, title, media_urls, page_nums)
}

pub async fn inspect_inkbunny_url(state: &AppState, url: &str) -> Result<Vec<serde_json::Value>, String> {
    let sub_id = parse_submission_id(url).ok_or_else(|| "Invalid Inkbunny submission URL or ID".to_string())?;
    let cookie = CookiesRepo::get(&state.pool, "inkbunny").await.ok().flatten().unwrap_or_default();

    let fetch_html = |target: String| {
        let http = state.http.clone();
        let ck = cookie.clone();
        async move {
            let mut req = http.get(&target).header("Referer", "https://inkbunny.net/");
            if !ck.is_empty() {
                req = req.header("Cookie", &ck);
            }
            req.send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())
        }
    };

    let first_html = fetch_html(format!("https://inkbunny.net/s/{sub_id}")).await?;
    let (mut artist, mut title, first_media, mut other_pages) = scrape_inkbunny_page(&first_html, &sub_id);
    other_pages.sort_unstable();
    other_pages.dedup();
    other_pages.truncate(99);

    let mut page_media: Vec<(usize, Vec<String>)> = vec![(1, first_media)];
    for p_num in other_pages {
        if let Ok(phtml) = fetch_html(format!("https://inkbunny.net/s/{sub_id}-p{p_num}-")).await {
            let (pa, pt, pm, _) = scrape_inkbunny_page(&phtml, &sub_id);
            if artist.is_empty() && !pa.is_empty() { artist = pa; }
            if title.is_empty() && !pt.is_empty() { title = pt; }
            page_media.push((p_num, pm));
        }
    }
    page_media.sort_by_key(|(p, _)| *p);

    if artist.is_empty() { artist = "Inkbunny_Artist".to_string(); }
    if title.is_empty() { title = format!("Submission_{sub_id}"); }

    let file_id_re = Regex::new(r"/files/(?:full|screen)/\d+/([^/?#]+)").unwrap();
    let mut seen_urls = HashSet::new();
    let mut ordered = Vec::new();
    for (_p_num, urls) in page_media {
        let mut page_seen = HashSet::new();
        for raw_u in urls {
            let abs = if raw_u.starts_with("http") { raw_u } else { format!("https://inkbunny.net{raw_u}") };
            let full_url = abs.replace("/files/screen/", "/files/full/");
            let preview_url = abs.replace("/files/full/", "/files/screen/");
            let raw_name = file_id_re
                .captures(&abs)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| abs.split('?').next().unwrap_or(&abs).rsplit('/').next().unwrap_or("file.jpg").to_string());
            if !page_seen.insert(raw_name.clone()) || !seen_urls.insert(full_url.clone()) {
                continue;
            }
            ordered.push((full_url, preview_url, raw_name));
        }
    }

    if ordered.is_empty() {
        return Err("No downloadable media found on Inkbunny page (may require login cookie).".to_string());
    }

    let total = ordered.len();
    let pad = if total >= 100 { 3 } else { 2 };
    let items: Vec<serde_json::Value> = ordered
        .into_iter()
        .enumerate()
        .map(|(idx, (full_url, preview_url, raw_name))| {
            let low = full_url.to_lowercase();
            let is_video = [".mp4", ".webm", ".swf", ".mov", ".mkv"].iter().any(|e| low.ends_with(e));
            let filename = if total > 1 {
                format!("{:0width$}_{raw_name}", idx + 1, width = pad)
            } else {
                raw_name
            };
            let enc = urlencoding::encode(&preview_url);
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
                "filename": filename,
                "total_media_in_post": total,
                "variants": [],
            })
        })
        .collect();

    Ok(items)
}
