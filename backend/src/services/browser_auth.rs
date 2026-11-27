use crate::fsm::{transition_status, FsmStatus};
use crate::repositories::CookiesRepo;
use crate::state::{AppState, AuthLoginSession};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use tokio_tungstenite::tungstenite::Message;

/// Detect installed user browser (Brave preferred, then Chrome, then Edge).
pub fn detect_system_browser() -> Option<(String, &'static str)> {
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let candidates = [
        (
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".to_string(),
            "Brave",
        ),
        (
            format!(r"{local_app_data}\BraveSoftware\Brave-Browser\Application\brave.exe"),
            "Brave",
        ),
        (
            r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
            "Chrome",
        ),
        (
            format!(r"{local_app_data}\Google\Chrome\Application\chrome.exe"),
            "Chrome",
        ),
        (
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
            "Edge",
        ),
    ];

    for (path, name) in candidates {
        if PathBuf::from(&path).is_file() {
            return Some((path, name));
        }
    }
    None
}

#[derive(Debug, Deserialize)]
struct CdpTarget {
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CdpCookie {
    name: String,
    value: String,
    domain: String,
}

/// Launch a vanilla system browser with `--remote-debugging-port` (no Playwright, no Runtime.enable)
/// and passively poll `Storage.getCookies` over localhost WebSocket until the login cookie appears.
pub fn launch_browser_login(state: AppState, platform: String) -> Result<String, String> {
    let p = platform.to_lowercase();
    let start_url = match p.as_str() {
        "x" => "https://x.com/login",
        "pixiv" => "https://accounts.pixiv.net/login",
        "inkbunny" => "https://inkbunny.net/login.php",
        "furaffinity" => "https://www.furaffinity.net/login",
        _ => {
            return Err(format!(
                "Unsupported platform: {p}. Only 'x', 'pixiv', 'inkbunny', and 'furaffinity' are supported."
            ));
        }
    };

    let (exe_path, browser_name) = detect_system_browser().ok_or_else(|| {
        "No supported browser (Brave, Chrome, Edge) found on this machine.".to_string()
    })?;

    {
        let mut sessions = state.auth_sessions.write();
        if let Some(existing) = sessions.get(&p) {
            if existing.status == FsmStatus::Active || existing.status == FsmStatus::Loading {
                return Ok(format!("Browser login for {} is already running.", p.to_uppercase()));
            }
        }
        let mut session = AuthLoginSession {
            platform: p.clone(),
            status: FsmStatus::Idle,
            message: format!("Opening {browser_name} browser for {} login...", p.to_uppercase()),
            cookie: None,
            error: None,
            cancel_requested: false,
        };
        transition_status(&format!("auth:{p}"), &mut session.status, FsmStatus::Active, "Browser login launched");
        sessions.insert(p.clone(), session);
    }

    let p_clone = p.clone();
    let exe_clone = exe_path.clone();
    let url_clone = start_url.to_string();

    tokio::spawn(async move {
        run_passive_cdp_capture(state, p_clone, exe_clone, url_clone).await;
    });

    Ok(format!("{browser_name} launched for {}.", p.to_uppercase()))
}

fn resolve_abs_profile_dir(platform: &str) -> PathBuf {
    let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let raw = base.join("data").join("browser_profiles").join(platform);
    let _ = std::fs::create_dir_all(&raw);
    let canon = raw.canonicalize().unwrap_or(raw);
    let clean = canon.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    PathBuf::from(clean)
}

async fn run_passive_cdp_capture(
    state: AppState,
    platform: String,
    exe_path: String,
    start_url: String,
) {
    let profile_dir = resolve_abs_profile_dir(&platform);

    let cdp_port = match std::net::TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener.local_addr().map(|a| a.port()).unwrap_or(9222),
        Err(_) => 9222,
    };

