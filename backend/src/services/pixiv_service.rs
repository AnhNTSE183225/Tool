use crate::repositories::CookiesRepo;
use crate::services::sanitize_filename;
use crate::state::AppState;
use regex::Regex;
use std::collections::{HashMap, HashSet};

/// Normalize JSON, Netscape, Cookie-header, or raw PHPSESSID input into a clean Cookie header value.
pub fn parse_pixiv_cookie(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('{') && trimmed.ends_with('}'))
    {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let mut map = HashMap::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    if let (Some(n), Some(v)) = (item["name"].as_str(), item["value"].as_str()) {
                        map.insert(n.to_string(), v.to_string());
                    }
                }
            } else if let Some(obj) = val.as_object() {
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        map.insert(k.clone(), s.to_string());
                    }
                }
            }
            if let Some(php) = map.get("PHPSESSID") {
                return format!("PHPSESSID={php}");
            }
            if !map.is_empty() {
                return map
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ");
            }
        }
    }
    if trimmed.contains('\t') || trimmed.contains("# Netscape") || trimmed.contains("# HTTP Cookie File") {
        let mut map = HashMap::new();
        for line in trimmed.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = l.split('\t').collect();
            if parts.len() >= 7 {
                map.insert(parts[5].trim().to_string(), parts[6].trim().to_string());
            }
        }
        if let Some(php) = map.get("PHPSESSID") {
            return format!("PHPSESSID={php}");
        }
        if !map.is_empty() {
            return map
                .into_iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
        }
    }
    let clean = if trimmed.to_lowercase().starts_with("cookie:") {
        trimmed[7..].trim()
    } else {
        trimmed
    };
    if let Ok(re) = Regex::new(r"PHPSESSID=([^;\s]+)") {
        if let Some(c) = re.captures(clean) {
            return format!("PHPSESSID={}", &c[1]);
        }
    }
    if clean.contains('=') {
        clean.to_string()
    } else {
        format!("PHPSESSID={clean}")
    }
}

pub fn parse_pixiv_target(url: &str) -> Option<(&'static str, String)> {
    let s = url.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(c) = Regex::new(r"/series/(\d+)").unwrap().captures(s) {
        return Some(("series", c[1].to_string()));
    }
    if let Some(c) = Regex::new(r"/users?/(\d+)").unwrap().captures(s) {
        return Some(("user", c[1].to_string()));
    }
    if let Some(c) = Regex::new(r"member(?:_illust)?\.php\?.*?(?:^|&)id=(\d+)").unwrap().captures(s) {
        return Some(("user", c[1].to_string()));
    }
    if let Some(c) = Regex::new(r"/artworks/(\d+)").unwrap().captures(s)
        .or_else(|| Regex::new(r"illust_id=(\d+)").unwrap().captures(s))
    {
        return Some(("illust", c[1].to_string()));
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return Some(("illust", s.to_string()));
    }
    None
}

pub async fn fetch_pixiv_json(state: &AppState, url: &str) -> Result<serde_json::Value, String> {
    let cookie = CookiesRepo::get(&state.pool, "pixiv").await.ok().flatten().unwrap_or_default();
    let mut req = state
        .http
        .get(url)
        .header("Referer", "https://www.pixiv.net/")
        .header("Accept-Language", "en-US,en;q=0.9,ja;q=0.8");
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() && !val["error"].as_bool().unwrap_or(false) {
        let msg = val["message"].as_str().unwrap_or("Pixiv request failed");
        if status.as_u16() == 403 {
            return Err(format!("Forbidden (403): {msg}. Pixiv R-18 login cookie required."));
        }
        return Err(format!("Pixiv Error {status}: {msg}"));
    }
    Ok(val)
}

pub fn build_pixiv_display_title(body: &serde_json::Value, target_id: &str) -> (String, String) {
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

    (display.clone(), sanitize_filename(&display))
}

