use scpulse_core::{CoreEvent, PlaybackStatus, Track};
use serde_json::json;
#[cfg(windows)]
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tracing::{debug, info};

/// Public SoundCloud Discord Rich Presence Application ID (can be overridden via `SCPULSE_DISCORD_APP_ID`).
const DEFAULT_DISCORD_APP_ID: &str = "1090770350251458592";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

#[cfg(windows)]
type IpcStream = File;
#[cfg(unix)]
type IpcStream = UnixStream;

/// Spawns a zero-overhead Discord Rich Presence bridge over Windows Named Pipe (`\\.\pipe\discord-ipc-*`)
/// or Linux/macOS Unix domain sockets (`$XDG_RUNTIME_DIR/discord-ipc-*`, Flatpak, Snap, `/tmp`).
/// Never blocks playback and stays completely silent when Discord is not running.
pub fn spawn_discord_rpc(mut event_rx: broadcast::Receiver<CoreEvent>, mut enabled: bool) {
    let client_id = std::env::var("SCPULSE_DISCORD_APP_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DISCORD_APP_ID.to_string());

    let spawn_res = std::thread::Builder::new()
        .name("scpulse-discord-rpc".into())
        .spawn(move || {
            let mut pipe: Option<IpcStream> = None;
            let mut last_connect_attempt: Option<std::time::Instant> = None;
            let mut active_track: Option<Track> = None;
            let mut nonce_counter: u64 = 1;

            loop {
                let ev = match event_rx.blocking_recv() {
                    Ok(ev) => ev,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                };

                match ev {
                    CoreEvent::ConfigUpdated(config) => {
                        enabled = config.discord_rpc_enabled;
                        if !enabled {
                            active_track = None;
                            if let Some(mut p) = pipe.take() {
                                nonce_counter += 1;
                                let _ = send_clear_activity(&mut p, nonce_counter);
                            }
                            last_connect_attempt = None;
                        }
                    }
                    _ if !enabled => continue,
                    CoreEvent::TrackStarted(track) => {
                        active_track = Some(*track.clone());
                        ensure_connected(&mut pipe, &mut last_connect_attempt, &client_id);
                        if let Some(p) = pipe.as_mut() {
                            nonce_counter += 1;
                            if send_playing_activity(p, &track, 0, nonce_counter).is_err() {
                                pipe = None;
                            }
                        }
                    }
                    CoreEvent::StateChanged(snap) => match snap.status {
                        PlaybackStatus::Paused | PlaybackStatus::Stopped => {
                            if let Some(p) = pipe.as_mut() {
                                nonce_counter += 1;
                                if send_clear_activity(p, nonce_counter).is_err() {
                                    pipe = None;
                                }
                            }
                        }
                        PlaybackStatus::Playing => {
                            if let Some(track) =
                                snap.current_track.as_ref().or(active_track.as_ref())
                            {
                                ensure_connected(&mut pipe, &mut last_connect_attempt, &client_id);
                                if let Some(p) = pipe.as_mut() {
                                    nonce_counter += 1;
                                    if send_playing_activity(
                                        p,
                                        track,
                                        snap.position_ms,
                                        nonce_counter,
                                    )
                                    .is_err()
                                    {
                                        pipe = None;
                                    }
                                }
                            }
                        }
                        PlaybackStatus::Buffering => {}
                    },
                    _ => {}
                }
            }

            if let Some(mut p) = pipe {
                let _ = write_ipc_frame(&mut p, OP_CLOSE, &json!({}));
            }
        });
    if let Err(err) = spawn_res {
        tracing::warn!("Failed to spawn Discord RPC thread: {err}");
    }
}

const RECONNECT_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(10);

#[cfg(windows)]
fn ensure_connected(
    pipe: &mut Option<IpcStream>,
    last_attempt: &mut Option<std::time::Instant>,
    client_id: &str,
) {
    if pipe.is_some() {
        return;
    }
    if last_attempt.is_some_and(|t| t.elapsed() < RECONNECT_COOLDOWN) {
        return;
    }
    *last_attempt = Some(std::time::Instant::now());
    for idx in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{idx}");
        if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) {
            let handshake = json!({
                "v": 1,
                "client_id": client_id,
            });
            if write_ipc_frame(&mut file, OP_HANDSHAKE, &handshake).is_ok()
                && read_ipc_frame(&mut file).is_ok()
            {
                info!("Connected to Discord Rich Presence on {path}");
                *pipe = Some(file);
                return;
            }
        }
    }
}

