#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;

use anyhow::Result;
use controller::{CoreController, CoreHandle};
use scpulse_audio::{list_output_devices, AudioDiskCache};
use scpulse_core::{CoreEvent, LocalDb, PlayerCommand};
use scpulse_os::UiSignal;
use scpulse_ui::{GuiLaunchArgs, UiWindowCommand};
use std::io::{self, BufRead, Write};
use tokio::sync::mpsc;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    // Constrained 2-thread async runtime so SCPulse never pollutes gaming CPU cores/L3 cache
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("scpulse-io")
        .enable_all()
        .build()?;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let subcmd = args.first().map(|s| s.as_str()).unwrap_or("gui");

    match subcmd {
        "gui" | "tray" => {
            let start_minimized = subcmd == "tray";
            run_gui_app(&runtime, start_minimized)
        }
        _ => runtime.block_on(async_cli_main(args)),
    }
}

fn run_gui_app(runtime: &tokio::runtime::Runtime, start_minimized: bool) -> Result<()> {
    let db = LocalDb::open_default()?;
    let config = db.load_config();
    let cached_profile = db.load_profile();
    let cached_likes = db.load_liked_tracks();
    let cached_playlists = db.load_playlists();
    let cached_history = db.load_history();
    let output_devices = list_output_devices();
    let cache_size_bytes =
        AudioDiskCache::new(db.data_dir(), config.offline_cache_max_mb).total_size_bytes();

    let (core, _os_guard, ui_cmd_rx) = runtime.block_on(async {
        let core = CoreController::spawn(db.clone())?;

        // Bridge scpulse-os Tray UiSignal -> scpulse-ui UiWindowCommand
        let (os_ui_tx, mut os_ui_rx) = mpsc::unbounded_channel::<UiSignal>();
        let (ui_cmd_tx, ui_cmd_rx) = mpsc::unbounded_channel::<UiWindowCommand>();
        tokio::spawn(async move {
            while let Some(sig) = os_ui_rx.recv().await {
                let mapped = match sig {
                    UiSignal::OpenOrFocusWindow => UiWindowCommand::OpenOrFocus,
                    UiSignal::ExitApp => UiWindowCommand::Exit,
                };
                if ui_cmd_tx.send(mapped).is_err() {
                    break;
                }
            }
        });

        let os_guard = scpulse_os::spawn_os_integrations(
            config.clone(),
            core.cmd_tx.clone(),
            core.subscribe(),
            core.subscribe(),
            Some(os_ui_tx),
        );

        Ok::<_, anyhow::Error>((core, os_guard, ui_cmd_rx))
    })?;

    let launch_args = GuiLaunchArgs {
        db,
        config,
        username: cached_profile.map(|p| p.username),
        liked_tracks: cached_likes,
        playlists: cached_playlists,
        history_tracks: cached_history,
        output_devices,
        cache_size_bytes,
        cmd_tx: core.cmd_tx.clone(),
        event_tx: core.event_tx.clone(),
        ui_cmd_rx,
        start_minimized,
    };

    // Run native zero-VRAM iced::daemon on main thread (blocks until Quit SCPulse)
    let gui_res = scpulse_ui::run_gui(launch_args);
    core.send(PlayerCommand::Shutdown);
    if let Err(err) = gui_res {
        anyhow::bail!("GUI error: {err}");
    }
    Ok(())
}

