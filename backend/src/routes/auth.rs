use crate::error::{AppError, AppResult};
use crate::fsm::FsmStatus;
use crate::repositories::CookiesRepo;
use crate::services::browser_auth;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use parking_lot::RwLock;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static PROVIDERS_CACHE: OnceLock<RwLock<Option<(Instant, serde_json::Value)>>> = OnceLock::new();

fn providers_cache() -> &'static RwLock<Option<(Instant, serde_json::Value)>> {
    PROVIDERS_CACHE.get_or_init(|| RwLock::new(None))
}

pub fn invalidate_providers_cache() {
    *providers_cache().write() = None;
}

#[derive(Debug, Deserialize)]
pub struct CookieInput {
    pub cookie: String,
}

#[derive(Debug, Deserialize)]
pub struct ProvidersQuery {
    #[serde(default)]
    pub force_check: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/providers-status", get(get_providers_status))
        .route("/api/auth/cookies", get(get_all_cookies_status))
        .route("/api/auth/cookie/{platform}", post(save_cookie).delete(delete_cookie))
        .route("/api/auth/launch-login/{platform}", post(launch_login))
        .route("/api/auth/login-status/{platform}", get(login_status))
        .route("/api/auth/cancel-login/{platform}", post(cancel_login))
}

async fn validate_pixiv(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "pixiv").await else {
        return serde_json::json!({
            "provider": "pixiv",
            "name": "Pixiv",
            "status": FsmStatus::Disconnected,
            "username": null,
            "r18_viewable": false,
            "message": "Not logged in (R-18 works blocked)",
        });
    };

    match state
        .http
        .get("https://www.pixiv.net/touch/ajax/user/self/status")
        .header("Referer", "https://www.pixiv.net/")
        .header("Cookie", &cookie)
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        Ok(resp) => {
            if let Ok(data) = resp.json::<serde_json::Value>().await {
                let user_status = &data["body"]["user_status"];
                if user_status["is_logged_in"].as_bool().unwrap_or(false) {
                    let username = user_status["user_name"]
                        .as_str()
                        .or_else(|| user_status["user_account"].as_str())
                        .unwrap_or("User");
                    let r18 = user_status["is_sensitive_viewable"].as_bool().unwrap_or(false);
                    let msg = if r18 {
                        format!("Logged in as {username} (R-18 active)")
                    } else {
                        format!("Logged in as {username} (R-18 hidden in account settings)")
                    };
                    return serde_json::json!({
                        "provider": "pixiv",
                        "name": "Pixiv",
                        "status": FsmStatus::Active,
                        "username": username,
                        "r18_viewable": r18,
                        "message": msg,
                    });
                }
            }
            serde_json::json!({
                "provider": "pixiv",
                "name": "Pixiv",
                "status": FsmStatus::Disconnected,
                "username": null,
                "r18_viewable": false,
                "message": "Session expired / Logged out (R-18 blocked)",
            })
        }
        Err(e) => serde_json::json!({
            "provider": "pixiv",
            "name": "Pixiv",
            "status": FsmStatus::Error,
            "username": null,
            "r18_viewable": false,
            "message": format!("Check failed: {e}"),
        }),
    }
}

async fn validate_x(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "x").await else {
        return serde_json::json!({
            "provider": "x",
            "name": "X / Twitter",
            "status": FsmStatus::Disconnected,
            "message": "Not logged in (Age-restricted posts blocked)",
        });
    };
    let has_auth_token = cookie.contains("auth_token");
    match state
        .http
        .get("https://x.com/home")
        .header("Cookie", &cookie)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) => {
            let final_url = resp.url().as_str().to_lowercase();
            if final_url.contains("login") || final_url.contains("onboarding") {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": FsmStatus::Disconnected,
                    "message": "Session expired / Logged out (Age-restricted media blocked)",
                })
            } else {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": FsmStatus::Active,
                    "message": "Logged in (Age-restricted access active)",
                })
            }
        }
        Err(e) => {
            if has_auth_token {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": FsmStatus::Active,
                    "message": "Logged in (Session token saved)",
                })
            } else {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": FsmStatus::Error,
                    "message": format!("Check failed: {e}"),
                })
            }
        }
    }
}

