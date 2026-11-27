use crate::error::{AppError, AppResult};
use crate::repositories::{ArtistCategory, ArtistsRepo, SettingsRepo};
use crate::state::AppState;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path as StdPath, PathBuf};
use walkdir::WalkDir;

pub const DEFAULT_IGNORE_FOLDERS: &[&str] = &[
    ".backlog",
    "real",
    "fake",
    "pixiv",
    "downloads",
    "node_modules",
];

pub const VALID_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"];
pub const VALID_VIDEO_EXTS: &[&str] = &["mp4", "webm", "mkv", "mov", "avi", "flv", "m4v", "wmv", "ts"];

#[derive(Clone)]
pub struct TargetFolderIndexEntry {
    pub actual_name: String,
    pub full_path: String,
    pub base_name: String,
    pub aliases: Vec<String>,
    pub search_keys: HashSet<String>,
}

/// Normalize a folder/artist name for comparison (strip leading `@`, trailing `_`, lowercase).
pub fn normalize_name(name: &str) -> String {
    let mut s = name.trim();
    if let Some(rest) = s.strip_prefix('@') {
        s = rest;
    }
    s.trim_end_matches('_').to_lowercase()
}

/// Build the full ignore folder set combining defaults with configured category IDs and folder basenames.
pub fn build_ignore_set(categories: &[ArtistCategory]) -> HashSet<String> {
    let mut ignore: HashSet<String> = DEFAULT_IGNORE_FOLDERS.iter().map(|s| s.to_string()).collect();
    for cat in categories {
        ignore.insert(cat.id.to_lowercase());
        if let Some(name) = StdPath::new(&cat.path).file_name().and_then(|n| n.to_str()) {
            ignore.insert(name.to_lowercase());
        }
    }
    ignore
}

pub fn is_valid_image(p: &StdPath) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| VALID_IMAGE_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_valid_video(p: &StdPath) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| VALID_VIDEO_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn scan_category_index(target_dir_path: &str, ignore: &HashSet<String>) -> Vec<TargetFolderIndexEntry> {
    let target_path = StdPath::new(target_dir_path);
    if !target_path.is_dir() {
        return Vec::new();
    }
    let re_parens = Regex::new(r"\((.*?)\)").unwrap();
    let mut out = Vec::new();

    if let Ok(entries) = std::fs::read_dir(target_path) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if !entry_path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || ignore.contains(&name.to_lowercase()) {
                continue;
            }
            let base_name = re_parens.replace_all(&name, "").trim().to_string();
            let aliases: Vec<String> = re_parens
                .captures_iter(&name)
                .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();

            let mut search_keys = HashSet::new();
            if !base_name.is_empty() {
                search_keys.insert(normalize_name(&base_name));
            }
            for a in &aliases {
                search_keys.insert(normalize_name(a));
            }

            out.push(TargetFolderIndexEntry {
                actual_name: name,
                full_path: entry_path.to_string_lossy().to_string(),
                base_name,
                aliases,
                search_keys,
            });
        }
    }
    out
}

pub fn match_folder_in_index(
    folder_name: &str,
    index: &[TargetFolderIndexEntry],
    custom_aliases: &HashMap<String, String>,
) -> Option<(String, String, String)> {
    let norm = normalize_name(folder_name);

    if let Some(target) = custom_aliases.get(&norm) {
        let target_low = normalize_name(target);
        for info in index {
            if info.actual_name.eq_ignore_ascii_case(target)
                || info.search_keys.iter().any(|k| k == &target_low)
            {
                return Some((
                    info.actual_name.clone(),
                    info.full_path.clone(),
                    "Custom Alias Rule".to_string(),
                ));
            }
        }
    }

    for info in index {
        if !info.base_name.is_empty() && normalize_name(&info.base_name) == norm {
            let reason = if info.actual_name == folder_name {
                "Exact Match"
            } else if info.base_name.eq_ignore_ascii_case(folder_name) {
                "Base Name Match"
            } else {
                "Normalized Base Match"
            };
            return Some((
                info.actual_name.clone(),
                info.full_path.clone(),
                reason.to_string(),
            ));
        }
    }

    for info in index {
        for alias in &info.aliases {
            if normalize_name(alias) == norm {
                return Some((
                    info.actual_name.clone(),
                    info.full_path.clone(),
                    format!("Alias in Parentheses '({alias})'"),
                ));
            }
        }
    }

    for info in index {
        if info.search_keys.contains(&norm) {
            return Some((
                info.actual_name.clone(),
                info.full_path.clone(),
                "Search Key Match".to_string(),
            ));
        }
    }

    None
}

