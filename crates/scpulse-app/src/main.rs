#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod controller;

use anyhow::Result;
use controller::CoreController;
use scpulse_audio::{list_output_devices, AudioDiskCache};
use scpulse_core::{LocalDb, PlayerCommand, UiWindowCommand};
use scpulse_ui::GuiLaunchArgs;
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
        _ => runtime.block_on(cli::async_cli_main(args)),
    }
}

fn run_gui_app(runtime: &tokio::runtime::Runtime, start_minimized: bool) -> Result<()> {
    if scpulse_os::focus_existing_instance(!start_minimized) {
        return Ok(());
    }
    let db = LocalDb::open_default()?;
    let config = db.load_config();
    let cached_profile = db.load_profile();
    let cached_likes = db.load_liked_tracks();
    let cached_playlists = db.load_playlists();
    let cached_history = db.load_history();
    let cached_favorite_artists = db.load_favorite_artists();
    let output_devices = list_output_devices();
    let disk_cache = AudioDiskCache::new(db.data_dir(), config.offline_cache_max_mb);
    let cache_size_bytes = disk_cache.total_size_bytes();

    let (core, _os_guard, ui_cmd_rx) = runtime.block_on(async {
        let core = CoreController::spawn_with_state(
            db,
            config.clone(),
            cached_profile.clone(),
            cached_likes.clone(),
            cached_playlists.clone(),
            disk_cache,
        )?;

        let (ui_cmd_tx, ui_cmd_rx) = mpsc::unbounded_channel::<UiWindowCommand>();

        let os_guard = scpulse_os::spawn_os_integrations(
            config.clone(),
            core.cmd_tx.clone(),
            core.subscribe(),
            Some(ui_cmd_tx),
        );

        Ok::<_, anyhow::Error>((core, os_guard, ui_cmd_rx))
    })?;

    let launch_args = GuiLaunchArgs {
        config,
        username: cached_profile.as_ref().map(|p| p.username.clone()),
        user_avatar_url: cached_profile.as_ref().and_then(|p| p.avatar_url.clone()),
        liked_tracks: cached_likes,
        playlists: cached_playlists,
        history_tracks: cached_history,
        favorite_artists: cached_favorite_artists,
        output_devices,
        cache_size_bytes,
        cmd_tx: core.cmd_tx.clone(),
        event_tx: core.event_tx.clone(),
        ui_cmd_rx,
        bass_level: core.bass_level.clone(),
        start_minimized,
    };

    // Prefer Vulkan on Windows (avoid DX12's huge ~400 MB shader/descriptor heap on AMD/NVIDIA);
    // iced automatically falls back to tiny-skia if Vulkan is unavailable.
    #[cfg(windows)]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }

    // Run native iced::daemon on main thread (blocks until Quit SCPulse)
    let gui_res = scpulse_ui::run_gui(launch_args);
    core.send(PlayerCommand::Shutdown);
    // Allow the controller to commit the last short listening interval before runtime teardown.
    runtime.block_on(async {
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(2), core.wait_for_shutdown()).await;
    });
    if let Err(err) = gui_res {
        anyhow::bail!("GUI error: {err}");
    }
    Ok(())
}