async fn validate_inkbunny(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "inkbunny").await else {
        return serde_json::json!({
            "provider": "inkbunny",
            "name": "Inkbunny",
            "status": FsmStatus::Disconnected,
            "is_logged_in": false,
            "username": null,
            "message": "Not logged in (Adult submissions blocked)",
        });
    };
    match state
        .http
        .get("https://inkbunny.net/index.php")
        .header("Referer", "https://inkbunny.net/")
        .header("Cookie", &cookie)
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        Ok(resp) => {
            if resp.status().as_u16() == 429 && cookie.contains("PHPSESSID") {
                return serde_json::json!({
                    "provider": "inkbunny",
                    "name": "Inkbunny",
                    "status": FsmStatus::Active,
                    "is_logged_in": true,
                    "username": "Member",
                    "message": "Logged in (Rate limit cooldown, media active)",
                });
            }
            let text = resp.text().await.unwrap_or_default();
            let logged_in = text.contains("menu-logout") || text.contains("logout_process.php") || text.contains("menu-account");
            let uname = if logged_in {
                regex::Regex::new(r#"(?i)href=['"]/([a-zA-Z0-9_-]+)['"]>Userpage</a>"#)
                    .ok()
                    .and_then(|re| re.captures(&text))
                    .map(|c| c[1].to_string())
                    .unwrap_or_else(|| "Member".to_string())
            } else {
                String::new()
            };
            serde_json::json!({
                "provider": "inkbunny",
                "name": "Inkbunny",
                "status": if logged_in { FsmStatus::Active } else { FsmStatus::Disconnected },
                "is_logged_in": logged_in,
                "username": if logged_in { serde_json::json!(uname) } else { serde_json::Value::Null },
                "message": if logged_in { format!("Logged in as {uname} (Restricted media unlocked)") } else { "Session expired / Logged out".to_string() },
            })
        }
        Err(_) => serde_json::json!({
            "provider": "inkbunny",
            "name": "Inkbunny",
            "status": FsmStatus::Active,
            "is_logged_in": true,
            "message": "Session cookie saved",
        }),
    }
}

async fn validate_furaffinity(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "furaffinity").await else {
        return serde_json::json!({
            "provider": "furaffinity",
            "name": "FurAffinity",
            "status": FsmStatus::Disconnected,
            "is_logged_in": false,
            "username": null,
            "message": "Not logged in (NSFW / Mature submissions blocked)",
        });
    };
    let has_ab = cookie.contains("a=") && cookie.contains("b=");
    if !has_ab {
        return serde_json::json!({
            "provider": "furaffinity",
            "name": "FurAffinity",
            "status": FsmStatus::Disconnected,
            "is_logged_in": false,
            "username": null,
            "message": "Incomplete cookies (Missing 'a' or 'b' session token)",
        });
    }
    match state
        .http
        .get("https://www.furaffinity.net/controls/settings/")
        .header("Referer", "https://www.furaffinity.net/")
        .header("Cookie", &cookie)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) => {
            let final_url = resp.url().as_str().to_lowercase();
            let text = resp.text().await.unwrap_or_default();
            let logged_in = text.to_lowercase().contains("logout") || final_url.contains("controls");
            let uname = regex::Regex::new(r#"(?i)href=['"]/user/([a-zA-Z0-9_\-\.]+)/?['"]"#)
                .ok()
                .and_then(|re| re.captures(&text))
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| "Member".to_string());
            serde_json::json!({
                "provider": "furaffinity",
                "name": "FurAffinity",
                "status": FsmStatus::Active,
                "is_logged_in": true,
                "username": if logged_in { uname.clone() } else { "Member".to_string() },
                "message": if logged_in { format!("Logged in as {uname} (Adult content viewable)") } else { "Logged in (Session cookies saved)".to_string() },
            })
        }
        Err(_) => serde_json::json!({
            "provider": "furaffinity",
            "name": "FurAffinity",
            "status": FsmStatus::Active,
            "is_logged_in": true,
            "username": "Member",
            "message": "Logged in (Session cookies saved)",
        }),
    }
}

