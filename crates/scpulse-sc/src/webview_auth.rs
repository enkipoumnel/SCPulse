use serde::Deserialize;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tracing::{debug, info, warn};

#[derive(Debug, Error)]
pub enum WebViewAuthError {
    #[error("Login page opened in the default browser; automatic token capture needs a Chromium-based browser")]
    OpenedInDefaultBrowser,
    #[error("Could not open the default browser: {0}")]
    BrowserNotFound(String),
    #[error("Login window was closed before sign-in completed")]
    CancelledByUser,
    #[error("Login timed out (5 minutes)")]
    TimedOut,
    #[error("Could not launch the login window: {0}")]
    ProcessError(String),
}

#[derive(Debug, Deserialize)]
struct CdpVersionInfo {
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

/// Both paths use only SCPulse's dedicated browser profile. Never open a
/// second process on that profile while a silent renewal is finishing.
static PROFILE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn login_via_temporary_webview(
    proxy_url: Option<&str>,
    rejected: Option<&str>,
) -> Result<String, WebViewAuthError> {
    let _guard = PROFILE_LOCK.lock().await;
    let Some(browser_bin) = find_browser_executable().await else {
        open_url_in_system_browser("https://soundcloud.com/signin")
            .map_err(WebViewAuthError::BrowserNotFound)?;
        return Err(WebViewAuthError::OpenedInDefaultBrowser);
    };
    let debug_port =
        allocate_ephemeral_port().map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    info!(
        "Launching temporary isolated login window ({}) on local debug port {debug_port}",
        browser_bin.display()
    );

    let mut window = TempChromiumWindow::launch_persistent(
        &browser_bin,
        "https://soundcloud.com/signin",
        "480,720",
        &[
            format!("--remote-debugging-port={debug_port}"),
            "--disable-background-networking".to_string(),
        ],
        proxy_url,
        false,
        false,
    )?;

    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    let version_endpoint = format!("http://127.0.0.1:{debug_port}/json/version");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    let mut extracted_token: Option<String> = None;

    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(_status)) = window.child.try_wait() {
            break;
        }

