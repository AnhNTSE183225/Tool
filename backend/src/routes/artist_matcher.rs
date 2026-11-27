use crate::error::{AppError, AppResult};
use crate::repositories::{ArtistAlias, ArtistCategory, ArtistsRepo, SettingsRepo};
use crate::services::artist_matcher_service::{
    build_ignore_set, collect_folder_media_items, count_folder_contents, ensure_allowed_path,
    execute_moves_batch, find_folder_media, get_or_create_video_thumbnail, is_valid_video,
    match_folder_in_index, normalize_name, scan_category_index, MovePlanInput,
    TargetFolderIndexEntry, DEFAULT_IGNORE_FOLDERS,
};
use crate::services::pick_folder_native;
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{delete, get, post},
    Json, Router,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path as StdPath, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

#[derive(Debug, Deserialize)]
pub struct UpdateConfigRequest {
    pub processing_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BrowseFolderRequest {
    pub initial_dir: Option<String>,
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
        .route("/api/artists/browse-folder", post(browse_folder))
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

fn enrich_categories(categories: &[ArtistCategory]) -> Vec<serde_json::Value> {
    categories
        .iter()
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "path": c.path,
                "sort_order": c.sort_order,
                "color": c.color,
                "exists": StdPath::new(&c.path).is_dir(),
            })
        })
        .collect()
}

async fn get_matcher_config(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let categories = ArtistsRepo::list_categories(&state.pool).await?;
    let aliases = ArtistsRepo::list_aliases(&state.pool).await?;

    Ok(Json(serde_json::json!({
        "processing_dir": proc_dir.to_string_lossy().to_string(),
        "processing_dir_exists": proc_dir.is_dir(),
        "categories": enrich_categories(&categories),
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

async fn browse_folder(
    State(state): State<AppState>,
    body: Option<Json<BrowseFolderRequest>>,
) -> Json<serde_json::Value> {
    let fallback = SettingsRepo::get_processing_dir(&state.pool).await;
    let init = body
        .and_then(|b| b.0.initial_dir)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string_lossy().to_string());

    if let Some(picked) = pick_folder_native(&init).await {
        Json(serde_json::json!({ "success": true, "path": picked }))
    } else {
        Json(serde_json::json!({ "success": false, "path": "" }))
    }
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
    let proc_str = proc_dir.to_string_lossy().to_string();
    if !proc_dir.is_dir() {
        return Ok(Json(serde_json::json!({
            "success": false,
            "error": format!("Processing directory does not exist: {proc_str}"),
            "processing_dir": proc_str,
            "processing_dir_exists": false,
            "folders": [],
            "total_folders": 0,
            "total_files": 0,
        })));
    }

    let categories = ArtistsRepo::list_categories(&state.pool).await?;
    let aliases = ArtistsRepo::list_aliases(&state.pool).await?;
    let ignore = build_ignore_set(&categories);

    let mut global_aliases: HashMap<String, String> = HashMap::new();
    for a in aliases {
        global_aliases.insert(normalize_name(&a.source_name), a.target_folder);
    }

    let cat_indices: Vec<(ArtistCategory, Vec<TargetFolderIndexEntry>)> = categories
        .iter()
        .map(|c| (c.clone(), scan_category_index(&c.path, &ignore)))
        .collect();

    let mut dir_names: Vec<String> = std::fs::read_dir(&proc_dir)?
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| !n.starts_with('.') && !ignore.contains(&n.to_lowercase()))
        .collect();
    dir_names.sort_by_key(|a| a.to_lowercase());

    let default_cat = categories
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case("fake"))
        .or_else(|| categories.first())
        .map(|c| c.id.clone())
        .unwrap_or_else(|| "fake".to_string());

    let mut folders = Vec::new();
    let mut total_files_all = 0usize;

    for name in dir_names {
        let folder_path = proc_dir.join(&name);
        let (file_count, dir_count) = count_folder_contents(&folder_path);
        total_files_all += file_count;

        let (media_path, is_video) = find_folder_media(&folder_path);
        let encoded = media_path
            .as_ref()
            .map(|p| urlencoding::encode(&p.to_string_lossy()).to_string());

        let mut all_matches = Vec::new();
        for (cat, idx) in &cat_indices {
            if let Some((target_folder, target_path, match_type)) =
                match_folder_in_index(&name, idx, &global_aliases)
            {
                all_matches.push(serde_json::json!({
                    "category_id": cat.id,
                    "category_name": cat.name,
                    "target_folder": target_folder,
                    "target_path": target_path,
                    "match_type": match_type,
                }));
            }
        }

        let is_matched = !all_matches.is_empty();
        let suggested_category = all_matches
            .first()
            .and_then(|m| m["category_id"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| default_cat.clone());
        let matched_target_folder = all_matches
            .first()
            .and_then(|m| m["target_folder"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| name.clone());
        let match_type = all_matches
            .first()
            .and_then(|m| m["match_type"].as_str())
            .unwrap_or("Unmatched (New Artist)")
            .to_string();

        folders.push(serde_json::json!({
            "source_folder": name,
            "source_path": folder_path.to_string_lossy().to_string(),
            "thumbnail_url": encoded.as_ref().map(|e| format!("/api/artists/thumbnail?path={e}")),
            "thumbnail_name": media_path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()),
            "is_video": is_video,
            "media_path": media_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "stream_url": if is_video { encoded.as_ref().map(|e| format!("/api/artists/stream?path={e}")) } else { None },
            "file_count": file_count,
            "dir_count": dir_count,
            "is_matched": is_matched,
            "suggested_category": suggested_category,
            "matched_target_folder": matched_target_folder,
            "match_type": match_type,
            "all_matches": all_matches,
        }));
    }

    tracing::info!(
        processing_dir = %proc_str,
        total_folders = folders.len(),
        total_files = total_files_all,
        "Artist sorter scan completed"
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "processing_dir": proc_str,
        "processing_dir_exists": true,
        "folders": folders,
        "total_folders": folders.len(),
        "total_files": total_files_all,
        "categories": enrich_categories(&categories),
    })))
}