#[cfg(unix)]
fn ensure_connected(
    pipe: &mut Option<IpcStream>,
    last_attempt: &mut Option<std::time::Instant>,
    client_id: &str,
) {
    if pipe.is_some() {
        return;
    }
    if last_attempt.is_some_and(|t| t.elapsed() < RECONNECT_COOLDOWN) {
        return;
    }
    *last_attempt = Some(std::time::Instant::now());

    let mut base_dirs: Vec<String> = Vec::new();
    for env_key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim_end_matches('/').to_string();
            if !trimmed.is_empty() && !base_dirs.contains(&trimmed) {
                base_dirs.push(trimmed);
            }
        }
    }
    if !base_dirs.iter().any(|d| d == "/tmp") {
        base_dirs.push("/tmp".to_string());
    }

    let subdirs = [
        "",
        "/app/com.discordapp.Discord",
        "/app/com.discordapp.DiscordCanary",
        "/snap.discord",
        "/snap.discord-canary",
    ];

    for dir in &base_dirs {
        for sub in subdirs {
            for idx in 0..10 {
                let path = format!("{dir}{sub}/discord-ipc-{idx}");
                if let Ok(mut stream) = UnixStream::connect(&path) {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let handshake = json!({
                        "v": 1,
                        "client_id": client_id,
                    });
                    if write_ipc_frame(&mut stream, OP_HANDSHAKE, &handshake).is_ok()
                        && read_ipc_frame(&mut stream).is_ok()
                    {
                        info!("Connected to Discord Rich Presence on {path}");
                        *pipe = Some(stream);
                        return;
                    }
                }
            }
        }
    }
}

fn send_playing_activity(
    pipe: &mut IpcStream,
    track: &Track,
    position_ms: u64,
    nonce: u64,
) -> std::io::Result<()> {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let start_secs = now_secs.saturating_sub(position_ms / 1000);
    let end_secs = if track.duration_ms > 0 {
        Some(start_secs + (track.duration_ms / 1000))
    } else {
        None
    };

    let mut timestamps = serde_json::Map::new();
    timestamps.insert("start".into(), json!(start_secs));
    if let Some(end) = end_secs {
        timestamps.insert("end".into(), json!(end));
    }

    let mut assets = serde_json::Map::new();
    if let Some(art) = track.artwork_high() {
        assets.insert("large_image".into(), json!(art));
    }
    assets.insert("large_text".into(), json!("SCPulse • SoundCloud"));

    let mut activity = json!({
        "type": 2, // Listening
        "details": truncate_rpc(&track.title, 120),
        "state": truncate_rpc(&track.artist, 120),
        "timestamps": timestamps,
        "assets": assets,
    });

    if track.permalink_url.starts_with("https://") {
        activity["buttons"] = json!([{
            "label": "Listen on SoundCloud",
            "url": track.permalink_url,
        }]);
    }

    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity,
        },
        "nonce": format!("scpulse-{nonce}"),
    });

    debug!(
        "Updating Discord Rich Presence: {} — {}",
        track.artist, track.title
    );
    write_ipc_frame(pipe, OP_FRAME, &payload)?;
    read_ipc_frame(pipe)?;
    Ok(())
}

fn send_clear_activity(pipe: &mut IpcStream, nonce: u64) -> std::io::Result<()> {
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": null,
        },
        "nonce": format!("scpulse-clear-{nonce}"),
    });
    write_ipc_frame(pipe, OP_FRAME, &payload)?;
    read_ipc_frame(pipe)?;
    Ok(())
}

pub(crate) fn encode_ipc_frame(opcode: u32, payload: &serde_json::Value) -> Vec<u8> {
    let body = payload.to_string();
    let mut buf = Vec::with_capacity(8 + body.len());
    buf.extend_from_slice(&opcode.to_le_bytes());
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(body.as_bytes());
    buf
}

fn write_ipc_frame(
    pipe: &mut IpcStream,
    opcode: u32,
    payload: &serde_json::Value,
) -> std::io::Result<()> {
    let frame = encode_ipc_frame(opcode, payload);
    pipe.write_all(&frame)?;
    pipe.flush()
}

fn read_ipc_frame(pipe: &mut IpcStream) -> std::io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Discord IPC frame too large",
        ));
    }
    let mut data = vec![0u8; len];
    pipe.read_exact(&mut data)?;
    Ok((opcode, data))
}

fn truncate_rpc(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_discord_ipc_header_and_json() {
        let val = json!({"v": 1, "client_id": "123"});
        let frame = encode_ipc_frame(OP_HANDSHAKE, &val);
        let op = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
        assert_eq!(op, OP_HANDSHAKE);
        assert_eq!(len, frame.len() - 8);
    }
}
