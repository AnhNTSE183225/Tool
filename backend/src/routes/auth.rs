use crate::error::{AppError, AppResult};
use crate::repositories::CookiesRepo;
use crate::services::browser_auth;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::collections::HashMap;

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
            "status": "logged_out",
            "is_logged_in": false,
            "username": null,
            "r18_viewable": false,
            "message": "Not logged in (R-18 works blocked)",
            "needs_action": true,
        });
    };

    match state
        .http
        .get("https://www.pixiv.net/touch/ajax/user/self/status")
        .header("Referer", "https://www.pixiv.net/")
        .header("Cookie", &cookie)
        .timeout(std::time::Duration::from_secs(8))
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
                        "status": "logged_in",
                        "is_logged_in": true,
                        "username": username,
                        "r18_viewable": r18,
                        "message": msg,
                        "needs_action": !r18,
                    });
                }
            }
            serde_json::json!({
                "provider": "pixiv",
                "name": "Pixiv",
                "status": "logged_out",
                "is_logged_in": false,
                "username": null,
                "r18_viewable": false,
                "message": "Session expired / Logged out (R-18 blocked)",
                "needs_action": true,
            })
        }
        Err(e) => serde_json::json!({
            "provider": "pixiv",
            "name": "Pixiv",
            "status": "error",
            "is_logged_in": false,
            "username": null,
            "r18_viewable": false,
            "message": format!("Check failed: {e}"),
            "needs_action": true,
        }),
    }
}

async fn validate_x(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "x").await else {
        return serde_json::json!({
            "provider": "x",
            "name": "X / Twitter",
            "status": "logged_out",
            "is_logged_in": false,
            "message": "Not logged in (Age-restricted posts blocked)",
            "needs_action": true,
        });
    };
    let has_auth_token = cookie.contains("auth_token");
    match state
        .http
        .get("https://x.com/home")
        .header("Cookie", &cookie)
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) => {
            let final_url = resp.url().as_str().to_lowercase();
            if final_url.contains("login") || final_url.contains("onboarding") {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": "logged_out",
                    "is_logged_in": false,
                    "message": "Session expired / Logged out (Age-restricted media blocked)",
                    "needs_action": true,
                })
            } else {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": "logged_in",
                    "is_logged_in": true,
                    "message": "Logged in (Age-restricted access active)",
                    "needs_action": false,
                })
            }
        }
        Err(e) => {
            if has_auth_token {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": "logged_in",
                    "is_logged_in": true,
                    "message": "Logged in (Session token saved)",
                    "needs_action": false,
                })
            } else {
                serde_json::json!({
                    "provider": "x",
                    "name": "X / Twitter",
                    "status": "error",
                    "is_logged_in": false,
                    "message": format!("Check failed: {e}"),
                    "needs_action": true,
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
            "status": "logged_out",
            "is_logged_in": false,
            "message": "Not logged in (Adult submissions blocked)",
            "needs_action": true,
        });
    };
    match state
        .http
        .get("https://inkbunny.net/account.php")
        .header("Cookie", &cookie)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
    {
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            let logged_in = text.contains("logout.php") || text.contains("My Account");
            serde_json::json!({
                "provider": "inkbunny",
                "name": "Inkbunny",
                "status": if logged_in { "logged_in" } else { "logged_out" },
                "is_logged_in": logged_in,
                "message": if logged_in { "Logged in (Full gallery access)" } else { "Session expired / Logged out" },
                "needs_action": !logged_in,
            })
        }
        Err(_) => serde_json::json!({
            "provider": "inkbunny",
            "name": "Inkbunny",
            "status": "logged_in",
            "is_logged_in": true,
            "message": "Session cookie saved",
            "needs_action": false,
        }),
    }
}

async fn validate_furaffinity(state: &AppState) -> serde_json::Value {
    let Ok(Some(cookie)) = CookiesRepo::get(&state.pool, "furaffinity").await else {
        return serde_json::json!({
            "provider": "furaffinity",
            "name": "FurAffinity",
            "status": "logged_out",
            "is_logged_in": false,
            "message": "Not logged in (NSFW / Mature submissions blocked)",
            "needs_action": true,
        });
    };
    let has_ab = cookie.contains("a=") && cookie.contains("b=");
    serde_json::json!({
        "provider": "furaffinity",
        "name": "FurAffinity",
        "status": if has_ab { "logged_in" } else { "logged_out" },
        "is_logged_in": has_ab,
        "message": if has_ab { "Logged in (Session cookies saved)" } else { "Missing a/b session cookies" },
        "needs_action": !has_ab,
    })
}

async fn get_providers_status(
    State(state): State<AppState>,
    Query(q): Query<ProvidersQuery>,
) -> Json<serde_json::Value> {
    tracing::debug!(force_check = q.force_check, "Checking provider statuses");
    let (pixiv, x, inkbunny, furaffinity) = tokio::join!(
        validate_pixiv(&state),
        validate_x(&state),
        validate_inkbunny(&state),
        validate_furaffinity(&state)
    );

    Json(serde_json::json!({
        "x": x,
        "pixiv": pixiv,
        "tiktok": {
            "provider": "tiktok",
            "name": "TikTok",
            "status": "ready",
            "is_logged_in": true,
            "message": "Engine Ready (No login required)",
            "needs_action": false,
        },
        "inkbunny": inkbunny,
        "furaffinity": furaffinity,
        "youtube": {
            "provider": "youtube",
            "name": "YouTube",
            "status": "ready",
            "is_logged_in": true,
            "message": "Engine Ready (Video & MP3 Audio)",
            "needs_action": false,
        },
        "checked_at": chrono::Utc::now().timestamp(),
    }))
}

async fn get_all_cookies_status(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows = CookiesRepo::list_all(&state.pool).await?;
    let mut map = HashMap::new();
    for r in rows {
        map.insert(
            r.service,
            serde_json::json!({
                "has_cookie": true,
                "status": r.status,
                "updated_at": r.updated_at,
            }),
        );
    }
    let missing = || serde_json::json!({ "has_cookie": false, "status": "missing", "updated_at": null });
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
    if req.cookie.trim().is_empty() {
        return Err(AppError::BadRequest("Cookie content cannot be empty.".to_string()));
    }
    CookiesRepo::set(&state.pool, &p, req.cookie.trim(), "valid").await?;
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
    let msg = browser_auth::launch_browser_login(state, p.clone())
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({
        "success": true,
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
        Json(serde_json::json!({
            "platform": s.platform,
            "status": match s.status {
                crate::fsm::FsmStatus::Active | crate::fsm::FsmStatus::Loading => "in_progress",
                crate::fsm::FsmStatus::Idle if s.cookie.is_some() => "success",
                crate::fsm::FsmStatus::Idle => "cancelled",
                crate::fsm::FsmStatus::Error => "error",
                _ => "idle",
            },
            "fsm_status": s.status,
            "message": s.message,
            "cookie": s.cookie,
            "error": s.error,
        }))
    } else {
        Json(serde_json::json!({
            "platform": p,
            "status": "idle",
            "fsm_status": "idle",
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
            "success": true,
            "message": "Cancellation requested.",
        }));
    }
    Json(serde_json::json!({
        "success": false,
        "message": "No session to cancel.",
    }))
}
