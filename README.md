<p align="center">
  <img src="assets/scpulse-icon.png" width="112" height="112" alt="SCPulse" />
</p>

<h1 align="center">SCPulse</h1>

<p align="center">
  <strong>Ultra-lightweight native SoundCloud desktop player built in Rust for gamers on Windows &amp; Linux</strong><br/>
  <code>~97 MB RAM</code> with Vulkan GUI open &bull; <code>0.0% GPU</code> in Game Mode / Tray &bull; 2-thread async runtime
</p>

---

## Features

- **Real-Time 5-Band Biquad Equalizer** — `60 Hz`, `230 Hz`, `910 Hz`, `3.6 kHz`, `14 kHz` with 7 presets (`Плоский`, `Bass Boost`, `Phonk / Trap`, `Вокал`, `Электроника`, `Рок`, `Ночной`), manual `-12..+12 dB` sliders, soft `tanh` headroom limiter, and 1-click toggle back to your previous tab/fullscreen view.
- **Fullscreen Live Lyrics + Genius Fallback** — synced LRC lyrics via `lrclib.net` with automatic fallback to **Genius**, blurred track cover backdrop, automatic cover-extracted accent colors, calm Apple-Music-style ambient gradient motion + subtle cover float (with 1-click toggle).
- **Winter Mode (Snowfall)** — 1-click snowflake toggle in the titlebar & Settings for gentle mouse-transparent falling snow across the UI with frosty ice-blue accents.
- **Personal SoundCloud Hub** — Likes (preserving local likes across syncs), Playlists, Stream feed, «Моя волна» recommendations, «Для вас» genre/mood mixes, clickable Artist Profiles, and Favorite/Followed Artists.
- **Persistent Zero-RAM Auth** — isolated Chromium login profile (`0 MB` left in RAM after closing) with silent headless token refresh so you never have to re-login manually.
- **High-Priority Audio Engine & Smooth Crossfade** — pure-Rust `Symphonia` streaming decoder (160 kbps AAC HQ prioritized), equal-power **Crossfade (1–5 s)** between tracks, 3-second PCM buffer, elevated audio thread priority (zero Alt+Tab stutters), sample-accurate HLS seeking, and optional LRU offline disk cache.
- **Unobtrusive Update Checker** — checks GitHub Releases silently on startup and offers 1-click download when a new version is out.
- **Game Mode & Cross-Platform OS Integrations**:
  - **Windows:** Single-instance Win32 Mutex guard, custom dark-purple System Tray menu, Global Gaming Hotkeys (`Ctrl+Alt+Space/Arrows/L`), Windows SMTC (`Win+G` Game Bar & media keys), Click-Through Borderless OSD toast, Discord Rich Presence, Autostart.
  - **Linux:** Native Wayland/X11 GUI (`iced` Vulkan/tiny-skia), ALSA/PipeWire audio, `notify-send` desktop OSD toasts, Discord Rich Presence, XDG autostart (`~/.config/autostart/scpulse.desktop`), `0600` token storage, and `.desktop` launcher + 256×256 icon (`linux/install.sh`).

## Quick Start

### Windows
Download the ready-to-run **`SCPulse.exe`** from [GitHub Releases](https://github.com/enkipoumnel/SCPulse/releases/latest) (no Rust or dependencies required), or build from source:
```powershell
cargo build --release -p scpulse-app
.\target\release\scpulse.exe
```

### Linux (Ubuntu / Debian)
```bash
sudo apt install pkg-config libasound2-dev libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
./linux/install.sh
scpulse gui
```

### CLI Commands
```bash
scpulse login                  # Sign in via temporary isolated browser window
scpulse likes                  # Stream your Liked Tracks
scpulse search "kavinsky"      # Search SoundCloud
scpulse play "home resonance"  # Play a track or SoundCloud URL
scpulse tray                   # Launch minimized to System Tray (Game Mode)
```

## Workspace Architecture

- `crates/scpulse-core` — Domain models, `AppConfig` & `EqSettings`, OS credential store (Windows Credential Manager / Linux `0600` file), pure-Rust ACID cache (`redb`), LRC parser, procedural multi-res app icon.
- `crates/scpulse-sc` — SoundCloud `api-v2` client (auto `client_id` refresh, network auto-retry, Likes/Playlists/Stream/Artists, persistent isolated Chromium auth, LRCLIB + Genius lyrics).
- `crates/scpulse-audio` — `.m3u8` HLS prefetcher, `Symphonia` decoder, lock-free 5-band biquad EQ, real-time audio telemetry, dedicated playback thread (WASAPI / ALSA / PipeWire), LRU offline audio cache.
- `crates/scpulse-os` — Cross-platform OS integrations (Win32 Tray/Hotkeys/SMTC/OSD/Single-Instance Mutex + Linux `notify-send`/XDG autostart + Discord Rich Presence).
- `crates/scpulse-ui` — Native frameless Rust GUI (`iced` 0.13 with Vulkan/tiny-skia, adaptive FPS, blurred cover & accent extraction, ambient motion & winter snow overlays).
- `crates/scpulse-app` — Core controller, CLI & desktop binary.