async fn async_cli_main(args: Vec<String>) -> Result<()> {
    let db = LocalDb::open_default()?;
    let config = db.load_config();
    let cached_profile = db.load_profile();
    let cached_likes = db.load_liked_tracks();

    let core = CoreController::spawn(db.clone())?;
    let subcmd = args.first().map(|s| s.as_str()).unwrap_or("help");

    match subcmd {
        "login" => {
            println!("Opening temporary isolated login window for SoundCloud...");
            println!("(As soon as you sign in, the browser process will terminate automatically — 0 MB left in RAM)");
            let mut rx = core.subscribe();
            core.send(PlayerCommand::LoginWithWebView);

            while let Ok(ev) = rx.recv().await {
                match ev {
                    CoreEvent::AccountSynced(profile) => {
                        println!(
                            "Signed in as: {} (@{})",
                            profile.username, profile.permalink
                        );
                    }
                    CoreEvent::LikesUpdated(likes) => {
                        println!("Synced {} liked tracks into local cache!", likes.len());
                    }
                    CoreEvent::PlaylistsUpdated(pls) => {
                        println!("Synced {} playlists into local cache!", pls.len());
                        break;
                    }
                    CoreEvent::Error(err) => {
                        eprintln!("Login error: {err}");
                        break;
                    }
                    _ => {}
                }
            }
            core.send(PlayerCommand::Shutdown);
        }
        "token" => {
            let Some(token) = args.get(1) else {
                eprintln!("Usage: scpulse token <oauth_token>");
                return Ok(());
            };
            let mut rx = core.subscribe();
            core.send(PlayerCommand::SetOAuthToken(token.clone()));
            while let Ok(ev) = rx.recv().await {
                match ev {
                    CoreEvent::AccountSynced(profile) => {
                        println!("Authenticated as {}!", profile.username);
                    }
                    CoreEvent::PlaylistsUpdated(pls) => {
                        println!("Synced {} playlists.", pls.len());
                        break;
                    }
                    CoreEvent::Error(err) => {
                        eprintln!("Auth error: {err}");
                        break;
                    }
                    _ => {}
                }
            }
            core.send(PlayerCommand::Shutdown);
        }
        "sync" => {
            let mut rx = core.subscribe();
            core.send(PlayerCommand::SyncAccount);
            while let Ok(ev) = rx.recv().await {
                match ev {
                    CoreEvent::AccountSynced(p) => println!("Account: {}", p.username),
                    CoreEvent::LikesUpdated(l) => println!("Likes cached: {}", l.len()),
                    CoreEvent::PlaylistsUpdated(p) => {
                        println!("Playlists cached: {}", p.len());
                        break;
                    }
                    CoreEvent::Error(err) => {
                        eprintln!("Sync failed: {err}");
                        break;
                    }
                    _ => {}
                }
            }
            core.send(PlayerCommand::Shutdown);
        }
        "proxy" => {
            let mut cfg = db.load_config();
            match args.get(1).map(|s| s.as_str()) {
                Some("system") | Some("off") | Some("auto") => {
                    cfg.proxy_url = None;
                    db.save_config(&cfg)?;
                    println!("Proxy mode set to: Windows System Proxy (Auto)");
                }
                Some(url) => {
                    cfg.proxy_url = Some(url.to_string());
                    db.save_config(&cfg)?;
                    println!("Dedicated SCPulse proxy saved: {url}");
                }
                None => {
                    println!(
                        "Current proxy setting: {}",
                        cfg.proxy_url
                            .as_deref()
                            .unwrap_or("Windows System Proxy (Auto)")
                    );
                    println!("Usage: scpulse proxy <http://127.0.0.1:7897 | socks5://127.0.0.1:7897 | system>");
                }
            }
            core.send(PlayerCommand::Shutdown);
        }
        "search" => {
            let query = args[1..].join(" ");
            if query.is_empty() {
                eprintln!("Usage: scpulse search <query>");
                return Ok(());
            }
            let mut rx = core.subscribe();
            core.send(PlayerCommand::Search(query));
            while let Ok(ev) = rx.recv().await {
                match ev {
                    CoreEvent::SearchResults { query, tracks } => {
                        println!("\nSearch results for '{query}':");
                        for (i, t) in tracks.iter().take(15).enumerate() {
                            let heart = if t.liked { "♥ " } else { "  " };
                            println!(
                                " {:>2}. {}{} — {} [{}]",
                                i + 1,
                                heart,
                                t.artist,
                                t.title,
                                t.duration_formatted()
                            );
                        }
                        break;
                    }
                    CoreEvent::Error(err) => {
                        eprintln!("Error: {err}");
                        break;
                    }
                    _ => {}
                }
            }
            core.send(PlayerCommand::Shutdown);
        }
        "likes" => {
            if cached_likes.is_empty() {
                println!("No cached Likes yet. Run `scpulse login` first!");
                return Ok(());
            }
            let _os_guard = scpulse_os::spawn_os_integrations(
                config,
                core.cmd_tx.clone(),
                core.subscribe(),
                core.subscribe(),
                None,
            );
            println!(
                "Playing {} cached SoundCloud Likes for {}...",
                cached_likes.len(),
                cached_profile
                    .map(|p| p.username)
                    .unwrap_or_else(|| "Account".into())
            );
            println!("Gaming hotkeys active: Ctrl+Alt+Space (Play/Pause), Ctrl+Alt+Arrows (Next/Prev/Vol), Ctrl+Alt+L (Like)");
            core.send(PlayerCommand::PlayQueue {
                tracks: cached_likes,
                start_index: 0,
            });
            run_interactive_console(&core).await;
        }
        "daemon" | "game" => {
            let _os_guard = scpulse_os::spawn_os_integrations(
                config,
                core.cmd_tx.clone(),
                core.subscribe(),
                core.subscribe(),
                None,
            );
            println!("SCPulse Gaming Daemon active in System Tray (0% GPU).");
            println!("Hotkeys: Ctrl+Alt+Space (Play/Pause) | Ctrl+Alt+Right/Left (Next/Prev) | Ctrl+Alt+Up/Down (Vol) | Ctrl+Alt+L (Like)");
            println!("Use System Tray icon -> Quit SCPulse (or Ctrl+C) to exit.");
            if !cached_likes.is_empty() {
                core.send(PlayerCommand::PlayQueue {
                    tracks: cached_likes,
                    start_index: 0,
                });
            }
            tokio::select! {
                _ = core.wait_for_shutdown() => {}
                _ = tokio::signal::ctrl_c() => {
                    core.send(PlayerCommand::Shutdown);
                }
            }
        }
        "play" => {
            let target = args[1..].join(" ");
            if target.is_empty() {
                eprintln!("Usage: scpulse play <SoundCloud URL or search query>");
                return Ok(());
            }

            let _os_guard = scpulse_os::spawn_os_integrations(
                config,
                core.cmd_tx.clone(),
                core.subscribe(),
                core.subscribe(),
                None,
            );

            if target.starts_with("http://") || target.starts_with("https://") {
                core.send(PlayerCommand::ResolveUrl(target));
            } else {
                let mut rx = core.subscribe();
                core.send(PlayerCommand::Search(target));
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        CoreEvent::SearchResults { tracks, .. } if !tracks.is_empty() => {
                            core.send(PlayerCommand::PlayQueue {
                                tracks,
                                start_index: 0,
                            });
                            break;
                        }
                        CoreEvent::SearchResults { .. } => {
                            println!("No tracks found.");
                            return Ok(());
                        }
                        CoreEvent::Error(err) => {
                            eprintln!("Search error: {err}");
                            return Ok(());
                        }
                        _ => {}
                    }
                }
            }
            run_interactive_console(&core).await;
        }
        _ => {
            println!("SCPulse — Ultra-Light Gaming SoundCloud Player (Stage 3: Native Zero-VRAM GUI)");
            if let Some(p) = cached_profile {
                println!(
                    "Account: {} ({} cached likes)",
                    p.username,
                    cached_likes.len()
                );
            } else {
                println!("Account: Not signed in yet (`scpulse login`)");
            }
            println!("\nCommands:");
            println!("  scpulse                       Launch Native Zero-VRAM GUI (tiny-skia) + System Tray");
            println!("  scpulse tray                  Launch minimized directly into Game Mode (Tray)");
            println!("  scpulse daemon                Run pure headless Gaming Mode (auto-plays Likes)");
            println!("  scpulse login                 Sign in via temporary Chromium window (0 MB left in RAM)");
            println!("  scpulse token <oauth_token>   Sign in manually with SoundCloud oauth_token");
            println!("  scpulse sync                  Refresh SoundCloud Likes & Playlists cache");
            println!("  scpulse likes                 Stream your Liked Tracks in CLI mode");
            println!("  scpulse search <query>        Search SoundCloud tracks");
            println!("  scpulse play <url or query>   Stream a URL, playlist, or search query");
            println!("  scpulse proxy <url|system>    Set dedicated proxy (or auto Windows System Proxy)");
        }
    }

    Ok(())
}

