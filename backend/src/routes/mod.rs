pub mod artist_matcher;
pub mod auth;
pub mod furaffinity;
pub mod genpass;
pub mod inkbunny;
pub mod media;
pub mod overlay_remover;
pub mod pixiv;
pub mod system;
pub mod tiktok_downloader;
pub mod unified_downloader;
pub mod video_optimizer;
pub mod x_downloader;

use crate::repositories::{CookiesRepo, SettingsRepo};
use crate::state::AppState;
use axum::{extract::State, routing::get, Json, Router};

pub fn all_routes(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(system_status))
        .merge(unified_downloader::router())
        .merge(artist_matcher::router())
        .merge(auth::router())
        .merge(inkbunny::router())
        .merge(furaffinity::router())
        .merge(pixiv::router())
        .merge(media::router())
        .merge(video_optimizer::router())
        .merge(overlay_remover::router())
        .merge(x_downloader::router())
        .merge(tiktok_downloader::router())
        .merge(genpass::router())
        .merge(system::router())
        .with_state(state)
}

async fn system_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let dl_dir = SettingsRepo::get_download_dir(&state.pool).await.0;
    let proc_dir = SettingsRepo::get_processing_dir(&state.pool).await;
    let pixiv_cookie = CookiesRepo::get(&state.pool, "pixiv").await.ok().flatten().is_some();
    let x_cookie = CookiesRepo::get(&state.pool, "x").await.ok().flatten().is_some();

    Json(serde_json::json!({
        "status": "ok",
        "app": "Tools Suite",
        "version": "2.0.0",
        "downloads_dir": dl_dir.to_string_lossy().to_string(),
        "processing_dir": proc_dir.to_string_lossy().to_string(),
        "pixiv_has_cookie": pixiv_cookie,
        "x_has_cookie": x_cookie,
    }))
}