/// Count all files and subdirectories inside `folder_path`.
pub fn count_folder_contents(folder_path: &StdPath) -> (usize, usize) {
    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    for entry in WalkDir::new(folder_path).min_depth(1).into_iter().flatten() {
        let ft = entry.file_type();
        if ft.is_file() {
            file_count += 1;
        } else if ft.is_dir() {
            dir_count += 1;
        }
    }
    (file_count, dir_count)
}

/// Find the first previewable media file in `folder_path` (images take precedence over videos; max depth 4).
pub fn find_folder_media(folder_path: &StdPath) -> (Option<PathBuf>, bool) {
    if !folder_path.is_dir() {
        return (None, false);
    }

    if let Ok(entries) = std::fs::read_dir(folder_path) {
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort_by_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
        for p in &children {
            if p.is_file() && is_valid_image(p) {
                return (Some(p.canonicalize().unwrap_or_else(|_| p.clone())), false);
            }
        }
        for p in &children {
            if p.is_file() && is_valid_video(p) {
                return (Some(p.canonicalize().unwrap_or_else(|_| p.clone())), true);
            }
        }
    }

    let mut first_video: Option<PathBuf> = None;
    for entry in WalkDir::new(folder_path)
        .max_depth(4)
        .sort_by_file_name()
        .into_iter()
        .flatten()
    {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        if is_valid_image(p) {
            return (Some(p.canonicalize().unwrap_or_else(|_| p.to_path_buf())), false);
        }
        if first_video.is_none() && is_valid_video(p) {
            first_video = Some(p.canonicalize().unwrap_or_else(|_| p.to_path_buf()));
        }
    }

    match first_video {
        Some(v) => (Some(v), true),
        None => (None, false),
    }
}

pub fn thumb_cache_dir() -> PathBuf {
    PathBuf::from("data").join("thumbs")
}