async fn run_interactive_console(core: &CoreHandle) {
    let mut rx = core.subscribe();
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            match ev {
                CoreEvent::TrackStarted(track) => {
                    let heart = if track.liked { " ♥" } else { "" };
                    println!(
                        "\n▶ Now Playing: {} — {} [{}]{}",
                        track.artist,
                        track.title,
                        track.duration_formatted(),
                        heart
                    );
                    print!("Controls: [p] Play/Pause | [n] Next | [b] Prev | [+/-] Vol | [l] Like | [q] Quit > ");
                    let _ = io::stdout().flush();
                }
                CoreEvent::LikeToggled { title, liked, .. } => {
                    let icon = if liked { "♥ Added to" } else { "♡ Removed from" };
                    println!("\n{icon} SoundCloud Likes: {title}");
                }
                CoreEvent::Error(err) => {
                    eprintln!("\n[Error] {err}");
                }
                _ => {}
            }
        }
    });

    let cmd_tx = core.cmd_tx.clone();
    let stdin_task = tokio::task::spawn_blocking(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines().map_while(Result::ok) {
            match line.trim() {
                "p" | " " => {
                    let _ = cmd_tx.send(PlayerCommand::TogglePlayPause);
                }
                "n" => {
                    let _ = cmd_tx.send(PlayerCommand::Next);
                }
                "b" => {
                    let _ = cmd_tx.send(PlayerCommand::Previous);
                }
                "+" => {
                    let _ = cmd_tx.send(PlayerCommand::AdjustVolume(0.05));
                }
                "-" => {
                    let _ = cmd_tx.send(PlayerCommand::AdjustVolume(-0.05));
                }
                "l" => {
                    let _ = cmd_tx.send(PlayerCommand::ToggleLikeCurrent);
                }
                "q" | "quit" | "exit" => {
                    let _ = cmd_tx.send(PlayerCommand::Shutdown);
                    break;
                }
                _ => {}
            }
        }
    });

    tokio::select! {
        _ = stdin_task => {}
        _ = core.wait_for_shutdown() => {}
        _ = tokio::signal::ctrl_c() => {
            core.send(PlayerCommand::Shutdown);
        }
    }
}