        if let Ok(resp) = http.get(&version_endpoint).send().await {
            if let Ok(info) = resp.json::<CdpVersionInfo>().await {
                if let Some(ws_url) = info.ws_url {
                    if let Ok(Ok(Some(token))) = tokio::time::timeout(
                        Duration::from_secs(2),
                        poll_cookies_over_cdp(&ws_url, rejected),
                    )
                    .await
                    {
                        extracted_token = Some(token);
                        window.finish_login(&ws_url).await;
                        break;
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_millis(650)).await;
    }

    window.close().await;

    match extracted_token {
        Some(token) => Ok(token),
        None if tokio::time::Instant::now() >= deadline => Err(WebViewAuthError::TimedOut),
        None => Err(WebViewAuthError::CancelledByUser),
    }
}

/// Opens a URL in the OS default web browser (universal across Linux, Windows, macOS).
pub fn open_url_in_system_browser(url: &str) -> Result<(), String> {
    scpulse_os::open_url_in_system_browser(url)
}

#[cfg(not(target_os = "windows"))]
fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
const LINUX_CHROMIUM_BROWSERS: &[(&str, &[&str])] = &[
    ("brave", &["brave", "brave-browser"]),
    ("vivaldi", &["vivaldi-stable", "vivaldi"]),
    ("edge", &["microsoft-edge-stable", "microsoft-edge"]),
    ("chromium", &["chromium", "chromium-browser"]),
    ("chrome", &["google-chrome-stable", "google-chrome"]),
    ("opera", &["opera"]),
    ("thorium", &["thorium-browser"]),
    ("helium", &["helium", "helium-browser"]),
];

#[cfg(all(unix, not(target_os = "macos")))]
async fn default_linux_chromium_browser() -> Option<PathBuf> {
    // 1) Check $BROWSER environment variable
    if let Ok(browser_env) = std::env::var("BROWSER") {
        let first = browser_env.split(':').next().unwrap_or("").trim();
        let lower = first.to_ascii_lowercase();
        if LINUX_CHROMIUM_BROWSERS
            .iter()
            .any(|(key, _)| lower.contains(key))
            || lower.contains("chrom")
        {
            let p = PathBuf::from(first);
            if p.is_file() {
                return Some(p);
            }
            if let Some(found) = find_in_path(first) {
                return Some(found);
            }
        }
    }

    // 2) Query xdg-settings default-web-browser asynchronously
    if let Ok(out) = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
        .await
    {
        if out.status.success() {
            let desktop = String::from_utf8_lossy(&out.stdout)
                .trim()
                .to_ascii_lowercase();
            for &(key, bins) in LINUX_CHROMIUM_BROWSERS {
                if desktop.contains(key) {
                    for bin in bins {
                        if let Some(found) = find_in_path(bin) {
                            return Some(found);
                        }
                    }
                }
            }
        }
    }
    None
}

async fn find_browser_executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let system_candidates = [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
            r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe",
            r"C:\Program Files\Vivaldi\Application\vivaldi.exe",
        ];
        for path in system_candidates {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local_app_data);
            let user_candidates = [
                r"Google\Chrome\Application\chrome.exe",
                r"Microsoft\Edge\Application\msedge.exe",
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
                r"Vivaldi\Application\vivaldi.exe",
                r"Yandex\YandexBrowser\Application\browser.exe",
                r"Programs\Opera GX\opera.exe",
                r"Programs\Opera\opera.exe",
            ];
            for rel in user_candidates {
                let p = base.join(rel);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let mac_candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Vivaldi.app/Contents/MacOS/Vivaldi",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for path in mac_candidates {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }
        return None;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(default_bin) = default_linux_chromium_browser().await {
            return Some(default_bin);
        }
        for &(_, bins) in LINUX_CHROMIUM_BROWSERS {
            for bin in bins {
                if let Some(found) = find_in_path(bin) {
                    return Some(found);
                }
            }
        }
        None
    }
}

/// Silently refreshes the SoundCloud `oauth_token` using the saved persistent Chromium auth
/// profile (`--headless=new`) when SoundCloud rotates the web session cookie.
/// Terminates the headless browser immediately after grabbing the fresh token (0 MB left in RAM).
pub async fn refresh_oauth_token_silently(
    proxy_url: Option<&str>,
    rejected: Option<&str>,
) -> Option<String> {
    let _guard = PROFILE_LOCK.lock().await;
    let profile_dir = persistent_auth_profile_dir()?;
    if !profile_dir.exists() {
        return None;
    }
    let browser_bin = find_browser_executable().await?;
    let debug_port = allocate_ephemeral_port().ok()?;

    info!("Attempting silent SoundCloud session refresh via saved auth profile...");
    let mut window = TempChromiumWindow::launch_persistent(
        &browser_bin,
        "https://soundcloud.com/discover",
        "800,600",
        &[
            "--headless=new".to_string(),
            format!("--remote-debugging-port={debug_port}"),
            "--disable-gpu".to_string(),
            "--disable-background-networking".to_string(),
        ],
        proxy_url,
        false,
        true,
    )
    .ok()?;

    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()?;
    let version_endpoint = format!("http://127.0.0.1:{debug_port}/json/version");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let mut refreshed: Option<String> = None;

    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(_)) = window.child.try_wait() {
            break;
        }
        if let Ok(resp) = http.get(&version_endpoint).send().await {
            if let Ok(info) = resp.json::<CdpVersionInfo>().await {
                if let Some(ws_url) = info.ws_url {
                    if let Ok(Ok(Some(token))) = tokio::time::timeout(
                        Duration::from_secs(2),
                        poll_cookies_over_cdp(&ws_url, rejected),
                    )
                    .await
                    {
                        refreshed = Some(token);
                        window.finish_login(&ws_url).await;
                        break;
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
    }

    window.close().await;
    refreshed
}

/// Removes the persistent Chromium auth profile from disk (called on explicit Logout).
pub fn clear_persistent_auth_profile() {
    if let Some(dir) = persistent_auth_profile_dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn persistent_auth_profile_dir() -> Option<PathBuf> {
    scpulse_core::app_data_dir()
        .ok()
        .map(|d| d.join("auth_profile"))
}

/// Isolated Chromium `--app` window (either ephemeral temp profile or persistent `auth_profile`).
struct TempChromiumWindow {
    child: tokio::process::Child,
    profile: PathBuf,
    delete_on_close: bool,
}

impl TempChromiumWindow {
    fn launch(
        bin: &std::path::Path,
        profile_prefix: &str,
        app_url: &str,
        window_size: &str,
        extra_args: &[String],
        proxy_url: Option<&str>,
        bypass_local_proxy: bool,
    ) -> Result<Self, WebViewAuthError> {
        let profile = create_private_temp_dir(profile_prefix)?;
        Self::spawn_with_profile(
            bin,
            profile,
            true,
            app_url,
            window_size,
            extra_args,
            proxy_url,
            bypass_local_proxy,
            false,
        )
    }

    fn launch_persistent(
        bin: &std::path::Path,
        app_url: &str,
        window_size: &str,
        extra_args: &[String],
        proxy_url: Option<&str>,
        bypass_local_proxy: bool,
        headless: bool,
    ) -> Result<Self, WebViewAuthError> {
        let profile = match persistent_auth_profile_dir() {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                dir
            }
            None => create_private_temp_dir("scpulse_login")?,
        };
        let delete_on_close = persistent_auth_profile_dir().as_ref() != Some(&profile);
        Self::spawn_with_profile(
            bin,
            profile,
            delete_on_close,
            app_url,
            window_size,
            extra_args,
            proxy_url,
            bypass_local_proxy,
            headless,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_with_profile(
        bin: &std::path::Path,
        profile: PathBuf,
        delete_on_close: bool,
        app_url: &str,
        window_size: &str,
        extra_args: &[String],
        proxy_url: Option<&str>,
        bypass_local_proxy: bool,
        headless: bool,
    ) -> Result<Self, WebViewAuthError> {
        let mut cmd = Command::new(bin);
        if headless {
            cmd.arg(app_url);
        } else {
            cmd.arg(format!("--app={app_url}"));
        }
        cmd.arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!("--window-size={window_size}"))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--disable-sync")
            .args(extra_args);

        if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
            cmd.arg(format!("--proxy-server={}", proxy.trim()));
            if bypass_local_proxy {
                cmd.arg("--proxy-bypass-list=127.0.0.1;localhost");
            }
        }

        match cmd
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
        {
            Ok(child) => Ok(Self {
                child,
                profile,
                delete_on_close,
            }),
            Err(e) => {
                if delete_on_close {
                    let _ = std::fs::remove_dir_all(&profile);
                }
                Err(WebViewAuthError::ProcessError(e.to_string()))
            }
        }
    }

    async fn finish_login(&mut self, ws_url: &str) {
        // Let the website finish sign-in, then allow Chromium to flush its profile.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let _ = tokio::time::timeout(Duration::from_secs(2), close_browser_over_cdp(ws_url)).await;
        let _ = tokio::time::timeout(Duration::from_secs(5), self.child.wait()).await;
    }

    /// Terminates the browser process tree and deletes the profile directory if ephemeral.
    async fn close(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
        if self.delete_on_close {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Err(err) = std::fs::remove_dir_all(&self.profile) {
                warn!(
                    "Could not immediately delete temp auth profile {}: {err}",
                    self.profile.display()
                );
            }
        }
    }
}

fn create_private_temp_dir(prefix: &str) -> Result<PathBuf, WebViewAuthError> {
    let token = generate_session_token();
    let dir = std::env::temp_dir().join(format!("{prefix}_{token}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(&dir).map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;
    }
    Ok(dir)
}

fn allocate_ephemeral_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

/// Validates that a DataDome CAPTCHA URL is `https://` on `captcha-delivery.com` (or a subdomain)
/// and returns `(canonical_url, expected_origin)` for iframe embedding and `ev.origin` checking.
pub(crate) fn validate_captcha_url(raw: &str) -> Option<(String, String)> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "captcha-delivery.com" && !host.ends_with(".captcha-delivery.com") {
        return None;
    }
    let origin = parsed.origin().ascii_serialization();
    Some((parsed.into(), origin))
}

fn escape_html_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn generate_session_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let a = RandomState::new().build_hasher().finish();
    let b = RandomState::new().build_hasher().finish();
    format!("{a:016x}{b:016x}")
}

/// Reads an HTTP/1.1 request (headers + `Content-Length` body, capped at 64 KiB) from `stream`.
async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Option<(String, String)> {
    const MAX_HEADER_BYTES: usize = 16 * 1024;
    const MAX_BODY_BYTES: usize = 64 * 1024;

    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEADER_BYTES {
            return None;
        }
    };

    let headers = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0)
        .min(MAX_BODY_BYTES);

