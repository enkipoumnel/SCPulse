# SCPulse

Ultra-lightweight native Windows SoundCloud player built in **Rust** specifically for gamers (`0.0% GPU` in tray/background, `~12–20 MB RAM`, constrained 2-thread async runtime, zero persistent WebView/Chromium processes).

## Workspace Architecture

- `crates/scpulse-core` — Domain models (`Track`, `Playlist`, `UserProfile`), gaming configuration, Windows Credential Manager integration (`keyring`), and sub-50ms pure-Rust ACID cache (`redb`).
- `crates/scpulse-sc` — SoundCloud `api-v2` client (auto `client_id` extraction & refresh, `oauth_token` personal account sync, Likes, Playlists with batch stub hydration, Stream feed, Track Station radio, and temporary isolated Edge/WebView login that leaves `0 MB` in RAM after sign-in).
- `crates/scpulse-audio` — `.m3u8` HLS parser, bounded 4-segment RAM ring prefetcher (~640 KB RAM, zero SSD writes), pure-Rust `Symphonia` streaming decoder, and dedicated Windows WASAPI Shared Mode playback thread.
- `crates/scpulse-os` — Windows gaming integrations (Global Hotkeys, Windows SMTC / `Win+G` Xbox Game Bar, System Tray, Click-Through Borderless Win32 OSD toast, Discord Rich Presence).
- `crates/scpulse-ui` — Native zero-VRAM Rust GUI (`iced` daemon + `tiny-skia` CPU renderer).
- `crates/scpulse-app` — Application controller & executable (`scpulse`).

## Stage 1 CLI Usage

```powershell
# 1. Sign in once via isolated temporary login window (process terminates & frees 100% RAM right after login)
cargo run --release -- login

# 2. Stream your personal SoundCloud Liked Tracks
cargo run --release -- likes

# 3. Search or stream any track / playlist URL
cargo run --release -- search "kavinsky nightcall"
cargo run --release -- play "home resonance"
```
