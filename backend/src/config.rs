use config::{Config, Environment, File};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub logging: LoggingConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    pub path: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
    pub format: String,
}

impl AppConfig {
    pub fn load() -> Result<Self, config::ConfigError> {
        let profile = std::env::var("PROFILE").unwrap_or_else(|_| "dev".to_string());
        let is_prod = profile.eq_ignore_ascii_case("PROD") || profile.eq_ignore_ascii_case("production");

        let mut builder = Config::builder()
            .add_source(File::with_name("config/default").required(true));

        if is_prod {
            builder = builder.add_source(File::with_name("config/prod").required(false));
        }

        builder = builder
            .add_source(File::with_name("config/local").required(false))
            .add_source(Environment::with_prefix("APP").separator("__"));

        let mut cfg: Self = builder.build()?.try_deserialize()?;
        if let Ok(log_fmt) = std::env::var("LOG_FORMAT") {
            if !log_fmt.is_empty() {
                cfg.logging.format = log_fmt;
            }
        }
        Ok(cfg)
    }

    pub fn db_path(&self) -> PathBuf {
        let p = PathBuf::from(&self.database.path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        p
    }
}
