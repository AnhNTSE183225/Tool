use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::{CookiesRepo, DownloadsRepo};
use crate::services::{find_binary, sanitize_filename, unique_file_path};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedMediaItem {
    pub id: String,
    pub platform: String,
    pub post_id: String,
    pub author_name: String,
    pub author_handle: String,
    pub author_avatar: Option<String>,
    pub title: String,
    pub post_folder_name: Option<String>,
    pub full_text: Option<String>,
    pub r#type: String,
    pub url: String,
    pub preview_url: Option<String>,
    pub filename: String,
    pub selected_variant_url: Option<String>,
    #[serde(default)]
    pub extract_audio: bool,
    pub total_media_in_post: Option<usize>,
}

pub fn sanitize_artist_name(name: &str) -> String {
    let replaced = name
        .replace('(', "[")
        .replace(')', "]")
        .replace('（', "[")
        .replace('）', "]");
    sanitize_filename(&replaced)
}

pub fn detect_platform(url: &str) -> &'static str {
    let u = url.to_lowercase();
    if u.contains("twitter.com") || u.contains("x.com") || u.contains("t.co") {
        "x"
    } else if u.contains("pixiv.net") || u.contains("pximg.net") {
        "pixiv"
    } else if u.contains("tiktok.com") {
        "tiktok"
    } else if u.contains("inkbunny.net") {
        "inkbunny"
    } else if u.contains("furaffinity.net") || u.contains("facdn.net") {
        "furaffinity"
    } else if u.contains("youtube.com") || u.contains("youtu.be") {
        "youtube"
    } else {
        "generic"
    }
}

