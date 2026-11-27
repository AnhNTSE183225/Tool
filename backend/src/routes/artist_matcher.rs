use crate::error::{AppError, AppResult};
use crate::repositories::{ArtistAlias, ArtistCategory, ArtistsRepo, SettingsRepo};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{delete, get, post},
    Json, Router,
};
use regex::Regex;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path as StdPath, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;
use walkdir::WalkDir;

const DEFAULT_IGNORE_FOLDERS: &[&str] = &[
    "optimized",
    "processing",
    "thumbnails",
    ".thumbnails",
    "temp",
    "tmp",
];

const VALID_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"];
const VALID_VIDEO_EXTS: &[&str] = &["mp4", "webm", "mov", "mkv", "avi", "m4v"];

#[derive(Debug, Deserialize)]
pub struct UpdateConfigRequest {
    pub processing_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CategoryRequest {
    pub id: String,
    pub name: String,
    pub path: String,
    pub sort_order: Option<i64>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AliasRequest {
    pub source_name: String,
    pub target_folder: String,
    pub category_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MoveItemRequest {
    pub source_folder: String,
    pub category_id: String,
    pub target_folder: Option<String>,
    #[serde(default = "default_action")]
    pub action: String,
}

fn default_action() -> String {
    "move".to_string()
}

#[derive(Debug, Deserialize)]
pub struct ProcessRequest {
    pub moves: Vec<MoveItemRequest>,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct FolderQuery {
    pub folder: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/artists/config", get(get_matcher_config).post(update_matcher_config))
        .route("/api/artists/category", post(upsert_category))
        .route("/api/artists/category/{category_id}", delete(remove_category))
        .route("/api/artists/alias", post(upsert_alias))
        .route("/api/artists/alias/{source_name}", delete(remove_alias))
        .route("/api/artists/target-folders/{category_id}", get(list_target_folders))
        .route("/api/artists/scan", get(scan_processing_dir))
        .route("/api/artists/thumbnail", get(get_thumbnail))
        .route("/api/artists/stream", get(stream_media))
        .route("/api/artists/folder-images", get(list_folder_images))
        .route("/api/artists/process", post(execute_moves))
}

fn normalize_name(name: &str) -> String {
    let mut s = name.trim();
    if let Some(rest) = s.strip_prefix('@') {
        s = rest;
    }
    s.trim_end_matches('_').to_lowercase()
}

#[derive(Clone)]
struct TargetFolderIndexEntry {
    actual_name: String,
    base_name: String,
    aliases: Vec<String>,
    search_keys: HashSet<String>,
}

fn scan_category_index(target_dir_path: &str, ignore: &HashSet<String>) -> Vec<TargetFolderIndexEntry> {
    let target_path = StdPath::new(target_dir_path);
    if !target_path.is_dir() {
        return Vec::new();
    }
    let re_parens = Regex::new(r"\((.*?)\)").unwrap();
    let mut out = Vec::new();

    if let Ok(entries) = std::fs::read_dir(target_path) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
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
                base_name,
                aliases,
                search_keys,
            });
        }
    }
    out
}

fn match_folder_in_index(
    folder_name: &str,
    index: &[TargetFolderIndexEntry],
    custom_aliases: &HashMap<String, String>,
) -> Option<(String, String)> {
    let norm = normalize_name(folder_name);

    if let Some(target) = custom_aliases.get(&norm) {
        let target_low = target.to_lowercase();
        for info in index {
            if info.actual_name.to_lowercase() == target_low
                || info.search_keys.iter().any(|k| k == &target_low)
            {
                return Some((info.actual_name.clone(), "Custom Alias Rule".to_string()));
            }
        }
    }

    for info in index {
        if normalize_name(&info.base_name) == norm {
            let reason = if info.actual_name == folder_name {
                "Exact Match"
            } else if info.base_name.eq_ignore_ascii_case(folder_name) {
                "Base Name Match"
            } else {
                "Normalized Base Match"
            };
            return Some((info.actual_name.clone(), reason.to_string()));
        }
    }

    for info in index {
        for alias in &info.aliases {
            if normalize_name(alias) == norm {
                return Some((
                    info.actual_name.clone(),
                    format!("Alias in Parentheses '({alias})'"),
                ));
            }
        }
    }

    for info in index {
        if info.search_keys.contains(&norm) {
            return Some((info.actual_name.clone(), "Search Key Match".to_string()));
        }
    }

    None
}

