use anyhow::{Context, Result};
use tracing::warn;

const SERVICE_NAME: &str = "SCPulse";
const OAUTH_USER_KEY: &str = "soundcloud_oauth_token";

/// Manages secure storage of the user's SoundCloud `oauth_token` inside Windows Credential Manager.
pub struct CredentialStore;

impl CredentialStore {
    pub fn save_oauth_token(token: &str) -> Result<()> {
        let trimmed = token.trim().trim_start_matches("OAuth ").trim();
        let entry = keyring::Entry::new(SERVICE_NAME, OAUTH_USER_KEY)
            .context("Failed to initialize Windows Credential Manager entry")?;
        entry
            .set_password(trimmed)
            .context("Failed to store SoundCloud OAuth token in Windows Credential Manager")?;
        Ok(())
    }

    pub fn load_oauth_token() -> Option<String> {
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

    pub fn delete_oauth_token() -> Result<()> {
        let entry = keyring::Entry::new(SERVICE_NAME, OAUTH_USER_KEY)
            .context("Failed to initialize Windows Credential Manager entry")?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err).context("Failed to delete OAuth token from Credential Manager"),
        }
    }
}
