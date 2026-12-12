use scpulse_core::{PlaybackStatus, PlayerCommand, Track};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, warn};
use windows_sys::Win32::Foundation::HWND;

/// Native Windows System Media Transport Controls (SMTC) bridge.
/// Powers `Win+G` Xbox Game Bar, Windows 10/11 volume flyout, and hardware media keys.
pub struct SmtcBridge {
    controls: MediaControls,
}

impl SmtcBridge {
    pub fn try_new(hwnd: HWND, cmd_tx: mpsc::UnboundedSender<PlayerCommand>) -> Option<Self> {
        let config = PlatformConfig {
            dbus_name: "scpulse",
            display_name: "SCPulse",
            hwnd: Some(hwnd as *mut core::ffi::c_void),
        };

        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(err) => {
                warn!("Windows SMTC initialization skipped: {err:?}");
                return None;
            }
        };

        if let Err(err) = controls.attach(move |event: MediaControlEvent| match event {
            MediaControlEvent::Play => {
                let _ = cmd_tx.send(PlayerCommand::Resume);
            }
            MediaControlEvent::Pause => {
                let _ = cmd_tx.send(PlayerCommand::Pause);
            }
            MediaControlEvent::Toggle => {
                let _ = cmd_tx.send(PlayerCommand::TogglePlayPause);
            }
            MediaControlEvent::Next => {
                let _ = cmd_tx.send(PlayerCommand::Next);
            }
            MediaControlEvent::Previous => {
                let _ = cmd_tx.send(PlayerCommand::Previous);
            }
            MediaControlEvent::Stop => {
                let _ = cmd_tx.send(PlayerCommand::Stop);
            }
            _ => {}
        }) {
            warn!("Windows SMTC event attach failed: {err:?}");
            return None;
        }

        info!("Windows SMTC (Win+G Game Bar & hardware media keys) active");
        Some(Self { controls })
    }

    pub fn set_track_metadata(&mut self, track: &Track) {
        let cover_url = track.artwork_high();
        let meta = MediaMetadata {
            title: Some(&track.title),
            artist: Some(&track.artist),
            album: Some("SoundCloud"),
            cover_url: cover_url.as_deref(),
            duration: if track.duration_ms > 0 {
                Some(Duration::from_millis(track.duration_ms))
            } else {
                None
            },
        };
        if let Err(err) = self.controls.set_metadata(meta) {
            warn!("SMTC set_metadata warning: {err:?}");
        }
    }

    pub fn set_playback_status(&mut self, status: PlaybackStatus, position_ms: u64) {
        let progress = Some(MediaPosition(Duration::from_millis(position_ms)));
        let state = match status {
            PlaybackStatus::Playing | PlaybackStatus::Buffering => {
                MediaPlayback::Playing { progress }
            }
            PlaybackStatus::Paused => MediaPlayback::Paused { progress },
            PlaybackStatus::Stopped => MediaPlayback::Stopped,
        };
        if let Err(err) = self.controls.set_playback(state) {
            warn!("SMTC set_playback warning: {err:?}");
        }
    }
}