fn is_valid_image(p: &StdPath) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| VALID_IMAGE_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_valid_video(p: &StdPath) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| VALID_VIDEO_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn find_folder_media(folder_path: &StdPath) -> (Option<PathBuf>, bool, usize) {
    let mut first_image: Option<PathBuf> = None;
    let mut first_video: Option<PathBuf> = None;
    let mut count = 0usize;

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
            count += 1;
            if first_image.is_none() {
                first_image = Some(p.to_path_buf());
            }
        } else if is_valid_video(p) {
            count += 1;
            if first_video.is_none() {
                first_video = Some(p.to_path_buf());
            }
        }
    }

    if let Some(img) = first_image {
        (Some(img), false, count)
    } else if let Some(vid) = first_video {
        (Some(vid), true, count)
    } else {
        (None, false, 0)
    }
}

async fn get_matcher_config(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let categories = ArtistsRepo::list_categories(&state.pool).await?;
    let aliases = ArtistsRepo::list_aliases(&state.pool).await?;

    let cats_json: Vec<serde_json::Value> = categories
        .into_iter()
        .map(|c| {
            let exists = StdPath::new(&c.path).is_dir();
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "path": c.path,
                "sort_order": c.sort_order,
                "color": c.color,
                "exists": exists,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "processing_dir": proc_dir.to_string_lossy().to_string(),
        "processing_dir_exists": proc_dir.is_dir(),
        "categories": cats_json,
        "aliases": aliases,
        "ignore_folders": DEFAULT_IGNORE_FOLDERS,
    })))
}

async fn update_matcher_config(
    State(state): State<AppState>,
    Json(req): Json<UpdateConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if let Some(dir) = req.processing_dir {
        let p = PathBuf::from(dir.trim());
        std::fs::create_dir_all(&p)?;
        let s = p.to_string_lossy().to_string();
        SettingsRepo::set(&state.pool, "processing_dir", &s).await?;
        return Ok(Json(serde_json::json!({ "success": true, "processing_dir": s })));
    }
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn upsert_category(
    State(state): State<AppState>,
    Json(req): Json<CategoryRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.id.trim().is_empty() || req.name.trim().is_empty() || req.path.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Category id, name, and path are required.".to_string(),
        ));
    }
    let cat = ArtistCategory {
        id: req.id.trim().to_lowercase(),
        name: req.name.trim().to_string(),
        path: req.path.trim().to_string(),
        sort_order: req.sort_order.unwrap_or(0),
        color: req.color.unwrap_or_else(|| "blue".to_string()),
    };
    ArtistsRepo::upsert_category(&state.pool, &cat).await?;
    Ok(Json(serde_json::json!({ "success": true, "category": cat })))
}

