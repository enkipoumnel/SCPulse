# SCPulse

Ultra-lightweight native **SoundCloud** desktop player built in **Rust** for gamers on **Windows & Linux**.

Designed to replace heavy Chromium/Electron browsers while gaming: `~97 MB RAM` with the Vulkan GUI open, and **`0.0% GPU`** with trimmed RAM when minimized to System Tray (**Game Mode**), constrained to a 2-thread async runtime so your game's CPU cores and FPS stay untouched.

## Features

- **Real-time 5-Band Biquad Equalizer** — `60 Hz`, `230 Hz`, `910 Hz`, `3.6 kHz`, `14 kHz` with 7 presets (`Плоский`, `Bass Boost`, `Phonk / Trap`, `Вокал`, `Электроника`, `Рок`, `Ночной`), manual `-12..+12 dB` sliders, and a soft `tanh` headroom limiter.
- **Fullscreen Live Lyrics + Genius Fallback** — synced LRC lyrics via `lrclib.net` with automatic fallback to **Genius** when a track isn't in LRCLIB, smooth Apple-Music-style scrolling, and an animated obsidian-violet flowing sand background.
- **Winter Mode (Snowfall)** — 1-click snowflake toggle in the titlebar & Settings for gentle falling snow across the UI with frosty ice-blue accents.
- **Personal SoundCloud Hub** — Likes (preserving local likes across syncs), Playlists, Stream feed, «Моя волна» recommendations, «Для вас» genre/mood mixes, clickable Artist Profiles, and Favorite/Followed Artists.
- **Persistent Zero-RAM Auth** — isolated Chromium login profile (`0 MB` left in RAM after closing) with silent headless token refresh so you don't have to sign in repeatedly.
- **High-Priority Audio Engine** — pure-Rust `Symphonia` streaming decoder (160 kbps AAC HQ prioritized), 3-second PCM buffer, elevated audio thread priority (zero Alt+Tab stutters), sample-accurate HLS seeking, and optional offline disk cache.
- **Game Mode & OS Integrations**:
  - **Windows:** System Tray (custom dark-purple menu), Global Gaming Hotkeys (`Ctrl+Alt+Space/Arrows/L`), Windows SMTC (`Win+G` Game Bar & media keys), Click-Through Borderless OSD toast, Discord Rich Presence, Autostart.
  - **Linux:** Native Wayland/X11 GUI (`iced` Vulkan/tiny-skia), ALSA/PipeWire audio, `notify-send` desktop OSD toasts, Discord Rich Presence, XDG autostart (`~/.config/autostart/scpulse.desktop`), `0600` token storage, and `.desktop` launcher (`linux/install.sh`).

## Quick Start

### Windows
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

- `crates/scpulse-core` — Domain models, `AppConfig` & `EqSettings`, OS credential store (Windows Credential Manager / Linux `0600` file), pure-Rust ACID cache (`redb`), LRC parser.
- `crates/scpulse-sc` — SoundCloud `api-v2` client (auto `client_id` refresh, network auto-retry, Likes/Playlists/Stream/Artists, persistent isolated Chromium auth, LRCLIB + Genius lyrics).
- `crates/scpulse-audio` — `.m3u8` HLS prefetcher, `Symphonia` decoder, lock-free 5-band biquad EQ, dedicated audio playback thread (WASAPI / ALSA / PipeWire), LRU offline audio cache.
- `crates/scpulse-os` — Cross-platform OS integrations (Win32 Tray/Hotkeys/SMTC/OSD + Linux `notify-send`/XDG autostart + Discord Rich Presence).
- `crates/scpulse-ui` — Native frameless Rust GUI (`iced` 0.13 with Vulkan/tiny-skia, adaptive FPS, animated sand & winter snow widgets).
- `crates/scpulse-app` — Core controller, CLI & desktop binary.