    let mut child = match std::process::Command::new(&exe_path)
        .args([
            &format!("--remote-debugging-port={cdp_port}"),
            "--remote-allow-origins=*",
            &format!("--user-data-dir={}", profile_dir.to_string_lossy()),
            "--new-window",
            "--no-first-run",
            "--no-default-browser-check",
            &start_url,
        ])
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            update_session_error(&state, &platform, format!("Failed to launch browser: {e}"));
            return;
        }
    };

    // Wait up to 12s for CDP HTTP endpoint to come up
    let mut ws_url = None;
    for _ in 0..48 {
        if is_cancel_requested(&state, &platform) {
            let _ = child.kill();
            update_session_cancelled(&state, &platform);
            return;
        }
        if let Ok(resp) = state
            .http
            .get(format!("http://127.0.0.1:{cdp_port}/json/version"))
            .timeout(std::time::Duration::from_secs(1))
            .send()
            .await
        {
            if let Ok(target) = resp.json::<CdpTarget>().await {
                if target.ws_url.is_some() {
                    ws_url = target.ws_url;
                    break;
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }

    let Some(ws_endpoint) = ws_url else {
        let _ = child.kill();
        update_session_error(
            &state,
            &platform,
            "Could not connect to browser CDP endpoint. Close any existing browser windows using that profile and retry.".to_string(),
        );
        return;
    };

    let Ok((mut ws, _)) = tokio_tungstenite::connect_async(&ws_endpoint).await else {
        let _ = child.kill();
        update_session_error(&state, &platform, "Failed to open CDP WebSocket.".to_string());
        return;
    };

    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(240);
    let mut msg_id: u64 = 1;
    let mut captured_cookie: Option<String> = None;

    while tokio::time::Instant::now() < deadline {
        if is_cancel_requested(&state, &platform) {
            let _ = child.kill();
            update_session_cancelled(&state, &platform);
            return;
        }

        if let Ok(Some(_)) = child.try_wait() {
            break;
        }

        let cmd = serde_json::json!({
            "id": msg_id,
            "method": "Storage.getCookies",
            "params": {}
        });
        let current_id = msg_id;
        msg_id += 1;

        if ws.send(Message::Text(cmd.to_string().into())).await.is_err() {
            break;
        }

        // Read until we get the matching response id (skipping any async CDP events)
        let mut cookies_opt = None;
        for _ in 0..5 {
            match tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await {
                Ok(Some(Ok(Message::Text(txt)))) => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                        if val.get("id").and_then(|v| v.as_u64()) == Some(current_id) {
                            cookies_opt = val
                                .get("result")
                                .and_then(|r| r.get("cookies"))
                                .and_then(|c| serde_json::from_value::<Vec<CdpCookie>>(c.clone()).ok());
                            break;
                        }
                    }
                }
                _ => break,
            }
        }

        if let Some(arr) = cookies_opt {
            if let Some(found) = extract_platform_cookie(&state, &platform, &arr).await {
                captured_cookie = Some(found);
                break;
            }
        }

        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }

    let _ = ws.close(None).await;
    let _ = child.kill();

    if let Some(cookie_str) = captured_cookie {
        if let Err(e) = CookiesRepo::set(&state.pool, &platform, &cookie_str, "valid").await {
            update_session_error(&state, &platform, format!("Failed to save cookie: {e}"));
            return;
        }
        let mut sessions = state.auth_sessions.write();
        if let Some(s) = sessions.get_mut(&platform) {
            transition_status(&format!("auth:{platform}"), &mut s.status, FsmStatus::Idle, "Cookie captured");
            s.cookie = Some(cookie_str);
            s.message = format!("Successfully captured and saved {} session cookie!", platform.to_uppercase());
            s.error = None;
        }
        tracing::info!(platform = %platform, "Captured browser cookie via passive CDP");
    } else {
        update_session_error(
            &state,
            &platform,
            format!("Browser closed or timed out before {} login cookie was detected.", platform.to_uppercase()),
        );
    }
}

async fn extract_platform_cookie(
    state: &AppState,
    platform: &str,
    cookies: &[CdpCookie],
) -> Option<String> {
    let mut map: HashMap<&str, &str> = HashMap::new();
    for c in cookies {
        let domain_match = match platform {
            "x" => c.domain.contains("x.com") || c.domain.contains("twitter.com"),
            "pixiv" => c.domain.contains("pixiv.net"),
            "inkbunny" => c.domain.contains("inkbunny.net"),
            "furaffinity" => c.domain.contains("furaffinity.net"),
            _ => false,
        };
        if domain_match {
            map.insert(c.name.as_str(), c.value.as_str());
        }
    }

    match platform {
        "x" => {
            let auth_token = map.get("auth_token")?;
            let mut parts = vec![format!("auth_token={auth_token}")];
            if let Some(ct0) = map.get("ct0") {
                parts.push(format!("ct0={ct0}"));
            }
            if let Some(twid) = map.get("twid") {
                parts.push(format!("twid={twid}"));
            }
            Some(parts.join("; "))
        }
        "pixiv" => {
            let phpsessid = map.get("PHPSESSID")?;
            Some(format!("PHPSESSID={phpsessid}"))
        }
        "inkbunny" => {
            let phpsessid = map.get("PHPSESSID")?;
            if phpsessid.len() < 8 {
                return None;
            }
            let joined = map
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            // Verify the PHPSESSID is actually logged in (not just an anonymous session cookie)
            if let Ok(resp) = state
                .http
                .get("https://inkbunny.net/account.php")
                .header("Cookie", &joined)
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
            {
                if let Ok(txt) = resp.text().await {
                    let lower = txt.to_lowercase();
                    if lower.contains("logout") || lower.contains("my account") {
                        return Some(joined);
                    }
                }
            }
            None
        }
        "furaffinity" => {
            let a = map.get("a")?;
            let b = map.get("b")?;
            let mut parts = vec![format!("a={a}"), format!("b={b}")];
            if let Some(cf) = map.get("cf_clearance") {
                parts.push(format!("cf_clearance={cf}"));
            }
            Some(parts.join("; "))
        }
        _ => None,
    }
}

fn is_cancel_requested(state: &AppState, platform: &str) -> bool {
    state
        .auth_sessions
        .read()
        .get(platform)
        .map(|s| s.cancel_requested)
        .unwrap_or(false)
}

fn update_session_cancelled(state: &AppState, platform: &str) {
    let mut sessions = state.auth_sessions.write();
    if let Some(s) = sessions.get_mut(platform) {
        transition_status(&format!("auth:{platform}"), &mut s.status, FsmStatus::Idle, "Cancelled by user");
        s.message = "Login cancelled by user.".to_string();
    }
}

fn update_session_error(state: &AppState, platform: &str, err: String) {
    let mut sessions = state.auth_sessions.write();
    if let Some(s) = sessions.get_mut(platform) {
        transition_status(&format!("auth:{platform}"), &mut s.status, FsmStatus::Error, &err);
        s.error = Some(err.clone());
        s.message = err;
    }
}
