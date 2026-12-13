use serde::Deserialize;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tracing::{debug, info, warn};

#[derive(Debug, Error)]
pub enum WebViewAuthError {
    #[error("Открыто окно входа в браузере по умолчанию. Автозахват токена доступен для Chromium-браузеров; для Firefox/других браузеров скопируйте cookie `oauth_token` и вставьте в Настройках.")]
    OpenedInDefaultBrowser,
    #[error("Не удалось открыть браузер по умолчанию: {0}. Вы можете вставить oauth_token вручную в Настройках.")]
    BrowserNotFound(String),
    #[error("Окно входа было закрыто до завершения авторизации")]
    CancelledByUser,
    #[error("Время ожидания входа истекло (5 минут)")]
    TimedOut,
    #[error("Не удалось запустить окно входа: {0}")]
    ProcessError(String),
}

#[derive(Debug, Deserialize)]
struct CdpVersionInfo {
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

/// Launches an isolated, single-purpose Edge App-Mode login window (`--app=https://soundcloud.com/signin`)
/// in a separate OS process with a temporary profile directory.
///
/// As soon as SoundCloud sets the `oauth_token` cookie, the helper immediately kills the browser
/// process tree and wipes the temporary profile directory so **0 bytes of WebView/Edge remain in RAM**.
pub async fn login_via_temporary_webview(proxy_url: Option<&str>) -> Result<String, WebViewAuthError> {
    let Some(browser_bin) = find_browser_executable() else {
        open_url_in_system_browser("https://soundcloud.com/signin")
            .map_err(WebViewAuthError::BrowserNotFound)?;
        return Err(WebViewAuthError::OpenedInDefaultBrowser);
    };
    let debug_port = allocate_ephemeral_port().map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let temp_profile = std::env::temp_dir().join(format!("scpulse_login_{unique}"));
    std::fs::create_dir_all(&temp_profile)
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    info!(
        "Launching temporary isolated login window ({}) on local debug port {debug_port}",
        browser_bin.display()
    );

    let mut cmd = Command::new(&browser_bin);
    cmd.arg("--app=https://soundcloud.com/signin")
        .arg(format!("--user-data-dir={}", temp_profile.display()))
        .arg(format!("--remote-debugging-port={debug_port}"))
        .arg("--remote-allow-origins=*")
        .arg("--window-size=480,720")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-sync")
        .arg("--disable-background-networking");

    if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
        cmd.arg(format!("--proxy-server={}", proxy.trim()));
    }

    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    let version_endpoint = format!("http://127.0.0.1:{debug_port}/json/version");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    let mut extracted_token: Option<String> = None;

    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(_status)) = child.try_wait() {
            break;
        }

        if let Ok(resp) = http.get(&version_endpoint).send().await {
            if let Ok(info) = resp.json::<CdpVersionInfo>().await {
                if let Some(ws_url) = info.ws_url {
                    if let Ok(Some(token)) = poll_cookies_over_cdp(&ws_url).await {
                        info!("Captured SoundCloud oauth_token from temporary login window!");
                        extracted_token = Some(token);
                        // Politely request browser shutdown via CDP before hard-killing
                        let _ = close_browser_over_cdp(&ws_url).await;
                        break;
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_millis(650)).await;
    }

    // Ensure child process is completely terminated and temp profile is wiped from disk
    let _ = child.kill().await;
    let _ = child.wait().await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    if let Err(err) = std::fs::remove_dir_all(&temp_profile) {
        warn!("Could not immediately delete temp auth profile {}: {err}", temp_profile.display());
    }

    match extracted_token {
        Some(token) => Ok(token),
        None if tokio::time::Instant::now() >= deadline => Err(WebViewAuthError::TimedOut),
        None => Err(WebViewAuthError::CancelledByUser),
    }
}

/// Opens a URL in the OS default web browser (universal across Linux, Windows, macOS).
pub fn open_url_in_system_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    status
        .map(|_| ())
        .map_err(|e| format!("failed to launch system browser: {e}"))
}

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
fn default_linux_chromium_browser() -> Option<PathBuf> {
    // 1) Check $BROWSER environment variable
    if let Ok(browser_env) = std::env::var("BROWSER") {
        let first = browser_env.split(':').next().unwrap_or("").trim();
        let lower = first.to_ascii_lowercase();
        if ["chrom", "brave", "vivaldi", "edge", "opera", "thorium", "helium"]
            .iter()
            .any(|k| lower.contains(k))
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

    // 2) Query xdg-settings default-web-browser
    if let Ok(out) = std::process::Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
    {
        if out.status.success() {
            let desktop = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
            let mapped: &[&str] = if desktop.contains("brave") {
                &["brave", "brave-browser"]
            } else if desktop.contains("vivaldi") {
                &["vivaldi-stable", "vivaldi"]
            } else if desktop.contains("edge") {
                &["microsoft-edge-stable", "microsoft-edge"]
            } else if desktop.contains("chromium") {
                &["chromium", "chromium-browser"]
            } else if desktop.contains("chrome") {
                &["google-chrome-stable", "google-chrome"]
            } else if desktop.contains("opera") {
                &["opera"]
            } else if desktop.contains("thorium") {
                &["thorium-browser"]
            } else if desktop.contains("helium") {
                &["helium", "helium-browser"]
            } else {
                &[]
            };
            for bin in mapped {
                if let Some(found) = find_in_path(bin) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn find_browser_executable() -> Option<PathBuf> {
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
        return None;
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
        if let Some(default_bin) = default_linux_chromium_browser() {
            return Some(default_bin);
        }
        let linux_candidates = [
            "chromium",
            "chromium-browser",
            "google-chrome-stable",
            "google-chrome",
            "brave",
            "brave-browser",
            "vivaldi-stable",
            "vivaldi",
            "microsoft-edge-stable",
            "microsoft-edge",
            "opera",
            "thorium-browser",
        ];
        for bin in linux_candidates {
            if let Some(found) = find_in_path(bin) {
                return Some(found);
            }
        }
        None
    }
}

fn allocate_ephemeral_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

/// Opens a visible temporary browser window hosting SoundCloud's DataDome CAPTCHA inside an `<iframe>`
/// served from `127.0.0.1` so DataDome's `window.parent.postMessage` delivers the issued `datadome`
/// cookie immediately when the user solves the challenge, then closes the browser (0 MB left in RAM).
pub async fn solve_datadome_captcha_in_window(
    captcha_url: &str,
    user_agent: &str,
    proxy_url: Option<&str>,
) -> Result<String, WebViewAuthError> {
    let browser_bin = find_browser_executable();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;
    let local_port = listener
        .local_addr()
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?
        .port();

    let (done_tx, mut done_rx) = tokio::sync::oneshot::channel::<String>();
    let done_tx_slot = std::sync::Arc::new(tokio::sync::Mutex::new(Some(done_tx)));
    let iframe_src_escaped = captcha_url
        .replace('&', "&amp;")
        .replace('"', "&quot;");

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
window.addEventListener("message", function(ev) {{
  try {{
    var payload = (typeof ev.data === "string") ? ev.data : JSON.stringify(ev.data);
    if (payload && payload.indexOf("datadome=") !== -1) {{
      fetch("/done", {{ method: "POST", body: payload }}).catch(function(){{}});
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
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("POST /done") {
                    let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
                    if let Some(cookie_val) = extract_datadome_value(body) {
                        if let Some(tx) = slot.lock().await.take() {
                            let _ = tx.send(cookie_val);
                        }
                    }
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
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

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let temp_profile = std::env::temp_dir().join(format!("scpulse_captcha_{unique}"));
    std::fs::create_dir_all(&temp_profile)
        .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?;

    info!("Opening visible browser window for user CAPTCHA verification (127.0.0.1:{local_port})...");

    let captcha_local_url = format!("http://127.0.0.1:{local_port}/");
    let mut child = if let Some(bin) = browser_bin {
        let mut cmd = Command::new(&bin);
        cmd.arg(format!("--app={captcha_local_url}"))
            .arg(format!("--user-data-dir={}", temp_profile.display()))
            .arg(format!("--user-agent={user_agent}"))
            .arg("--window-size=480,660")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--disable-sync");

        if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
            cmd.arg(format!("--proxy-server={}", proxy.trim()))
                .arg("--proxy-bypass-list=127.0.0.1;localhost");
        }

        Some(
            cmd.stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| WebViewAuthError::ProcessError(e.to_string()))?,
        )
    } else {
        open_url_in_system_browser(&captcha_local_url)
            .map_err(WebViewAuthError::BrowserNotFound)?;
        None
    };

    let result = if let Some(ref mut proc_child) = child {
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
            _ = proc_child.wait() => {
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
    if let Some(mut proc_child) = child {
        let _ = proc_child.kill().await;
        let _ = proc_child.wait().await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let _ = std::fs::remove_dir_all(&temp_profile);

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

async fn poll_cookies_over_cdp(ws_url: &str) -> Result<Option<String>, String> {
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
            if name == "oauth_token" && domain.contains("soundcloud.com") && !value.is_empty() {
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
    let mut hdr = [0u8; 2];
    stream
        .read_exact(&mut hdr)
        .await
        .map_err(|e| e.to_string())?;

    let masked = (hdr[1] & 0x80) != 0;
    let len_code = (hdr[1] & 0x7F) as usize;

    let payload_len = if len_code < 126 {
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
        u64::from_be_bytes(ext) as usize
    };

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
