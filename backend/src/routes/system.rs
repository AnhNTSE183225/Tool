use crate::error::{AppError, AppResult};
use crate::repositories::{default_downloads_dir, SettingsRepo};
use crate::services::{open_in_explorer, pick_folder_native};
use crate::state::AppState;
use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
pub struct SetDirRequest {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct OpenFolderRequest {
    pub path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DirResponse {
    pub current: String,
    pub default: String,
    pub is_default: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/system/download-dir", get(get_download_dir).post(set_download_dir))
        .route("/api/system/reset-download-dir", post(reset_download_dir))
        .route("/api/system/browse-folder", post(browse_folder))
        .route("/api/system/open-folder", post(open_folder))
}

async fn get_download_dir(State(state): State<AppState>) -> AppResult<Json<DirResponse>> {
    let current = SettingsRepo::get_download_dir(&state.pool).await.0;
    let default = default_downloads_dir();
    Ok(Json(DirResponse {
        current: current.to_string_lossy().to_string(),
        default: default.to_string_lossy().to_string(),
        is_default: current == default,
    }))
}

async fn set_download_dir(
    State(state): State<AppState>,
    Json(req): Json<SetDirRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let trimmed = req.path.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Path cannot be empty".to_string()));
    }
    let p = PathBuf::from(trimmed);
    std::fs::create_dir_all(&p)?;
    let canonical = p.canonicalize().unwrap_or(p);
    let current_str = canonical.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    SettingsRepo::set(&state.pool, "download_dir", &current_str).await?;
    let default = default_downloads_dir();

    Ok(Json(serde_json::json!({
        "success": true,
        "current": current_str,
        "is_default": PathBuf::from(&current_str) == default,
    })))
}

async fn reset_download_dir(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let default = default_downloads_dir();
    let default_str = default.to_string_lossy().to_string();
    SettingsRepo::set(&state.pool, "download_dir", &default_str).await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "current": default_str,
        "is_default": true,
    })))
}

async fn browse_folder(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let current = SettingsRepo::get_download_dir(&state.pool).await.0;
    let current_str = current.to_string_lossy().to_string();
    let default = default_downloads_dir();

    if let Some(selected) = pick_folder_native(&current_str).await {
        SettingsRepo::set(&state.pool, "download_dir", &selected).await?;
        Ok(Json(serde_json::json!({
            "success": true,
            "selected": selected,
            "current": selected,
            "is_default": PathBuf::from(&selected) == default,
        })))
    } else {
        Ok(Json(serde_json::json!({
            "success": false,
            "selected": serde_json::Value::Null,
            "current": current_str,
            "is_default": current == default,
        })))
    }
}

async fn open_folder(
    State(state): State<AppState>,
    Json(req): Json<OpenFolderRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let target = match req.path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => SettingsRepo::get_download_dir(&state.pool).await.0,
    };
    open_in_explorer(&target, false)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "path": target.to_string_lossy().to_string(),
    })))
}
