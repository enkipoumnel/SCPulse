mod api_types;
mod client;
pub mod media;
pub mod webview_auth;

pub use client::{
    has_supported_stream, ResolvedResource, ResolvedStream, ScError, SoundCloudClient, USER_AGENT,
};
pub use webview_auth::{
    clear_persistent_auth_profile, login_via_temporary_webview, refresh_oauth_token_silently,
    solve_datadome_captcha_in_window, WebViewAuthError,
};
