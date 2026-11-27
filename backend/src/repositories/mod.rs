use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    FromRow, SqlitePool,
};
use std::path::Path;
use std::str::FromStr;

pub async fn init_pool(db_path: &Path, max_connections: u32) -> AppResult<SqlitePool> {
    let db_url = format!("sqlite://{}", db_path.to_string_lossy().replace('\\', "/"));
    let opts = SqliteConnectOptions::from_str(&db_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(opts)
        .await?;

    init_schema(&pool).await?;
    Ok(pool)
}

async fn init_schema(pool: &SqlitePool) -> AppResult<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS cookies (
            service TEXT PRIMARY KEY,
            cookie TEXT NOT NULL,
            status TEXT DEFAULT 'valid',
            updated_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS artist_categories (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            path TEXT NOT NULL,
            sort_order INTEGER DEFAULT 0,
            color TEXT DEFAULT 'blue',
            created_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS artist_aliases (
            source_name TEXT PRIMARY KEY,
            target_folder TEXT NOT NULL,
            category_id TEXT DEFAULT 'fake',
            updated_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS downloads (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            platform TEXT NOT NULL,
            author TEXT DEFAULT '',
            url TEXT DEFAULT '',
            title TEXT DEFAULT '',
            file_path TEXT NOT NULL,
            file_size INTEGER DEFAULT 0,
            status TEXT DEFAULT 'completed',
            created_at TEXT DEFAULT (datetime('now'))
        );
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ArtistCategory {
    pub id: String,
    pub name: String,
    pub path: String,
    pub sort_order: i64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ArtistAlias {
    pub source_name: String,
    pub target_folder: String,
    pub category_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct CookieRecord {
    pub service: String,
    pub cookie: String,
    pub status: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DownloadRecord {
    pub id: i64,
    pub platform: String,
    pub author: String,
    pub url: String,
    pub title: String,
    pub file_path: String,
    pub file_size: i64,
    pub status: String,
    pub created_at: Option<String>,
}

pub struct SettingsRepo;

impl SettingsRepo {
    pub async fn get(pool: &SqlitePool, key: &str) -> AppResult<Option<String>> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT value FROM settings WHERE key = ?")
                .bind(key)
                .fetch_optional(pool)
                .await?;
        Ok(row.map(|r| r.0))
    }

    pub async fn set(pool: &SqlitePool, key: &str, value: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn get_download_dir(pool: &SqlitePool) -> PathBufWrapper {
        if let Ok(Some(custom)) = Self::get(pool, "download_dir").await {
            if !custom.trim().is_empty() {
                let p = std::path::PathBuf::from(&custom);
                let _ = std::fs::create_dir_all(&p);
                return PathBufWrapper(p);
            }
        }
        let default = default_downloads_dir();
        let _ = std::fs::create_dir_all(&default);
        PathBufWrapper(default)
    }

    pub async fn get_processing_dir(pool: &SqlitePool) -> std::path::PathBuf {
        if let Ok(Some(custom)) = Self::get(pool, "processing_dir").await {
            if !custom.trim().is_empty() {
                return std::path::PathBuf::from(custom);
            }
        }
        let fallback = std::path::PathBuf::from(r"D:\Processing");
        if fallback.exists() {
            return fallback;
        }
        Self::get_download_dir(pool).await.0.join("Processing")
    }
}

pub struct PathBufWrapper(pub std::path::PathBuf);

pub fn default_downloads_dir() -> std::path::PathBuf {
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        return std::path::PathBuf::from(user_profile).join("Downloads");
    }
    std::path::PathBuf::from("downloads")
}

pub struct CookiesRepo;

impl CookiesRepo {
    pub async fn get(pool: &SqlitePool, service: &str) -> AppResult<Option<String>> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT cookie FROM cookies WHERE service = ?")
                .bind(service.to_lowercase())
                .fetch_optional(pool)
                .await?;
        Ok(row.map(|r| r.0).filter(|c| !c.trim().is_empty()))
    }

    pub async fn list_all(pool: &SqlitePool) -> AppResult<Vec<CookieRecord>> {
        let rows = sqlx::query_as::<_, CookieRecord>(
            "SELECT service, cookie, status, updated_at FROM cookies ORDER BY service ASC",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    pub async fn set(pool: &SqlitePool, service: &str, cookie: &str, status: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO cookies (service, cookie, status, updated_at) VALUES (?, ?, ?, datetime('now'))
             ON CONFLICT(service) DO UPDATE SET cookie = excluded.cookie, status = excluded.status, updated_at = datetime('now')",
        )
        .bind(service.to_lowercase())
        .bind(cookie.trim())
        .bind(status)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete(pool: &SqlitePool, service: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM cookies WHERE service = ?")
            .bind(service.to_lowercase())
            .execute(pool)
            .await?;
        Ok(())
    }
}

pub struct ArtistsRepo;

impl ArtistsRepo {
    pub async fn list_categories(pool: &SqlitePool) -> AppResult<Vec<ArtistCategory>> {
        let rows = sqlx::query_as::<_, ArtistCategory>(
            "SELECT id, name, path, sort_order, color FROM artist_categories ORDER BY sort_order ASC, name ASC",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    pub async fn upsert_category(pool: &SqlitePool, cat: &ArtistCategory) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO artist_categories (id, name, path, sort_order, color) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, path = excluded.path, sort_order = excluded.sort_order, color = excluded.color",
        )
        .bind(&cat.id)
        .bind(&cat.name)
        .bind(&cat.path)
        .bind(cat.sort_order)
        .bind(&cat.color)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete_category(pool: &SqlitePool, id: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM artist_categories WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn list_aliases(pool: &SqlitePool) -> AppResult<Vec<ArtistAlias>> {
        let rows = sqlx::query_as::<_, ArtistAlias>(
            "SELECT source_name, target_folder, category_id FROM artist_aliases ORDER BY source_name ASC",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    pub async fn upsert_alias(pool: &SqlitePool, alias: &ArtistAlias) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO artist_aliases (source_name, target_folder, category_id, updated_at) VALUES (?, ?, ?, datetime('now'))
             ON CONFLICT(source_name) DO UPDATE SET target_folder = excluded.target_folder, category_id = excluded.category_id, updated_at = datetime('now')",
        )
        .bind(&alias.source_name)
        .bind(&alias.target_folder)
        .bind(&alias.category_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete_alias(pool: &SqlitePool, source_name: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM artist_aliases WHERE source_name = ?")
            .bind(source_name)
            .execute(pool)
            .await?;
        Ok(())
    }
}

pub struct DownloadsRepo;

impl DownloadsRepo {
    pub async fn record(
        pool: &SqlitePool,
        platform: &str,
        author: &str,
        url: &str,
        title: &str,
        file_path: &str,
        file_size: i64,
        status: &str,
    ) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO downloads (platform, author, url, title, file_path, file_size, status) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(platform)
        .bind(author)
        .bind(url)
        .bind(title)
        .bind(file_path)
        .bind(file_size)
        .bind(status)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn list_recent(pool: &SqlitePool, limit: i64) -> AppResult<Vec<DownloadRecord>> {
        let rows = sqlx::query_as::<_, DownloadRecord>(
            "SELECT id, platform, author, url, title, file_path, file_size, status, created_at
             FROM downloads ORDER BY id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }
}
