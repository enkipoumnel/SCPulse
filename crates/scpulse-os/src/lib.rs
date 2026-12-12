//! Windows gaming OS integrations (Stage 2):
//! - Global Hotkeys (`Ctrl+Alt+Arrows/Space/L`)
//! - Windows System Media Transport Controls (SMTC / `Win+G` Xbox Game Bar)
//! - System Tray icon & Game Mode lifecycle
//! - Click-through Win32 OSD toast (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`)
//! - Discord Rich Presence over Windows Named Pipe

use scpulse_core::{CoreEvent, PlayerCommand};
use tokio::sync::{broadcast, mpsc};
use tracing::debug;

pub async fn spawn_os_integrations_stub(
    _cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    mut event_rx: broadcast::Receiver<CoreEvent>,
) {
    tokio::spawn(async move {
        while let Ok(ev) = event_rx.recv().await {
            if let CoreEvent::ShowOsdToast { title, subtitle, .. } = ev {
                debug!("[OSD Preview] {title} — {subtitle}");
            }
        }
    });
}