    let target_len = header_end + content_length;
    while buf.len() < target_len {
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            break;
        }
        let remaining = target_len - buf.len();
        buf.extend_from_slice(&chunk[..n.min(remaining)]);
    }

    let body = String::from_utf8_lossy(&buf[header_end..buf.len().min(target_len)]).into_owned();
    Some((headers, body))
}

/// Opens a visible temporary browser window hosting SoundCloud's DataDome CAPTCHA inside an `<iframe>`
/// served from `127.0.0.1` so DataDome's `window.parent.postMessage` delivers the issued `datadome`
/// cookie immediately when the user solves the challenge, then closes the browser (0 MB left in RAM).
pub async fn solve_datadome_captcha_in_window(
    captcha_url: &str,
    user_agent: &str,
    proxy_url: Option<&str>,
) -> Result<String, WebViewAuthError> {
    let (canonical_captcha_url, expected_origin) =
        validate_captcha_url(captcha_url).ok_or_else(|| {
            WebViewAuthError::ProcessError("Invalid or untrusted CAPTCHA URL".to_string())
        })?;

    let browser_bin = find_browser_executable().await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;
    let local_port = listener
        .local_addr()
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?
        .port();

    let (done_tx, mut done_rx) = tokio::sync::oneshot::channel::<String>();
    let done_tx_slot = std::sync::Arc::new(tokio::sync::Mutex::new(Some(done_tx)));
    let session_token = generate_session_token();
    let iframe_src_escaped = escape_html_attr(&canonical_captcha_url);
    let expected_origin_json = serde_json::to_string(&expected_origin)
        .unwrap_or_else(|_| "\"https://geo.captcha-delivery.com\"".to_string());

    let html_page = format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<title>SCPulse — SoundCloud Verification</title>
<style>
html, body {{ margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: #141418; }}
iframe {{ border: 0; width: 100%; height: 100%; display: block; }}
</style>
</head>
<body>
<iframe src="{iframe_src_escaped}" allow="autoplay; fullscreen"></iframe>
<script>
const EXPECTED_ORIGIN = {expected_origin_json};
const SESSION_TOKEN = "{session_token}";
window.addEventListener("message", function(ev) {{
  try {{
    if (ev.origin !== EXPECTED_ORIGIN) return;
    var payload = (typeof ev.data === "string") ? ev.data : JSON.stringify(ev.data);
    if (payload && payload.indexOf("datadome=") !== -1) {{
      fetch("/done", {{
        method: "POST",
        headers: {{ "X-SCPulse-Token": SESSION_TOKEN }},
        body: payload
      }}).catch(function(){{}});
    }}
  }} catch (e) {{}}
}});
</script>
</body>
</html>"#
    );

    let server_task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let html = html_page.clone();
            let slot = done_tx_slot.clone();
            let expected_token = session_token.clone();
            tokio::spawn(async move {
                let Some((headers, body)) = read_http_request(&mut stream).await else {
                    return;
                };
                if headers.starts_with("POST /done") {
                    let token_ok = headers.lines().any(|line| {
                        line.split_once(':').is_some_and(|(k, v)| {
                            k.trim().eq_ignore_ascii_case("x-scpulse-token")
                                && v.trim() == expected_token
                        })
                    });
                    if !token_ok {
                        let resp =
                            "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden";
                        let _ = stream.write_all(resp.as_bytes()).await;
                        return;
                    }
                    if let Some(cookie_val) = extract_datadome_value(&body) {
                        if let Some(tx) = slot.lock().await.take() {
                            let _ = tx.send(cookie_val);
                        }
                    }
                    let resp =
                        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
                    let _ = stream.write_all(resp.as_bytes()).await;
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        html.len(),
                        html
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            });
        }
    });

    info!(
        "Opening visible browser window for user CAPTCHA verification (127.0.0.1:{local_port})..."
    );

    let captcha_local_url = format!("http://127.0.0.1:{local_port}/");
    let mut window = match browser_bin {
        Some(bin) => Some(TempChromiumWindow::launch(
            &bin,
            "scpulse_captcha",
            &captcha_local_url,
            "480,660",
            &[format!("--user-agent={user_agent}")],
            proxy_url,
            true,
        )?),
        None => {
            open_url_in_system_browser(&captcha_local_url)
                .map_err(WebViewAuthError::BrowserNotFound)?;
            None
        }
    };

    let result = if let Some(win) = window.as_mut() {
        tokio::select! {
            res = &mut done_rx => {
                match res {
                    Ok(cookie) => {
                        info!("User completed CAPTCHA; received datadome cookie via postMessage!");
                        Ok(cookie)
                    }
                    Err(_) => Err(WebViewAuthError::CancelledByUser),
                }
            }
            _ = win.child.wait() => {
                Err(WebViewAuthError::CancelledByUser)
            }
            _ = tokio::time::sleep(Duration::from_secs(180)) => {
                Err(WebViewAuthError::TimedOut)
            }
        }
    } else {
        tokio::select! {
            res = &mut done_rx => {
                match res {
                    Ok(cookie) => {
                        info!("User completed CAPTCHA in default browser; received datadome cookie!");
                        Ok(cookie)
                    }
                    Err(_) => Err(WebViewAuthError::CancelledByUser),
                }
            }
            _ = tokio::time::sleep(Duration::from_secs(180)) => {
                Err(WebViewAuthError::TimedOut)
            }
        }
    };

    server_task.abort();
    if let Some(win) = window {
        win.close().await;
    }

    result
}

