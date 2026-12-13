pub mod api_types;
pub mod client;
pub mod webview_auth;

pub use client::{ResolvedResource, ResolvedStream, ScError, SoundCloudClient, USER_AGENT};
pub use webview_auth::{
    login_via_temporary_webview, solve_datadome_captcha_in_window, WebViewAuthError,
};