async fn remove_category(
    State(state): State<AppState>,
    Path(category_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    ArtistsRepo::delete_category(&state.pool, &category_id).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn upsert_alias(
    State(state): State<AppState>,
    Json(req): Json<AliasRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.source_name.trim().is_empty() || req.target_folder.trim().is_empty() {
        return Err(AppError::BadRequest(
            "source_name and target_folder are required.".to_string(),
        ));
    }
    let alias = ArtistAlias {
        source_name: normalize_name(&req.source_name),
        target_folder: req.target_folder.trim().to_string(),
        category_id: req.category_id.unwrap_or_else(|| "fake".to_string()),
    };
    ArtistsRepo::upsert_alias(&state.pool, &alias).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn remove_alias(
    State(state): State<AppState>,
    Path(source_name): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    ArtistsRepo::delete_alias(&state.pool, &source_name).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn list_target_folders(
    State(state): State<AppState>,
    Path(category_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let cats = ArtistsRepo::list_categories(&state.pool).await?;
    let cat = cats
        .into_iter()
        .find(|c| c.id.eq_ignore_ascii_case(category_id.trim()))
        .ok_or_else(|| AppError::NotFound(format!("Category '{category_id}' not found.")))?;

    let target_path = StdPath::new(&cat.path);
    if !target_path.exists() {
        return Ok(Json(serde_json::json!({ "category_id": category_id, "folders": [] })));
    }

    let mut folders = Vec::new();
    for entry in std::fs::read_dir(target_path)? {
        if let Ok(e) = entry {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.starts_with('.') {
                    folders.push(name);
                }
            }
        }
    }
    folders.sort_by_key(|a| a.to_lowercase());
    Ok(Json(serde_json::json!({ "category_id": category_id, "folders": folders })))
}

async fn scan_processing_dir(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let categories = ArtistsRepo::list_categories(&state.pool).await?;
    let aliases = ArtistsRepo::list_aliases(&state.pool).await?;

    let ignore: HashSet<String> = DEFAULT_IGNORE_FOLDERS.iter().map(|s| s.to_string()).collect();

    let mut alias_by_cat: HashMap<String, HashMap<String, String>> = HashMap::new();
    for a in aliases {
        alias_by_cat
            .entry(a.category_id.clone())
            .or_default()
            .insert(normalize_name(&a.source_name), a.target_folder);
    }

    let cat_indices: Vec<(ArtistCategory, Vec<TargetFolderIndexEntry>)> = categories
        .iter()
        .map(|c| (c.clone(), scan_category_index(&c.path, &ignore)))
        .collect();

    let mut items = Vec::new();
    if proc_dir.is_dir() {
        let mut dir_names: Vec<String> = std::fs::read_dir(&proc_dir)?
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| !n.starts_with('.') && !ignore.contains(&n.to_lowercase()))
            .collect();
        dir_names.sort_by_key(|a| a.to_lowercase());

        for name in dir_names {
            let folder_path = proc_dir.join(&name);
            let (thumb_path, is_video, file_count) = find_folder_media(&folder_path);

            let mut matched_cat: Option<String> = None;
            let mut matched_target: Option<String> = None;
            let mut match_reason: Option<String> = None;

            for (cat, idx) in &cat_indices {
                let empty = HashMap::new();
                let cat_aliases = alias_by_cat.get(&cat.id).unwrap_or(&empty);
                if let Some((target, reason)) = match_folder_in_index(&name, idx, cat_aliases) {
                    matched_cat = Some(cat.id.clone());
                    matched_target = Some(target);
                    match_reason = Some(reason);
                    break;
                }
            }

            let encoded = thumb_path
                .as_ref()
                .map(|p| urlencoding::encode(&p.to_string_lossy()).to_string());

            items.push(serde_json::json!({
                "source_folder": name,
                "source_path": folder_path.to_string_lossy().to_string(),
                "file_count": file_count,
                "thumbnail_url": encoded.as_ref().map(|e| format!("/api/artists/thumbnail?path={e}")),
                "is_video": is_video,
                "stream_url": if is_video { encoded.as_ref().map(|e| format!("/api/artists/stream?path={e}")) } else { None },
                "matched": matched_target.is_some(),
                "category_id": matched_cat,
                "target_folder": matched_target,
                "match_reason": match_reason,
            }));
        }
    }

    Ok(Json(serde_json::json!({
        "processing_dir": proc_dir.to_string_lossy().to_string(),
        "items": items,
        "total": items.len(),
    })))
}

async fn ensure_allowed_path(state: &AppState, raw_path: &str) -> AppResult<PathBuf> {
    let p = PathBuf::from(raw_path).canonicalize().map_err(|_| {
        AppError::NotFound("File not found".to_string())
    })?;
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    if let Ok(canon_proc) = proc_dir.canonicalize() {
        if p.starts_with(&canon_proc) {
            return Ok(p);
        }
    }
    for cat in ArtistsRepo::list_categories(&state.pool).await? {
        if let Ok(canon_cat) = PathBuf::from(&cat.path).canonicalize() {
            if p.starts_with(&canon_cat) {
                return Ok(p);
            }
        }
    }
    Err(AppError::BadRequest("Access denied outside configured directories".to_string()))
}

async fn get_thumbnail(
    State(state): State<AppState>,
    Query(q): Query<PathQuery>,
) -> AppResult<Response> {
    let p = ensure_allowed_path(&state, &q.path).await?;
    if !p.is_file() {
        return Err(AppError::NotFound("Thumbnail source not found".to_string()));
    }

    let serve_path = if is_valid_video(&p) {
        let mut hasher = Sha256::new();
        hasher.update(p.to_string_lossy().as_bytes());
        let hash = hex::encode(hasher.finalize());
        let cache_dir = PathBuf::from("data").join("thumbs");
        let _ = std::fs::create_dir_all(&cache_dir);
        let cache_file = cache_dir.join(format!("{hash}.jpg"));
        if !cache_file.is_file() {
            let status = tokio::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-ss",
                    "00:00:01",
                    "-i",
                    &p.to_string_lossy(),
                    "-vframes",
                    "1",
                    "-vf",
                    "scale=480:-2",
                    "-q:v",
                    "4",
                    &cache_file.to_string_lossy(),
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await;
            if status.map(|s| !s.success()).unwrap_or(true) || !cache_file.is_file() {
                return Err(AppError::NotFound("Failed to extract video thumbnail".to_string()));
            }
        }
        cache_file
    } else {
        p
    };

    let bytes = tokio::fs::read(&serve_path).await?;
    let mime = mime_guess::from_path(&serve_path)
        .first_or_octet_stream()
        .to_string();

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(bytes))
        .unwrap())
}

async fn stream_media(
    State(state): State<AppState>,
    Query(q): Query<PathQuery>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let p = ensure_allowed_path(&state, &q.path).await?;
    let mut file = tokio::fs::File::open(&p).await?;
    let file_size = file.metadata().await?.len();
    let mime = mime_guess::from_path(&p)
        .first_or_octet_stream()
        .to_string();

    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some(spec) = range_hdr.strip_prefix("bytes=") {
            let parts: Vec<&str> = spec.split('-').collect();
            let start = parts.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let end = parts
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or_else(|| file_size.saturating_sub(1))
                .min(file_size.saturating_sub(1));
            if start <= end && start < file_size {
                let len = end - start + 1;
                file.seek(std::io::SeekFrom::Start(start)).await?;
                let stream = ReaderStream::new(file.take(len));
                return Ok(Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, len.to_string())
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{file_size}"))
                    .body(Body::from_stream(stream))
                    .unwrap());
            }
        }
    }

    let stream = ReaderStream::new(file);
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, file_size.to_string())
        .body(Body::from_stream(stream))
        .unwrap())
}