pub(crate) fn extract_datadome_value(raw: &str) -> Option<String> {
    let idx = raw.find("datadome=")?;
    let after = &raw[idx + "datadome=".len()..];
    let val: String = after
        .chars()
        .take_while(|&c| c != ';' && c != '"' && c != '\'' && c != '}' && !c.is_whitespace())
        .collect();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

fn usable_session(domain: &str, value: &str, rejected: Option<&str>) -> bool {
    let host = domain.trim_start_matches('.');
    (host == "soundcloud.com" || host.ends_with(".soundcloud.com"))
        && !value.trim().is_empty()
        && Some(value) != rejected
}

async fn poll_cookies_over_cdp(
    ws_url: &str,
    rejected: Option<&str>,
) -> Result<Option<String>, String> {
    let response = cdp_single_command(ws_url, r#"{"id":1,"method":"Storage.getCookies"}"#).await?;
    let json: serde_json::Value =
        serde_json::from_str(&response).map_err(|e| format!("Invalid CDP JSON: {e}"))?;

    if let Some(cookies) = json
        .get("result")
        .and_then(|r| r.get("cookies"))
        .and_then(|c| c.as_array())
    {
        for cookie in cookies {
            let name = cookie.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let domain = cookie.get("domain").and_then(|v| v.as_str()).unwrap_or("");
            let value = cookie.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if name == "oauth_token" && usable_session(domain, value, rejected) {
                return Ok(Some(value.to_string()));
            }
        }
    }
    Ok(None)
}

async fn close_browser_over_cdp(ws_url: &str) -> Result<(), String> {
    let _ = cdp_single_command(ws_url, r#"{"id":2,"method":"Browser.close"}"#).await;
    Ok(())
}

/// Minimal zero-dependency RFC 6455 localhost WebSocket single-RPC helper for CDP.
async fn cdp_single_command(ws_url: &str, payload: &str) -> Result<String, String> {
    let parsed = url::Url::parse(ws_url).map_err(|e| e.to_string())?;
    let host = parsed.host_str().unwrap_or("127.0.0.1");
    let port = parsed.port().ok_or_else(|| "Missing WS port".to_string())?;
    let path = parsed.path();

    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(|e| e.to_string())?;

    let handshake = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(handshake.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    // Read HTTP 101 response headers until \r\n\r\n
    let mut header_buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while !header_buf.ends_with(b"\r\n\r\n") {
        stream
            .read_exact(&mut byte)
            .await
            .map_err(|e| e.to_string())?;
        header_buf.push(byte[0]);
        if header_buf.len() > 8192 {
            return Err("WebSocket handshake header overflow".into());
        }
    }
    let status_line = String::from_utf8_lossy(&header_buf);
    if !status_line.starts_with("HTTP/1.1 101") {
        return Err(format!(
            "WebSocket handshake failed: {}",
            status_line.lines().next().unwrap_or("invalid response")
        ));
    }

    let frame = encode_masked_ws_text_frame(payload.as_bytes());
    stream.write_all(&frame).await.map_err(|e| e.to_string())?;

    let reply = read_unmasked_ws_frame(&mut stream).await?;
    debug!("CDP reply len: {} bytes", reply.len());
    String::from_utf8(reply).map_err(|e| e.to_string())
}

pub(crate) fn encode_masked_ws_text_frame(payload: &[u8]) -> Vec<u8> {
    let mask_key: [u8; 4] = [0x37, 0xFA, 0x21, 0x3D];
    let len = payload.len();
    let mut frame = Vec::with_capacity(len + 14);
    frame.push(0x81); // FIN + Text opcode

    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }

    frame.extend_from_slice(&mask_key);
    for (i, &b) in payload.iter().enumerate() {
        frame.push(b ^ mask_key[i % 4]);
    }
    frame
}

async fn read_unmasked_ws_frame(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    const MAX_WS_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

    let mut hdr = [0u8; 2];
    stream
        .read_exact(&mut hdr)
        .await
        .map_err(|e| e.to_string())?;

    let opcode = hdr[0] & 0x0F;
    if opcode == 0x8 {
        return Err("WebSocket closed by peer".into());
    }

    let masked = (hdr[1] & 0x80) != 0;
    let len_code = (hdr[1] & 0x7F) as usize;

    let payload_len: usize = if len_code < 126 {
        len_code
    } else if len_code == 126 {
        let mut ext = [0u8; 2];
        stream
            .read_exact(&mut ext)
            .await
            .map_err(|e| e.to_string())?;
        u16::from_be_bytes(ext) as usize
    } else {
        let mut ext = [0u8; 8];
        stream
            .read_exact(&mut ext)
            .await
            .map_err(|e| e.to_string())?;
        let raw = u64::from_be_bytes(ext);
        usize::try_from(raw).map_err(|_| "WebSocket payload length overflow".to_string())?
    };

    if payload_len > MAX_WS_PAYLOAD_BYTES {
        return Err(format!(
            "WebSocket payload too large ({payload_len} bytes > {MAX_WS_PAYLOAD_BYTES})"
        ));
    }

    let mut mask = [0u8; 4];
    if masked {
        stream
            .read_exact(&mut mask)
            .await
            .map_err(|e| e.to_string())?;
    }

    let mut data = vec![0u8; payload_len];
    stream
        .read_exact(&mut data)
        .await
        .map_err(|e| e.to_string())?;

    if masked {
        for (i, b) in data.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewal_ignores_rejected_session_and_other_domains() {
        assert!(!usable_session(".soundcloud.com", "old", Some("old")));
        assert!(!usable_session("notsoundcloud.com", "new", None));
        assert!(!usable_session("soundcloud.com.test", "new", None));
        assert!(usable_session(".soundcloud.com", "new", Some("old")));
    }

    #[test]
    fn websocket_frame_encoding_roundtrip() {
        let msg = br#"{"id":1,"method":"Storage.getCookies"}"#;
        let encoded = encode_masked_ws_text_frame(msg);
        assert_eq!(encoded[0], 0x81);
        assert_eq!(encoded[1], 0x80 | (msg.len() as u8));
        let mask = &encoded[2..6];
        let decoded: Vec<u8> = encoded[6..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i % 4])
            .collect();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn extracts_datadome_cookie_from_postmessage_json() {
        let msg = r#"{"eventType":"passed","cookie":"datadome=AbCdEf123456_xyz~789; Max-Age=31536000; Domain=.soundcloud.com; Path=/"}"#;
        assert_eq!(
            extract_datadome_value(msg).as_deref(),
            Some("AbCdEf123456_xyz~789")
        );
    }
}
