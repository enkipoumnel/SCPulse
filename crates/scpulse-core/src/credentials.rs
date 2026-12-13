use anyhow::{Context, Result};
#[cfg(not(windows))]
use std::path::PathBuf;
use tracing::warn;

#[cfg(windows)]
const SERVICE_NAME: &str = "SCPulse";
#[cfg(windows)]
const OAUTH_USER_KEY: &str = "soundcloud_oauth_token";

/// Manages secure storage of the user's SoundCloud `oauth_token`:
/// - Windows: Windows Credential Manager (`keyring`)
/// - Linux/macOS: `0600`-permissioned token file inside the user's app data directory
pub struct CredentialStore;

#[cfg(not(windows))]
fn token_file_path() -> Option<PathBuf> {
    crate::app_data_dir()
        .ok()
        .map(|dir| dir.join("oauth_token"))
}

impl CredentialStore {
    pub fn save_oauth_token(token: &str) -> Result<()> {
        let trimmed = token.trim().trim_start_matches("OAuth ").trim();

        #[cfg(windows)]
        {
            let entry = keyring::Entry::new(SERVICE_NAME, OAUTH_USER_KEY)
                .context("Failed to initialize Windows Credential Manager entry")?;
            entry
                .set_password(trimmed)
                .context("Failed to store SoundCloud OAuth token in Windows Credential Manager")?;
            Ok(())
        }

        #[cfg(not(windows))]
        {
            let path = token_file_path()
                .context("Could not determine local data directory for OAuth token")?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .context("Failed to create SCPulse data directory")?;
            }
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&path)
                    .context("Failed to create SoundCloud OAuth token file")?;
                // Tighten permissions in case the file already existed with broader mode
                file.set_permissions(std::fs::Permissions::from_mode(0o600))
                    .context("Failed to restrict OAuth token file permissions to 0600")?;
                file.write_all(trimmed.as_bytes())
                    .context("Failed to persist SoundCloud OAuth token")?;
            }
            #[cfg(not(unix))]
            {
                std::fs::write(&path, trimmed)
                    .context("Failed to persist SoundCloud OAuth token")?;
            }
            Ok(())
        }
    }

    pub fn load_oauth_token() -> Option<String> {
        #[cfg(windows)]
        {
            let entry = match keyring::Entry::new(SERVICE_NAME, OAUTH_USER_KEY) {
                Ok(e) => e,
                Err(err) => {
                    warn!("Keyring init warning: {err}");
                    return None;
                }
            };
            match entry.get_password() {
                Ok(token) if !token.trim().is_empty() => Some(token.trim().to_string()),
                Ok(_) => None,
                Err(keyring::Error::NoEntry) => None,
                Err(err) => {
                    warn!("Keyring read warning: {err}");
                    None
                }
            }
        }

        #[cfg(not(windows))]
        {
            let path = token_file_path()?;
            match std::fs::read_to_string(&path) {
                Ok(raw) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(err) => {
                    warn!(
                        "Could not read saved OAuth token ({}): {err}",
                        path.display()
                    );
                    None
                }
            }
        }
    }

    pub fn delete_oauth_token() -> Result<()> {
        #[cfg(windows)]
        {
            let entry = keyring::Entry::new(SERVICE_NAME, OAUTH_USER_KEY)
                .context("Failed to initialize Windows Credential Manager entry")?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(err) => {
                    Err(err).context("Failed to delete OAuth token from Credential Manager")
                }
            }
        }

        #[cfg(not(windows))]
        {
            if let Some(path) = token_file_path() {
                if path.exists() {
                    std::fs::remove_file(&path)
                        .context("Failed to delete stored SoundCloud OAuth token")?;
                }
            }
            Ok(())
        }
    }
}