pub async fn inspect_youtube_or_generic(url: &str, platform: &str) -> Result<Vec<serde_json::Value>, String> {
    let out = Command::new("yt-dlp")
        .args(["-J", "--no-warnings", "--no-playlist", url])
        .output()
        .await
        .map_err(|e| format!("Failed to invoke yt-dlp: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let id = info["id"].as_str().unwrap_or("video");
    let title = info["title"].as_str().unwrap_or("Media");
    let uploader = info["uploader"]
        .as_str()
        .or_else(|| info["channel"].as_str())
        .unwrap_or("Creator");
    let thumb = info["thumbnail"].as_str().unwrap_or("");
    let webpage_url = info["webpage_url"].as_str().unwrap_or(url);
    let desc = info["description"].as_str().unwrap_or("");
    let clean_title = sanitize_filename(title);

    if platform == "youtube" {
        Ok(vec![serde_json::json!({
            "id": format!("youtube_{id}_0"),
            "platform": "youtube",
            "post_id": id,
            "author_name": uploader,
            "author_handle": uploader,
            "title": title.chars().take(120).collect::<String>(),
            "post_folder_name": clean_title,
            "full_text": desc.chars().take(500).collect::<String>(),
            "type": "video",
            "url": webpage_url,
            "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(thumb) },
            "filename": format!("{clean_title}.mp4"),
            "duration": info["duration"],
            "variants": [
                { "quality": "Video (MP4)", "url": "mp4" },
                { "quality": "Audio (MP3)", "url": "mp3" }
            ],
            "selected_variant_url": "mp4",
            "total_media_in_post": 1,
        })])
    } else {
        let dl_url = info["url"].as_str().unwrap_or(webpage_url);
        let ext = info["ext"].as_str().unwrap_or("mp4");
        Ok(vec![serde_json::json!({
            "id": format!("{platform}_{id}"),
            "platform": platform,
            "post_id": id,
            "author_name": uploader,
            "author_handle": uploader,
            "title": title,
            "post_folder_name": clean_title,
            "full_text": desc.chars().take(500).collect::<String>(),
            "type": "video",
            "url": dl_url,
            "preview_url": if thumb.is_empty() { serde_json::Value::Null } else { serde_json::json!(format!("/api/media/proxy?url={}", urlencoding::encode(thumb))) },
            "filename": format!("{clean_title}.{ext}"),
            "duration": info["duration"],
            "variants": [],
            "total_media_in_post": 1,
        })])
    }
}

pub fn resolve_item_rel_folder(
    item: &UnifiedMediaItem,
    folder_mode: &str,
    include_at_symbol: bool,
    post_counts: &HashMap<String, usize>,
) -> std::path::PathBuf {
    let raw_handle = if !item.author_handle.trim().is_empty() {
        item.author_handle.trim()
    } else if !item.author_name.trim().is_empty() {
        item.author_name.trim()
    } else {
        "author"
    }
    .trim_start_matches('@');
    let handle = sanitize_artist_name(raw_handle);
    let author_dir = if include_at_symbol { format!("@{handle}") } else { handle };

    let post_sub = item
        .post_folder_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_filename)
        .unwrap_or_else(|| {
            if item.platform == "pixiv" && !item.title.trim().is_empty() {
                sanitize_filename(&item.title)
            } else {
                sanitize_filename(&item.post_id)
            }
        });

    let is_multi = item.total_media_in_post.unwrap_or(1) > 1
        || post_counts.get(&item.post_id).copied().unwrap_or(0) > 1;

    match folder_mode {
        "flat" => std::path::PathBuf::new(),
        "author" => std::path::PathBuf::from(&author_dir),
        "author_tweet" | "author_post" => std::path::PathBuf::from(&author_dir).join(&post_sub),
        _ => {
            if is_multi {
                std::path::PathBuf::from(&author_dir).join(&post_sub)
            } else {
                std::path::PathBuf::from(&author_dir)
            }
        }
    }
}

async fn send_platform_request(state: &AppState, platform: &str, target: &str) -> reqwest::Result<reqwest::Response> {
    let mut r = state.http.get(target);
    match platform {
        "pixiv" => {
            r = r.header("Referer", "https://www.pixiv.net/");
            if let Ok(Some(ck)) = CookiesRepo::get(&state.pool, "pixiv").await {
                r = r.header("Cookie", ck);
            }
        }
        "furaffinity" => {
            r = r.header("Referer", "https://www.furaffinity.net/");
            if let Ok(Some(ck)) = CookiesRepo::get(&state.pool, "furaffinity").await {
                r = r.header("Cookie", ck);
            }
        }
        "inkbunny" => {
            r = r.header("Referer", "https://inkbunny.net/");
            if let Ok(Some(ck)) = CookiesRepo::get(&state.pool, "inkbunny").await {
                r = r.header("Cookie", ck);
            }
        }
        "tiktok" => {
            r = r.header("Referer", "https://www.tiktok.com/");
        }
        _ => {}
    }
    r.send().await
}

pub async fn fetch_platform_media_bytes(state: &AppState, item: &UnifiedMediaItem, dl_url: &str) -> Option<Vec<u8>> {
    if let Ok(resp) = send_platform_request(state, item.platform.as_str(), dl_url).await {
        if resp.status().is_success() {
            return resp.bytes().await.ok().map(|b| b.to_vec());
        }
        if item.platform == "inkbunny" && dl_url.contains("/files/full/") {
            let fallback = dl_url.replace("/files/full/", "/files/screen/");
            if let Ok(fb) = send_platform_request(state, item.platform.as_str(), &fallback).await {
                if fb.status().is_success() {
                    return fb.bytes().await.ok().map(|b| b.to_vec());
                }
            }
        }
    }
    None
}

async fn download_youtube_item(
    url: &str,
    folder: &std::path::Path,
    clean_fname: &str,
    is_mp3: bool,
) -> Option<std::path::PathBuf> {
    let stem = std::path::Path::new(clean_fname).file_stem().and_then(|s| s.to_str()).unwrap_or("video");
    let out_tmpl = folder.join(format!("{stem}.%(ext)s"));

    let mut cmd = Command::new("yt-dlp");
    cmd.args(["--no-warnings", "--no-playlist", "-o", &out_tmpl.to_string_lossy()]);
    if is_mp3 {
        cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
    } else {
        cmd.args(["-f", "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b", "--merge-output-format", "mp4"]);
    }
    cmd.arg(url);

    let out = cmd.output().await.ok()?;
    if !out.status.success() {
        tracing::warn!(stderr = %String::from_utf8_lossy(&out.stderr), "yt-dlp failed");
        return None;
    }

    let expected = folder.join(format!("{stem}.{}", if is_mp3 { "mp3" } else { "mp4" }));
    if expected.is_file() { Some(expected) } else { None }
}

pub async fn run_unified_download_job(
    st: AppState,
    jid: String,
    items: Vec<UnifiedMediaItem>,
    target_root: std::path::PathBuf,
    folder_mode: String,
    include_at_symbol: bool,
    cancel: Arc<AtomicBool>,
) {
    let total = items.len();
    let mut post_counts = HashMap::new();
    for it in &items {
        *post_counts.entry(it.post_id.clone()).or_insert(0usize) += 1;
    }

    let mut saved = Vec::new();
    let mut success_count = 0usize;
    let mut failed_count = 0usize;
    let mut cancelled = false;

    for (idx, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let rel_folder = resolve_item_rel_folder(item, &folder_mode, include_at_symbol, &post_counts);
        let target_dir = target_root.join(rel_folder);
        let _ = std::fs::create_dir_all(&target_dir);

        let fname = sanitize_filename(&item.filename);
        if let Some(j) = st.download_jobs.write().get_mut(&jid) {
            j.current = idx;
            j.current_file = fname.clone();
            j.message = format!("Downloading {}/{}: {}", idx + 1, total, fname);
            j.saved_path = target_dir.to_string_lossy().to_string();
        }

        let dl_url = if item.platform == "youtube" {
            item.url.as_str()
        } else {
            item.selected_variant_url.as_deref().unwrap_or(&item.url)
        };

        let mut saved_dest: Option<(String, i64)> = None;
        if item.platform == "youtube" {
            let is_mp3 = item.selected_variant_url.as_deref() == Some("mp3")
                || item.extract_audio
                || fname.to_lowercase().ends_with(".mp3");
            if let Some(path) = download_youtube_item(dl_url, &target_dir, &fname, is_mp3).await {
                let sz = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                saved_dest = Some((path.to_string_lossy().to_string(), sz));
            }
        } else if let Some(bytes) = fetch_platform_media_bytes(&st, item, dl_url).await {
            let dest = unique_file_path(&target_dir, &fname);
            if tokio::fs::write(&dest, &bytes).await.is_ok() {
                let mut final_path = dest.clone();
                if item.extract_audio && find_binary("ffmpeg").is_some() {
                    let mp3_path = dest.with_extension("mp3");
                    let status = Command::new("ffmpeg")
                        .args(["-y", "-i", &dest.to_string_lossy(), "-vn", "-ab", "320k", &mp3_path.to_string_lossy()])
                        .status()
                        .await;
                    if status.map(|s| s.success()).unwrap_or(false) {
                        let _ = std::fs::remove_file(&dest);
                        final_path = mp3_path;
                    }
                }
                let sz = std::fs::metadata(&final_path).map(|m| m.len() as i64).unwrap_or(bytes.len() as i64);
                saved_dest = Some((final_path.to_string_lossy().to_string(), sz));
            }
        }

        if let Some((final_str, sz)) = saved_dest {
            success_count += 1;
            let _ = DownloadsRepo::record(&st.pool, &item.platform, &item.author_handle, dl_url, &item.title, &final_str, sz, "completed").await;
            saved.push(final_str);
        } else {
            failed_count += 1;
        }

        if let Some(j) = st.download_jobs.write().get_mut(&jid) {
            j.current = idx + 1;
            j.completed = idx + 1;
            j.success_count = success_count;
            j.failed_count = failed_count;
            j.progress = ((idx + 1) as f64 / total.max(1) as f64) * 100.0;
            j.saved_files = saved.clone();
        }
    }

    if let Some(j) = st.download_jobs.write().get_mut(&jid) {
        let next_status = if cancelled || success_count > 0 || total == 0 { FsmStatus::Idle } else { FsmStatus::Error };
        let reason = if cancelled { "Cancelled by user" } else if next_status == FsmStatus::Idle { "Unified download completed" } else { "All download items failed" };
        transition_status(&format!("unified:{jid}"), &mut j.status, next_status, reason);
        j.progress = 100.0;
        j.current_file.clear();
        j.message = if cancelled {
            format!("Cancelled! Saved {success_count}/{total} files.")
        } else {
            format!("Completed! Downloaded {success_count}/{total} file(s).")
        };
        if next_status == FsmStatus::Error {
            j.error = Some(j.message.clone());
        }
        tracing::info!(job_id = %jid, success_count, failed_count, cancelled, "Unified download finished");
    }
}