pub async fn collect_series_ids(state: &AppState, series_id: &str) -> Result<(String, String, u64, Vec<serde_json::Value>), String> {
    let s_data = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/series/{series_id}?p=1")).await?;
    if s_data["error"].as_bool().unwrap_or(false) {
        return Err(s_data["message"].as_str().unwrap_or("Series not found").to_string());
    }
    let body = &s_data["body"];
    let series_info = body["illustSeries"].as_array().and_then(|a| a.first()).unwrap_or(&body["illustSeries"]);
    let title = series_info["title"]
        .as_str()
        .or_else(|| body["extraData"]["meta"]["title"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Series #{series_id}"));
    let total = series_info["total"]
        .as_u64()
        .or_else(|| body["page"]["total"].as_u64())
        .unwrap_or(0);
    let author = body["users"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|u| u["name"].as_str())
        .unwrap_or("Unknown")
        .to_string();

    let mut thumbs = HashMap::new();
    let mut works = Vec::new();
    let collect_page = |b: &serde_json::Value, thumbs: &mut HashMap<String, serde_json::Value>, works: &mut Vec<serde_json::Value>| -> usize {
        if let Some(arr) = b["thumbnails"]["illust"].as_array() {
            for item in arr {
                if let Some(id) = item["id"].as_str().map(str::to_string).or_else(|| item["id"].as_u64().map(|n| n.to_string())) {
                    thumbs.insert(id, item.clone());
                }
            }
        }
        let Some(items) = b["page"]["series"].as_array() else { return 0; };
        for (idx, item) in items.iter().enumerate() {
            let wid = item["workId"].as_str().map(str::to_string).or_else(|| item["workId"].as_u64().map(|n| n.to_string())).unwrap_or_default();
            if wid.is_empty() { continue; }
            let order = item["order"].as_u64().unwrap_or((works.len() + idx + 1) as u64);
            let t = thumbs.get(&wid);
            works.push(serde_json::json!({
                "id": wid,
                "order": order,
                "title": t.and_then(|x| x["title"].as_str()).unwrap_or(&format!("Work #{wid}")),
                "is_r18": t.and_then(|x| x["xRestrict"].as_u64()).unwrap_or(0) > 0,
                "page_count": t.and_then(|x| x["pageCount"].as_u64()).unwrap_or(1),
            }));
        }
        items.len()
    };

    collect_page(body, &mut thumbs, &mut works);
    let mut page_num = 2;
    while (total == 0 || works.len() < total as usize) && page_num <= 10 {
        let Ok(next) = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/series/{series_id}?p={page_num}")).await else { break; };
        if next["error"].as_bool().unwrap_or(false) { break; }
        if collect_page(&next["body"], &mut thumbs, &mut works) == 0 { break; }
        page_num += 1;
    }
    works.sort_by_key(|w| w["order"].as_u64().unwrap_or(0));
    Ok((title, author, total.max(works.len() as u64), works))
}

pub async fn collect_user_ids(state: &AppState, user_id: &str) -> Result<(String, String, Vec<String>), String> {
    let u_data = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/user/{user_id}")).await?;
    if u_data["error"].as_bool().unwrap_or(false) {
        return Err(u_data["message"].as_str().unwrap_or("User not found").to_string());
    }
    let u_body = &u_data["body"];
    let author = u_body["name"].as_str().unwrap_or(&format!("User #{user_id}")).to_string();
    let avatar = u_body["imageBig"].as_str().or_else(|| u_body["image"].as_str()).unwrap_or("").to_string();
    let all_data = fetch_pixiv_json(state, &format!("https://www.pixiv.net/ajax/user/{user_id}/profile/all")).await?;
    if all_data["error"].as_bool().unwrap_or(false) {
        return Err(all_data["message"].as_str().unwrap_or("Failed to fetch user profile").to_string());
    }

    let mut raw_ids = Vec::new();
    for key in ["illusts", "manga"] {
        let v = &all_data["body"][key];
        if let Some(obj) = v.as_object() {
            raw_ids.extend(obj.keys().cloned());
        } else if let Some(arr) = v.as_array() {
            raw_ids.extend(arr.iter().filter_map(|x| x.as_str().map(str::to_string).or_else(|| x.as_u64().map(|n| n.to_string()))));
        }
    }
    let mut seen = HashSet::new();
    let unique_ids: Vec<String> = raw_ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
    Ok((author, avatar, unique_ids))
}