async fn list_folder_images(
    State(state): State<AppState>,
    Query(q): Query<FolderQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let canon_proc = proc_dir
        .canonicalize()
        .map_err(|_| AppError::NotFound("Processing directory not found".to_string()))?;
    let target = canon_proc
        .join(&q.folder)
        .canonicalize()
        .map_err(|_| AppError::NotFound("Folder not found".to_string()))?;
    if !target.starts_with(&canon_proc) {
        return Err(AppError::BadRequest("Access denied".to_string()));
    }

    let mut images = Vec::new();
    for entry in WalkDir::new(&target)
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
            let rel = p
                .strip_prefix(&target)
                .unwrap_or(p)
                .to_string_lossy()
                .to_string();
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

    Ok(Json(serde_json::json!({
        "folder": q.folder,
        "images": images,
        "total": images.len(),
    })))
}

fn move_recursive(src: &StdPath, dst: &StdPath, logs: &mut Vec<String>) {
    if src.is_file() {
        if dst.exists() {
            logs.push(format!("[SKIP Collision] File already exists: {}", dst.file_name().unwrap_or_default().to_string_lossy()));
        } else {
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::rename(src, dst) {
                Ok(_) => logs.push(format!("[MOVED File] {} -> {}", src.file_name().unwrap_or_default().to_string_lossy(), dst.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy())),
                Err(_) => {
                    if std::fs::copy(src, dst).is_ok() {
                        let _ = std::fs::remove_file(src);
                        logs.push(format!("[MOVED File] {}", src.file_name().unwrap_or_default().to_string_lossy()));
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
                logs.push(format!("[MOVED Folder] {} -> {}", src.file_name().unwrap_or_default().to_string_lossy(), dst.to_string_lossy()));
                return;
            }
        }
        let _ = std::fs::create_dir_all(dst);
        if let Ok(entries) = std::fs::read_dir(src) {
            for e in entries.flatten() {
                let sub = e.file_name();
                move_recursive(&src.join(&sub), &dst.join(&sub), logs);
            }
        }
        let _ = std::fs::remove_dir(src);
    }
}

async fn execute_moves(
    State(state): State<AppState>,
    Json(req): Json<ProcessRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let categories: HashMap<String, ArtistCategory> = ArtistsRepo::list_categories(&state.pool)
        .await?
        .into_iter()
        .map(|c| (c.id.to_lowercase(), c))
        .collect();

    let mut logs = Vec::new();
    let mut actions_performed = 0usize;
    let mut skipped_count = 0usize;

    for item in req.moves {
        if item.action == "skip" {
            skipped_count += 1;
            logs.push(format!("[SKIP] Ignored folder '{}'", item.source_folder));
            continue;
        }
        let Some(cat) = categories.get(&item.category_id.trim().to_lowercase()) else {
            logs.push(format!("[ERROR] Category '{}' not found", item.category_id));
            continue;
        };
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
        let dst_folder = PathBuf::from(&cat.path).join(target_name);

        if req.dry_run {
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

    Ok(Json(serde_json::json!({
        "success": true,
        "dry_run": req.dry_run,
        "processed_folders": actions_performed,
        "skipped_folders": skipped_count,
        "logs": logs,
    })))
}