async fn get_providers_status(
    State(state): State<AppState>,
    Query(q): Query<ProvidersQuery>,
) -> Json<serde_json::Value> {
    if !q.force_check {
        if let Some((ts, cached)) = providers_cache().read().as_ref() {
            if ts.elapsed() < Duration::from_secs(60) {
                return Json(cached.clone());
            }
        }
    }

    tracing::debug!(force_check = q.force_check, "Checking provider statuses");
    let (pixiv, x, inkbunny, furaffinity) = tokio::join!(
        validate_pixiv(&state),
        validate_x(&state),
        validate_inkbunny(&state),
        validate_furaffinity(&state)
    );

    let payload = serde_json::json!({
        "x": x,
        "pixiv": pixiv,
        "tiktok": {
            "provider": "tiktok",
            "name": "TikTok",
            "status": FsmStatus::Active,
            "message": "Engine Ready (HD Clean Stream)",
        },
        "inkbunny": inkbunny,
        "furaffinity": furaffinity,
        "youtube": {
            "provider": "youtube",
            "name": "YouTube",
            "status": FsmStatus::Active,
            "message": "Ready (Video & MP3)",
        },
        "checked_at": chrono::Utc::now().timestamp(),
    });
    *providers_cache().write() = Some((Instant::now(), payload.clone()));
    Json(payload)
}

async fn get_all_cookies_status(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows = CookiesRepo::list_all(&state.pool).await?;
    let mut map = HashMap::new();
    for r in rows {
        map.insert(
            r.service,
            serde_json::json!({
                "status": FsmStatus::Active,
                "updated_at": r.updated_at,
            }),
        );
    }
    let missing = || serde_json::json!({ "status": FsmStatus::Disconnected, "updated_at": null });
    Ok(Json(serde_json::json!({
        "pixiv": map.get("pixiv").cloned().unwrap_or_else(missing),
        "x": map.get("x").cloned().unwrap_or_else(missing),
        "inkbunny": map.get("inkbunny").cloned().unwrap_or_else(missing),
        "furaffinity": map.get("furaffinity").cloned().unwrap_or_else(missing),
    })))
}

async fn save_cookie(
    State(state): State<AppState>,
    Path(platform): Path<String>,
    Json(req): Json<CookieInput>,
) -> AppResult<Json<serde_json::Value>> {
    let p = platform.to_lowercase();
    if !["pixiv", "x", "inkbunny", "furaffinity"].contains(&p.as_str()) {
        return Err(AppError::BadRequest(
            "Only 'pixiv', 'x', 'inkbunny', and 'furaffinity' are supported.".to_string(),
        ));
    }
    let clean_cookie = if p == "pixiv" {
        crate::routes::pixiv::parse_pixiv_cookie(&req.cookie)
    } else {
        req.cookie.trim().to_string()
    };
    if clean_cookie.is_empty() {
        return Err(AppError::BadRequest("Cookie content cannot be empty.".to_string()));
    }
    CookiesRepo::set(&state.pool, &p, &clean_cookie, "valid").await?;
    invalidate_providers_cache();
    Ok(Json(serde_json::json!({
        "success": true,
        "message": format!("{} cookie saved successfully.", p.to_uppercase()),
    })))
}

async fn delete_cookie(
    State(state): State<AppState>,
    Path(platform): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let p = platform.to_lowercase();
    CookiesRepo::delete(&state.pool, &p).await?;
    invalidate_providers_cache();
    Ok(Json(serde_json::json!({
        "success": true,
        "message": format!("{} cookie cleared.", p.to_uppercase()),
    })))
}

async fn launch_login(
    State(state): State<AppState>,
    Path(platform): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let p = platform.to_lowercase();
    let msg = browser_auth::launch_browser_login(state, p)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({
        "status": FsmStatus::Active,
        "message": msg,
    })))
}

async fn login_status(
    State(state): State<AppState>,
    Path(platform): Path<String>,
) -> Json<serde_json::Value> {
    let p = platform.to_lowercase();
    let sessions = state.auth_sessions.read();
    if let Some(s) = sessions.get(&p) {
        if s.status == FsmStatus::Idle && s.cookie.is_some() {
            invalidate_providers_cache();
        }
        Json(serde_json::json!({
            "platform": s.platform,
            "status": s.status,
            "message": s.message,
            "cookie": s.cookie,
            "error": s.error,
        }))
    } else {
        Json(serde_json::json!({
            "platform": p,
            "status": FsmStatus::Idle,
            "message": "No active login session.",
        }))
    }
}

async fn cancel_login(
    State(state): State<AppState>,
    Path(platform): Path<String>,
) -> Json<serde_json::Value> {
    let p = platform.to_lowercase();
    let mut sessions = state.auth_sessions.write();
    if let Some(s) = sessions.get_mut(&p) {
        s.cancel_requested = true;
        return Json(serde_json::json!({
            "status": FsmStatus::Idle,
            "message": "Cancellation requested.",
        }));
    }
    Json(serde_json::json!({
        "status": FsmStatus::Idle,
        "message": "No session to cancel.",
    }))
}