async fn get_thumbnail(
    State(state): State<AppState>,
    Query(q): Query<PathQuery>,
) -> AppResult<Response> {
    let p = ensure_allowed_path(&state, &q.path, true).await?;
    if !p.is_file() {
        return Err(AppError::NotFound("Thumbnail source not found".to_string()));
    }
    let serve_path = if is_valid_video(&p) {
        get_or_create_video_thumbnail(&p).await?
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
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap())
}

async fn stream_media(
    State(state): State<AppState>,
    Query(q): Query<PathQuery>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let p = ensure_allowed_path(&state, &q.path, false).await?;
    let mut file = tokio::fs::File::open(&p).await?;
    let file_size = file.metadata().await?.len();
    let mime = mime_guess::from_path(&p).first_or_octet_stream().to_string();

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
                return Ok(Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, len.to_string())
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{file_size}"))
                    .body(Body::from_stream(ReaderStream::new(file.take(len))))
                    .unwrap());
            }
        }
    }

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, file_size.to_string())
        .body(Body::from_stream(ReaderStream::new(file)))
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

    let images = collect_folder_media_items(&target);
    Ok(Json(serde_json::json!({
        "folder": q.folder,
        "images": images,
        "total": images.len(),
    })))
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

    let plans: Vec<MovePlanInput> = req
        .moves
        .into_iter()
        .map(|m| MovePlanInput {
            source_folder: m.source_folder,
            category_id: m.category_id,
            target_folder: m.target_folder,
            action: m.action,
        })
        .collect();

    let (processed, skipped, logs) =
        execute_moves_batch(&proc_dir, &categories, &plans, req.dry_run)?;

    tracing::info!(
        dry_run = req.dry_run,
        processed,
        skipped,
        "Artist sorter process completed"
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "dry_run": req.dry_run,
        "processed_folders": processed,
        "skipped_folders": skipped,
        "logs": logs,
    })))
}
