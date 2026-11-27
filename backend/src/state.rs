use crate::fsm::FsmStatus;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthLoginSession {
    pub platform: String,
    pub status: FsmStatus,
    pub message: String,
    pub cookie: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub cancel_requested: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadJob {
    pub job_id: String,
    pub status: FsmStatus,
    pub progress: f64,
    pub current: usize,
    pub total: usize,
    pub success_count: usize,
    pub failed_count: usize,
    pub completed: usize,
    pub current_file: String,
    pub message: String,
    pub saved_path: String,
    pub label: String,
    pub error: Option<String>,
    pub saved_files: Vec<String>,
    #[serde(skip)]
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoJob {
    pub job_id: String,
    pub status: FsmStatus,
    pub progress: f64,
    pub stage: String,
    pub message: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub original_size: u64,
    pub output_size: Option<u64>,
    pub error: Option<String>,
    #[serde(skip)]
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoBatchJob {
    pub batch_id: String,
    pub status: FsmStatus,
    pub total: usize,
    pub total_files: usize,
    pub completed: usize,
    pub completed_files: usize,
    pub failed: usize,
    pub current_index: usize,
    pub current_file: String,
    pub progress: f64,
    pub overall_progress: f64,
    pub speed: String,
    pub current_fps: f64,
    pub eta_seconds: u64,
    pub total_orig_mb: f64,
    pub total_out_mb: f64,
    pub total_reduction_percent: f64,
    pub items: Vec<crate::services::video_optimizer_service::VideoBatchItemState>,
    pub jobs: Vec<String>,
    #[serde(skip)]
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayJob {
    pub job_id: String,
    pub status: FsmStatus,
    pub progress: f64,
    pub message: String,
    pub output_path: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub http: reqwest::Client,
    pub auth_sessions: Arc<RwLock<HashMap<String, AuthLoginSession>>>,
    pub download_jobs: Arc<RwLock<HashMap<String, DownloadJob>>>,
    pub download_job_order: Arc<RwLock<Vec<String>>>,
    pub video_jobs: Arc<RwLock<HashMap<String, VideoJob>>>,
    pub video_batches: Arc<RwLock<HashMap<String, VideoBatchJob>>>,
    pub overlay_jobs: Arc<RwLock<HashMap<String, OverlayJob>>>,
}

impl AppState {
    pub fn new(pool: SqlitePool, _config: crate::config::AppConfig) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_secs(60))
            .pool_max_idle_per_host(32)
            .build()
            .expect("Failed to build reqwest HTTP client");

        Self {
            pool,
            http,
            auth_sessions: Arc::new(RwLock::new(HashMap::new())),
            download_jobs: Arc::new(RwLock::new(HashMap::new())),
            download_job_order: Arc::new(RwLock::new(Vec::new())),
            video_jobs: Arc::new(RwLock::new(HashMap::new())),
            video_batches: Arc::new(RwLock::new(HashMap::new())),
            overlay_jobs: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}