/// Generate or retrieve a cached JPEG thumbnail for a video file keyed by canonical path, mtime, and size.
pub async fn get_or_create_video_thumbnail(video_path: &StdPath) -> AppResult<PathBuf> {
    let meta = std::fs::metadata(video_path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key_input = format!("{}_{}_{}", video_path.to_string_lossy(), mtime, meta.len());
    let mut hasher = Sha256::new();
    hasher.update(key_input.as_bytes());
    let hash = hex::encode(hasher.finalize());

    let cache_dir = thumb_cache_dir();
    let _ = std::fs::create_dir_all(&cache_dir);
    let cache_file = cache_dir.join(format!("{hash}.jpg"));

    if cache_file.is_file() && std::fs::metadata(&cache_file).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(cache_file);
    }

    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            "00:00:00.5",
            "-i",
            &video_path.to_string_lossy(),
            "-vframes",
            "1",
            "-vf",
            "scale=min(640\\,iw):-2",
            "-q:v",
            "3",
            &cache_file.to_string_lossy(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await;

    if status.map(|s| !s.success()).unwrap_or(true) || !cache_file.is_file() {
        return Err(AppError::NotFound("Failed to extract video thumbnail".to_string()));
    }
    Ok(cache_file)
}

pub async fn ensure_allowed_path(state: &AppState, raw_path: &str, include_thumbs: bool) -> AppResult<PathBuf> {
    let p = PathBuf::from(raw_path)
        .canonicalize()
        .map_err(|_| AppError::NotFound("File not found".to_string()))?;

    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    if let Ok(canon_proc) = proc_dir.canonicalize() {
        if p.starts_with(&canon_proc) {
            return Ok(p);
        }
    }
    if include_thumbs {
        let _ = std::fs::create_dir_all(thumb_cache_dir());
        if let Ok(canon_cache) = thumb_cache_dir().canonicalize() {
            if p.starts_with(&canon_cache) {
                return Ok(p);
            }
        }
    }
    for cat in ArtistsRepo::list_categories(&state.pool).await? {
        if let Ok(canon_cat) = PathBuf::from(&cat.path).canonicalize() {
            if p.starts_with(&canon_cat) {
                return Ok(p);
            }
        }
    }
    Err(AppError::BadRequest(
        "Access denied: path is outside allowed directories".to_string(),
    ))
}

/// Recursively move files and folders, merging existing directories without overwriting collisions.
pub fn move_recursive(src: &StdPath, dst: &StdPath, logs: &mut Vec<String>) {
    if src.is_file() {
        if dst.exists() {
            logs.push(format!(
                "[SKIP Collision] File already exists: {}",
                dst.file_name().unwrap_or_default().to_string_lossy()
            ));
        } else {
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::rename(src, dst) {
                Ok(_) => logs.push(format!(
                    "[MOVED File] {} -> {}",
                    src.file_name().unwrap_or_default().to_string_lossy(),
                    dst.parent()
                        .and_then(|p| p.file_name())
                        .unwrap_or_default()
                        .to_string_lossy()
                )),
                Err(_) => {
                    if std::fs::copy(src, dst).is_ok() {
                        let _ = std::fs::remove_file(src);
                        logs.push(format!(
                            "[MOVED File] {} -> {}",
                            src.file_name().unwrap_or_default().to_string_lossy(),
                            dst.parent()
                                .and_then(|p| p.file_name())
                                .unwrap_or_default()
                                .to_string_lossy()
                        ));
                    }
                }
            }
        }
    } else if src.is_dir() {
        if !dst.exists() {
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::rename(src, dst).is_ok() {
                logs.push(format!(
                    "[MOVED Folder] {} -> {}",
                    src.file_name().unwrap_or_default().to_string_lossy(),
                    dst.to_string_lossy()
                ));
                return;
            }
        }
        logs.push(format!(
            "[MERGING Folder] {} -> {}",
            src.file_name().unwrap_or_default().to_string_lossy(),
            dst.file_name().unwrap_or_default().to_string_lossy()
        ));
        let _ = std::fs::create_dir_all(dst);
        if let Ok(entries) = std::fs::read_dir(src) {
            for e in entries.flatten() {
                let sub = e.file_name();
                move_recursive(&src.join(&sub), &dst.join(&sub), logs);
            }
        }
        if std::fs::read_dir(src).map(|mut d| d.next().is_none()).unwrap_or(false) {
            let _ = std::fs::remove_dir(src);
        }
    }
}

pub fn collect_folder_media_items(target: &StdPath) -> Vec<serde_json::Value> {
    let mut images = Vec::new();
    for entry in WalkDir::new(target)
        .max_depth(4)
        .sort_by_file_name()
        .into_iter()
        .flatten()
    {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_img = is_valid_image(p);
        let is_vid = is_valid_video(p);
        if is_img || is_vid {
            let full_str = p.to_string_lossy().to_string();
            let enc = urlencoding::encode(&full_str);
            let rel = p.strip_prefix(target).unwrap_or(p).to_string_lossy().to_string();
            images.push(serde_json::json!({
                "name": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                "relative_path": rel,
                "url": format!("/api/artists/thumbnail?path={enc}"),
                "is_video": is_vid,
                "stream_url": if is_vid { Some(format!("/api/artists/stream?path={enc}")) } else { None },
            }));
            if images.len() >= 50 {
                break;
            }
        }
    }
    images
}

pub struct MovePlanInput {
    pub source_folder: String,
    pub category_id: String,
    pub target_folder: Option<String>,
    pub action: String,
}

pub fn execute_moves_batch(
    proc_dir: &StdPath,
    categories: &HashMap<String, ArtistCategory>,
    moves: &[MovePlanInput],
    dry_run: bool,
) -> AppResult<(usize, usize, Vec<String>)> {
    let mut logs = Vec::new();
    let mut actions_performed = 0usize;
    let mut skipped_count = 0usize;

    for item in moves {
        if item.action == "skip" {
            skipped_count += 1;
            logs.push(format!("[SKIP] Ignored folder '{}'", item.source_folder));
            continue;
        }
        let Some(cat) = categories.get(&item.category_id.trim().to_lowercase()) else {
            logs.push(format!(
                "[ERROR] Category '{}' not found for folder '{}'",
                item.category_id, item.source_folder
            ));
            continue;
        };
        let cat_base = PathBuf::from(&cat.path);
        if !dry_run && !cat_base.exists() {
            if let Err(e) = std::fs::create_dir_all(&cat_base) {
                logs.push(format!(
                    "[ERROR] Target directory '{}' cannot be created: {e}",
                    cat.path
                ));
                continue;
            }
        }

        let src_folder = proc_dir.join(&item.source_folder);
        if !src_folder.exists() {
            logs.push(format!("[WARN] Source folder no longer exists: {}", item.source_folder));
            continue;
        }
        let target_name = item
            .target_folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&item.source_folder);
        let dst_folder = cat_base.join(target_name);

        if dry_run {
            actions_performed += 1;
            logs.push(format!(
                "[DRY RUN] Would move '{}' -> '{}' / '{}' ({})",
                item.source_folder,
                cat.name,
                target_name,
                dst_folder.to_string_lossy()
            ));
        } else {
            std::fs::create_dir_all(&dst_folder)?;
            if let Ok(entries) = std::fs::read_dir(&src_folder) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    move_recursive(&src_folder.join(&name), &dst_folder.join(&name), &mut logs);
                }
            }
            if std::fs::read_dir(&src_folder).map(|mut d| d.next().is_none()).unwrap_or(false) {
                let _ = std::fs::remove_dir(&src_folder);
                logs.push(format!("[CLEANUP] Removed empty folder '{}'", item.source_folder));
            }
            actions_performed += 1;
        }
    }

    Ok((actions_performed, skipped_count, logs))
}
