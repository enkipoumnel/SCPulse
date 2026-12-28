pub mod config;
pub mod credentials;
pub mod db;
pub mod events;
pub mod icon;
pub mod listening;
pub mod lyrics;
pub mod models;
pub use listening::*;

pub use config::{AppConfig, EqSettings, HotkeyConfig, OsdCorner};
pub use credentials::CredentialStore;
pub use db::{LocalDb, MAX_HISTORY_ENTRIES};
pub use events::{
    CoreEvent, PlaybackStatus, PlayerCommand, PlayerSnapshot, RepeatMode, UiWindowCommand,
};
pub use models::{
    format_duration_ms, ArtistProfile, FavoriteArtist, Playlist, StreamProtocol, Track,
    Transcoding, UserProfile,
};

/// Resolves the canonical local application data directory shared by `LocalDb`,
/// `CredentialStore`, and `AudioDiskCache`.
pub fn app_data_dir() -> anyhow::Result<std::path::PathBuf> {
    if let Some(proj) = directories::ProjectDirs::from("com", "SCPulse", "SCPulse") {
        return Ok(proj.data_local_dir().to_path_buf());
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        return Ok(std::path::PathBuf::from(home).join(".local/share/scpulse"));
    }
    anyhow::bail!("Could not resolve SCPulse local application data directory")
}
