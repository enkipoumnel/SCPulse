use crate::*;

#[cfg(windows)]
fn trim_process_working_set() {
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSize(h_process: isize, min_size: usize, max_size: usize) -> i32;
    }
    // SAFETY: Passing `usize::MAX` (`(SIZE_T)-1`) to both min and max tells Windows to trim
    // unused pages from the current process's working set safely without lowering hard limits.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
fn trim_process_working_set() {}

impl ScPulseUi {
    fn release_memory_for_game_mode(&mut self) {
        // Artwork bytes remain safely cached on SSD (`artwork_cache` dir) and reload in <20ms on reopen.
        self.artwork_cache.clear();
        self.artwork_requested.clear();
        self.current_hd_artwork = None;
        self.artist_avatar_cache.clear();
        self.artist_avatar_requested.clear();
        self.waveform_cache.clear();
        self.waveform_requested.clear();
        self.is_smooth_scrolling = false;
        self.last_frame = None;
        trim_process_working_set();
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(id) => {
                self.main_window = Some(id);
                let mut tasks = vec![self.prefetch_visible_media()];
                if let Some(cur) = self.snapshot.current_track.clone() {
                    tasks.push(self.fetch_hd_artwork_for_track(&cur));
                }
                Task::batch(tasks)
            }
            Message::WindowResized(size) => {
                self.window_width = size.width;
                Task::none()
            }
            Message::DragWindow => {
                if let Some(id) = self.main_window {
                    window::drag(id)
                } else {
                    Task::none()
                }
            }
            Message::MinimizeWindow => {
                if let Some(id) = self.main_window {
                    window::minimize(id, true)
                } else {
                    Task::none()
                }
            }
            Message::ToggleMaximizeWindow => {
                if let Some(id) = self.main_window {
                    window::toggle_maximize(id)
                } else {
                    Task::none()
                }
            }
            Message::CloseWindow => {
                if let Some(id) = self.main_window {
                    self.update(Message::WindowCloseRequested(id))
                } else {
                    Task::none()
                }
            }
            Message::WindowCloseRequested(id) => {
                #[cfg(windows)]
                {
                    if self.config.game_mode_destroy_ui_on_close {
                        self.main_window = None;
                        self.release_memory_for_game_mode();
                        info!("Entered Game Mode (UI window destroyed & RAM trimmed; click Tray icon to reopen)");
                        window::close(id)
                    } else {
                        let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                        iced::exit()
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = id;
                    let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                    iced::exit()
                }
            }
            Message::EnterGameMode => {
                #[cfg(windows)]
                {
                    if let Some(id) = self.main_window.take() {
                        self.release_memory_for_game_mode();
                        info!("Entered Game Mode (UI window destroyed & RAM trimmed; 0% GPU)");
                        window::close(id)
                    } else {
                        Task::none()
                    }
                }
                #[cfg(not(windows))]
                {
                    if let Some(id) = self.main_window {
                        info!("Entered Game Mode (window minimized on Linux)");
                        self.status_banner =
                            Some("Game Mode: окно свёрнуто для экономии ресурсов.".into());
                        window::minimize(id, true)
                    } else {
                        Task::none()
                    }
                }
            }
            Message::UiCommand(UiWindowCommand::OpenOrFocus) => {
                if let Some(id) = self.main_window {
                    Task::batch([window::minimize(id, false), window::gain_focus(id)])
                } else {
                    let (id, open_task) = open_main_window();
                    self.main_window = Some(id);
                    open_task.map(Message::WindowOpened)
                }
            }
            Message::UiCommand(UiWindowCommand::Exit) => {
                let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                iced::exit()
            }
            Message::FrameTick(now) => {
                let dt = self
                    .last_frame
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(1.0 / 60.0)
                    .clamp(0.001, 0.05);
                self.last_frame = Some(now);

                if (self.fullscreen_player && self.config.fullscreen_visualizer)
                    || self.config.winter_mode
                {
                    let is_playing = self.snapshot.status == PlaybackStatus::Playing;
                    let bg_speed = if is_playing { 1.0 } else { 0.45 };
                    self.bg_time += (dt as f64) * bg_speed;

                    let raw_bass = if is_playing {
                        (self.bass_level.load(Ordering::Relaxed) as f32) / 1000.0
                    } else {
                        0.0
                    };
                    // Fast punchy attack on kick drums, smooth exponential release
                    if raw_bass > self.bass_energy {
                        self.bass_energy += (raw_bass - self.bass_energy) * (dt * 28.0).min(1.0);
                    } else {
                        self.bass_energy += (raw_bass - self.bass_energy) * (dt * 7.5).min(1.0);
                    }
                    let kick_boost = self.bass_energy * self.bass_energy * 3.8;
                    let travel_rate = if is_playing { 0.55 + kick_boost } else { 0.14 };
                    self.bass_travel += (dt as f64) * (travel_rate as f64);
                }

                if self.snapshot.status == PlaybackStatus::Playing {
                    self.anim_phase = (self.anim_phase + dt * 3.6) % (std::f32::consts::TAU * 4.0);
                    self.pos_frac_ms += dt * 1000.0;
                    if self.pos_frac_ms >= 1.0 {
                        let whole = self.pos_frac_ms as u64;
                        self.pos_frac_ms -= whole as f32;
                        let max_pos = self.last_synced_pos_ms.saturating_add(600);
                        let duration_cap = self
                            .snapshot
                            .current_track
                            .as_ref()
                            .map(|t| t.duration_ms)
                            .unwrap_or(u64::MAX);
                        self.display_position_ms = self
                            .display_position_ms
                            .saturating_add(whole)
                            .min(max_pos)
                            .min(duration_cap);
                    }
                }

                let mut tasks: Vec<Task<Message>> = Vec::new();

                // Smooth Apple-Music-style Live Lyrics line focus & auto-scroll
                let lyrics_visible = self.fullscreen_player
                    || self.active_tab == ActiveTab::Lyrics
                    || (self.show_right_panel
                        && self.window_width >= 1120.0
                        && self.right_panel_mode == RightPanelMode::Lyrics);
                if lyrics_visible {
                    if let LyricsState::Synced(ref lines) = self.lyrics_state {
                        if !lines.is_empty() {
                            let pos_ms = self.seek_preview_ms.unwrap_or(self.display_position_ms);
                            let target_idx = lines
                                .iter()
                                .rposition(|l| l.time_ms <= pos_ms + 280)
                                .unwrap_or(0) as f32;
                            let focus_alpha = 1.0 - (-8.5 * dt).exp();
                            self.lyrics_focus_idx +=
                                (target_idx - self.lyrics_focus_idx) * focus_alpha;

                            let denom = (lines.len().saturating_sub(1)).max(1) as f32;
                            let target_ratio = (self.lyrics_focus_idx / denom).clamp(0.0, 1.0);
                            if (target_ratio - self.lyrics_scroll_y).abs() > 0.0004 {
                                let scroll_alpha = 1.0 - (-8.0 * dt).exp();
                                self.lyrics_scroll_y +=
                                    (target_ratio - self.lyrics_scroll_y) * scroll_alpha;
                                tasks.push(scrollable::snap_to(
                                    lyrics_scroll_id(),
                                    scrollable::RelativeOffset {
                                        x: 0.0,
                                        y: self.lyrics_scroll_y.clamp(0.0, 1.0),
                                    },
                                ));
                            }
                        }
                    }
                }

                if self.is_smooth_scrolling {
                    // Exponential ease-out momentum matching Chrome / SoundCloud web smooth scroll
                    let alpha = 1.0 - (-14.0 * dt).exp();
                    self.scroll_current_y += (self.scroll_target_y - self.scroll_current_y) * alpha;
                    if (self.scroll_target_y - self.scroll_current_y).abs() < 0.35 {
                        self.scroll_current_y = self.scroll_target_y;
                        self.is_smooth_scrolling = false;
                    }
                    tasks.push(scrollable::scroll_to(
                        main_scroll_id(),
                        scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: self.scroll_current_y,
                        },
                    ));
                }

                if tasks.is_empty() {
                    Task::none()
                } else {
                    Task::batch(tasks)
                }
            }
            Message::SmoothWheel(delta_px) => {
                let max_y = self.scroll_max_y.max(0.0);
                self.scroll_target_y = (self.scroll_target_y + delta_px).clamp(0.0, max_y);
                if (self.scroll_target_y - self.scroll_current_y).abs() > 0.35 {
                    self.is_smooth_scrolling = true;
                    if self.last_frame.is_none() {
                        self.last_frame = Some(Instant::now());
                    }
                }
                Task::none()
            }
            Message::MainScrolled(vp) => {
                self.scroll_max_y = (vp.content_bounds().height - vp.bounds().height).max(0.0);
                if !self.is_smooth_scrolling {
                    let y = vp.absolute_offset().y;
                    self.scroll_current_y = y;
                    self.scroll_target_y = y;
                }
                Task::none()
            }
            Message::ArtworkLoaded(id, maybe_handle) => {
                if let Some(handle) = maybe_handle {
                    if self.artwork_cache.len() >= MAX_ARTWORK_CACHE {
                        if let Some(&evict_id) = self.artwork_cache.keys().next() {
                            self.artwork_cache.remove(&evict_id);
                            self.artwork_requested.remove(&evict_id);
                        }
                    }
                    self.artwork_cache.insert(id, handle);
                } else {
                    // Allow retry on next tab switch / view refresh instead of locking out forever
                    self.artwork_requested.remove(&id);
                }
                Task::none()
            }
            Message::HdArtworkLoaded(id, maybe_handle) => {
                if let Some(handle) = maybe_handle {
                    if self
                        .snapshot
                        .current_track
                        .as_ref()
                        .is_some_and(|t| t.id == id)
                    {
                        self.current_hd_artwork = Some((id, handle));
                    }
                }
                Task::none()
            }
            Message::ArtistAvatarLoaded(artist_id, maybe_handle) => {
                if let Some(handle) = maybe_handle {
                    self.artist_avatar_cache.insert(artist_id, handle);
                } else {
                    self.artist_avatar_requested.remove(&artist_id);
                }
                Task::none()
            }
            Message::UserAvatarLoaded(maybe_handle) => {
                if let Some(handle) = maybe_handle {
                    self.user_avatar = Some(handle);
                }
                Task::none()
            }
            Message::WaveformLoaded(id, maybe_samples) => {
                if let Some(samples) = maybe_samples {
                    if self.waveform_cache.len() >= MAX_WAVEFORM_CACHE {
                        if let Some(&evict_id) = self.waveform_cache.keys().next() {
                            self.waveform_cache.remove(&evict_id);
                            self.waveform_requested.remove(&evict_id);
                        }
                    }
                    self.waveform_cache.insert(id, samples);
                }
                Task::none()
            }
            Message::LyricsLoaded(id, state) => {
                if self.lyrics_track_id == Some(id) {
                    self.lyrics_state = state;
                }
                Task::none()
            }
            Message::CoreEvent(ev) => self.handle_core_event(ev),
            Message::SelectTab(tab) => {
                if tab == ActiveTab::Equalizer {
                    if self.active_tab == ActiveTab::Equalizer && !self.fullscreen_player {
                        // Second click on Equalizer: return to the previous tab / fullscreen view
                        let back_tab = if self.eq_return_tab == ActiveTab::Equalizer {
                            ActiveTab::Home
                        } else {
                            self.eq_return_tab
                        };
                        self.active_tab = back_tab;
                        self.fullscreen_player = self.eq_return_fullscreen;
                    } else {
                        self.eq_return_tab = if self.active_tab == ActiveTab::Equalizer {
                            ActiveTab::Home
                        } else {
                            self.active_tab
                        };
                        self.eq_return_fullscreen = self.fullscreen_player;
                        self.active_tab = ActiveTab::Equalizer;
                        self.fullscreen_player = false;
                    }
                } else {
                    self.active_tab = tab;
                    self.fullscreen_player = false;
                }
                let current_tab = self.active_tab;
                self.list_page = 0;
                self.confirm_logout = false;
                self.confirm_clear_cache = false;
                self.scroll_current_y = 0.0;
                self.scroll_target_y = 0.0;
                self.is_smooth_scrolling = false;
                let reset_scroll = scrollable::scroll_to(
                    main_scroll_id(),
                    scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
                if current_tab == ActiveTab::Lyrics {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        return Task::batch([
                            reset_scroll,
                            self.prefetch_visible_media(),
                            self.fetch_lyrics_for_track(&track),
                        ]);
                    }
                }
                Task::batch([reset_scroll, self.prefetch_visible_media()])
            }
            Message::SearchQueryChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::ClearSearch => {
                self.search_query.clear();
                self.is_searching = false;
                Task::none()
            }
            Message::SubmitSearch => {
                let q = self.search_query.trim().to_string();
                if !q.is_empty() {
                    self.fullscreen_player = false;
                    if q.starts_with("http://") || q.starts_with("https://") {
                        self.status_banner = Some("Открываем ссылку SoundCloud...".into());
                        let _ = self.cmd_tx.send(PlayerCommand::ResolveUrl(q));
                    } else {
                        self.last_search_query = q.clone();
                        self.search_from_for_you = false;
                        self.is_searching = true;
                        self.active_tab = ActiveTab::Search;
                        self.list_page = 0;
                        let _ = self.cmd_tx.send(PlayerCommand::Search(q));
                    }
                }
                Task::none()
            }
            Message::LikesFilterChanged(f) => {
                self.likes_filter = f;
                self.list_page = 0;
                self.prefetch_visible_media()
            }
            Message::ClearLikesFilter => {
                self.likes_filter.clear();
                self.list_page = 0;
                self.prefetch_visible_media()
            }
            Message::SetPage(p) => {
                self.list_page = p;
                self.prefetch_visible_media()
            }
            Message::ToggleRightPanel => {
                if self.window_width < 1120.0 {
                    // On compact/tiled windows, open Queue directly in the center pane (3A)
                    self.fullscreen_player = false;
                    self.active_tab = if self.active_tab == ActiveTab::Queue {
                        ActiveTab::Home
                    } else {
                        ActiveTab::Queue
                    };
                } else {
                    self.show_right_panel = !self.show_right_panel;
                }
                Task::none()
            }
            Message::SetRightPanelMode(mode) => {
                if self.window_width < 1120.0 {
                    self.fullscreen_player = false;
                    self.active_tab = match mode {
                        RightPanelMode::Queue => ActiveTab::Queue,
                        RightPanelMode::Lyrics => ActiveTab::Lyrics,
                    };
                } else {
                    self.right_panel_mode = mode;
                    self.show_right_panel = true;
                }
                if mode == RightPanelMode::Lyrics {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        return self.fetch_lyrics_for_track(&track);
                    }
                }
                Task::none()
            }
            Message::KeyShortcut(action) => match action {
                ShortcutAction::Escape => {
                    if self.fullscreen_player {
                        self.fullscreen_player = false;
                    } else if self.confirm_logout || self.confirm_clear_cache {
                        self.confirm_logout = false;
                        self.confirm_clear_cache = false;
                    } else if self.status_banner.is_some() {
                        self.status_banner = None;
                        self.pending_captcha = None;
                    }
                    Task::none()
                }
                ShortcutAction::FocusSearch => {
                    self.fullscreen_player = false;
                    text_input::focus(search_input_id())
                }
                ShortcutAction::TogglePlayPause => {
                    let _ = self.cmd_tx.send(PlayerCommand::TogglePlayPause);
                    Task::none()
                }
                ShortcutAction::SeekRelative(delta_ms) => {
                    if let Some(track) = &self.snapshot.current_track {
                        let cur = self.display_position_ms as i64;
                        let target = (cur + delta_ms).clamp(0, track.duration_ms as i64) as u64;
                        self.display_position_ms = target;
                        let _ = self.cmd_tx.send(PlayerCommand::Seek(target));
                    }
                    Task::none()
                }
            },
            Message::ToggleFullscreenPlayer => {
                self.fullscreen_player = !self.fullscreen_player;
                if self.fullscreen_player {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        let hd_task = self.fetch_hd_artwork_for_track(&track);
                        let lyrics_task = self.fetch_lyrics_for_track(&track);
                        return Task::batch([hd_task, lyrics_task]);
                    }
                }
                Task::none()
            }
            Message::DismissBanner => {
                self.status_banner = None;
                self.banner_action = BannerAction::None;
                self.pending_captcha = None;
                Task::none()
            }
            Message::SolvePendingCaptcha => {
                if let Some((url, track_id, target_liked)) = self.pending_captcha.take() {
                    self.status_banner =
                        Some("Открываем окно браузера для прохождения CAPTCHA...".into());
                    let _ = self.cmd_tx.send(PlayerCommand::SolveCaptcha {
                        url,
                        retry_like: Some((track_id, target_liked)),
                    });
                }
                Task::none()
            }
            Message::SelectHero(idx) => {
                self.hero_index = idx;
                Task::none()
            }
            Message::HeroStep(delta) => {
                let len = self.home_featured_tracks().len().clamp(1, 5) as isize;
                self.hero_index = ((self.hero_index as isize + delta).rem_euclid(len)) as usize;
                Task::none()
            }
            Message::PlayHero => {
                let featured = self.home_featured_tracks();
                if !featured.is_empty() {
                    let idx = self.hero_index.min(featured.len().saturating_sub(1));
                    let source = self.home_feed_tracks().to_vec();
                    if !source.is_empty() {
                        self.start_queue(source, idx);
                    } else {
                        self.start_queue(featured, idx);
                    }
                } else {
                    self.status_banner =
                        Some("Войдите в SoundCloud или найдите трек через поиск сверху.".into());
                }
                self.prefetch_visible_media()
            }
            Message::PlayMixCard(idx) => {
                match idx {
                    0 => {
                        if !self.liked_tracks.is_empty() {
                            let tracks = self.liked_tracks.clone();
                            let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Likes;
                        }
                    }
                    1 => {
                        if !self.stream_feed.is_empty() {
                            let tracks = self.stream_feed.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Stream;
                            let _ = self.cmd_tx.send(PlayerCommand::SyncAccount);
                        }
                    }
                    2 => {
                        if !self.history_tracks.is_empty() {
                            let tracks = self.history_tracks.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::History;
                        }
                    }
                    _ => {
                        if let Some(first_pl) = self.playlists.first() {
                            if !first_pl.tracks.is_empty() {
                                let tracks = first_pl.tracks.clone();
                                self.start_queue(tracks, 0);
                            } else {
                                self.active_tab = ActiveTab::Playlists;
                            }
                        } else {
                            self.active_tab = ActiveTab::Playlists;
                        }
                    }
                }
                self.prefetch_visible_media()
            }
            Message::PlayFeedTrack(idx) => {
                let tracks = self.home_feed_tracks().to_vec();
                self.start_queue(tracks, idx);
                self.prefetch_visible_media()
            }
            Message::PlayReleaseTrack(idx) => {
                let tracks = self.home_release_tracks().to_vec();
                self.start_queue(tracks, idx);
                self.prefetch_visible_media()
            }
            Message::PlayQueueAt(idx) => {
                if !self.active_queue.is_empty() && idx < self.active_queue.len() {
                    let tracks = self.active_queue.clone();
                    self.start_queue(tracks, idx);
                }
                Task::none()
            }
            Message::OpenArtist {
                artist_id,
                artist_name,
                track_permalink_url,
            } => {
                if self.active_tab != ActiveTab::Artist {
                    self.previous_tab = self.active_tab;
                }
                self.fullscreen_player = false;
                self.active_tab = ActiveTab::Artist;
                self.artist_show_all_popular = false;
                self.scroll_current_y = 0.0;
                self.scroll_target_y = 0.0;
                self.is_smooth_scrolling = false;

                let already_loaded = self.artist_profile.as_ref().is_some_and(|p| {
                    artist_id.is_some_and(|id| p.id == id)
                        || p.username.eq_ignore_ascii_case(&artist_name)
                });
                let reset_scroll = scrollable::scroll_to(
                    main_scroll_id(),
                    scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
                if already_loaded {
                    self.artist_loading = false;
                    return Task::batch([reset_scroll, self.prefetch_visible_media()]);
                }

                self.artist_loading = true;
                self.artist_loading_name = Some(artist_name.clone());
                let _ = self.cmd_tx.send(PlayerCommand::OpenArtist {
                    artist_id,
                    artist_name,
                    track_permalink_url,
                });
                reset_scroll
            }
            Message::ArtistBack => {
                self.active_tab = if self.previous_tab == ActiveTab::Artist {
                    ActiveTab::Home
                } else {
                    self.previous_tab
                };
                self.scroll_current_y = 0.0;
                self.scroll_target_y = 0.0;
                self.is_smooth_scrolling = false;
                Task::batch([
                    scrollable::scroll_to(
                        main_scroll_id(),
                        scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    ),
                    self.prefetch_visible_media(),
                ])
            }
            Message::ToggleArtistShowAllPopular => {
                self.artist_show_all_popular = !self.artist_show_all_popular;
                self.prefetch_visible_media()
            }
            Message::PlayArtistPopular(idx) => {
                if let Some(profile) = &self.artist_profile {
                    let tracks = if !profile.popular_tracks.is_empty() {
                        profile.popular_tracks.clone()
                    } else {
                        profile.latest_tracks.clone()
                    };
                    if !tracks.is_empty() {
                        let start = idx.min(tracks.len().saturating_sub(1));
                        self.start_queue(tracks, start);
                    }
                }
                Task::none()
            }
            Message::ShuffleArtistTracks => {
                if let Some(profile) = &self.artist_profile {
                    let tracks = if !profile.popular_tracks.is_empty() {
                        profile.popular_tracks.clone()
                    } else {
                        profile.latest_tracks.clone()
                    };
                    if !tracks.is_empty() {
                        let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                        self.start_queue(tracks, 0);
                    }
                }
                Task::none()
            }
            Message::PlayArtistLatest(idx) => {
                if let Some(profile) = &self.artist_profile {
                    let tracks = profile.latest_tracks.clone();
                    if !tracks.is_empty() {
                        let start = idx.min(tracks.len().saturating_sub(1));
                        self.start_queue(tracks, start);
                    }
                }
                Task::none()
            }
            Message::ToggleFavoriteArtist(artist) => {
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::ToggleFavoriteArtist(Box::new(artist)));
                Task::none()
            }
            Message::StartMyWave(refresh) => {
                if refresh || self.wave_tracks.is_empty() {
                    self.wave_loading = true;
                }
                let _ = self.cmd_tx.send(PlayerCommand::StartMyWave { refresh });
                Task::none()
            }
            Message::PlayGenreMix { title, query } => {
                self.fullscreen_player = false;
                self.last_search_query = title.clone();
                self.search_from_for_you = true;
                self.is_searching = true;
                self.active_tab = ActiveTab::Search;
                self.list_page = 0;
                self.status_banner = Some(format!("Собираем подборку «{title}»…"));
                let _ = self.cmd_tx.send(PlayerCommand::PlayGenreMix { title, query });
                Task::none()
            }
            Message::PlayForgottenLikes => {
                if self.liked_tracks.is_empty() {
                    self.status_banner = Some(
                        "Добавьте треки в Избранное, чтобы слушать «Забытые хиты».".into(),
                    );
                    return Task::none();
                }
                let half = self.liked_tracks.len() / 2;
                let tracks: Vec<Track> = self.liked_tracks[half..].iter().rev().cloned().collect();
                let tracks = if tracks.is_empty() {
                    self.liked_tracks.clone()
                } else {
                    tracks
                };
                let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                self.start_queue(tracks, 0);
                self.status_banner = Some("Запущены «Забытые хиты» из вашего Избранного.".into());
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                if url.starts_with("https://") {
                    let _ = self.cmd_tx.send(PlayerCommand::OpenExternalUrl(url));
                }
                Task::none()
            }
            Message::PlayActiveListFrom(start_index) => {
                let tracks = self.active_tab_tracks();
                self.start_queue(tracks, start_index);
                self.prefetch_visible_media()
            }
            Message::ShufflePlayActiveList => {
                let tracks = self.active_tab_tracks();
                if !tracks.is_empty() {
                    let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                    self.start_queue(tracks, 0);
                }
                self.prefetch_visible_media()
            }
            Message::TogglePlayPause => {
                let _ = self.cmd_tx.send(PlayerCommand::TogglePlayPause);
                Task::none()
            }
            Message::Next => {
                let _ = self.cmd_tx.send(PlayerCommand::Next);
                Task::none()
            }
            Message::Previous => {
                let _ = self.cmd_tx.send(PlayerCommand::Previous);
                Task::none()
            }
            Message::ToggleShuffle => {
                let next = !self.snapshot.shuffle;
                let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(next));
                Task::none()
            }
            Message::CycleRepeat => {
                let next = match self.snapshot.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                let _ = self.cmd_tx.send(PlayerCommand::SetRepeat(next));
                Task::none()
            }
            Message::ToggleLikeCurrent => {
                let _ = self.cmd_tx.send(PlayerCommand::ToggleLikeCurrent);
                Task::none()
            }
            Message::ToggleLikeTrack(track) => {
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::ToggleLikeTrack(Box::new(track)));
                Task::none()
            }
            Message::OpenCurrentInBrowser => {
                if let Some(track) = &self.snapshot.current_track {
                    if track.permalink_url.starts_with("https://") {
                        let _ = self
                            .cmd_tx
                            .send(PlayerCommand::OpenExternalUrl(track.permalink_url.clone()));
                        self.status_banner = Some(format!(
                            "Открыто на SoundCloud: {} — {}",
                            track.artist, track.title
                        ));
                    }
                }
                Task::none()
            }
            Message::VolumeChanged(v) => {
                self.snapshot.volume = v;
                let _ = self.cmd_tx.send(PlayerCommand::SetVolume(v));
                Task::none()
            }
            Message::SeekDragging(ms_f32) => {
                self.seek_preview_ms = Some(ms_f32.max(0.0) as u64);
                Task::none()
            }
            Message::SeekCommit => {
                if let Some(target_ms) = self.seek_preview_ms.take() {
                    self.display_position_ms = target_ms;
                    self.last_synced_pos_ms = target_ms;
                    self.pos_frac_ms = 0.0;
                    let _ = self.cmd_tx.send(PlayerCommand::Seek(target_ms));
                }
                Task::none()
            }
            Message::SeekToMs(target_ms) => {
                self.seek_preview_ms = None;
                self.display_position_ms = target_ms;
                self.last_synced_pos_ms = target_ms;
                self.pos_frac_ms = 0.0;
                let _ = self.cmd_tx.send(PlayerCommand::Seek(target_ms));
                Task::none()
            }
            Message::LoginWithWebView => {
                self.status_banner = Some(
                    "Открываем окно входа в браузере (автоматически закроется после авторизации)..."
                        .into(),
                );
                let _ = self.cmd_tx.send(PlayerCommand::LoginWithWebView);
                Task::none()
            }
            Message::ManualTokenChanged(t) => {
                self.manual_token_input = t;
                Task::none()
            }
            Message::SubmitManualToken => {
                let tok = self.manual_token_input.trim().to_string();
                if !tok.is_empty() {
                    self.manual_token_input.clear();
                    self.status_banner =
                        Some("Авторизуем токен и синхронизируем библиотеку...".into());
                    let _ = self.cmd_tx.send(PlayerCommand::SetOAuthToken(tok));
                }
                Task::none()
            }
            Message::Logout => {
                if !self.confirm_logout {
                    self.confirm_logout = true;
                    return Task::none();
                }
                self.confirm_logout = false;
                self.username = None;
                self.user_avatar = None;
                self.liked_tracks.clear();
                self.playlists.clear();
                self.stream_feed.clear();
                self.status_banner = Some("Вы вышли из аккаунта SoundCloud.".into());
                let _ = self.cmd_tx.send(PlayerCommand::Logout);
                Task::none()
            }
            Message::SyncAccount => {
                if self.is_syncing {
                    return Task::none();
                }
                self.is_syncing = true;
                self.status_banner =
                    Some("Синхронизируем избранное, плейлисты и ленту SoundCloud...".into());
                let _ = self.cmd_tx.send(PlayerCommand::SyncAccount);
                Task::none()
            }
            Message::ProxyInputChanged(p) => {
                self.proxy_input = p;
                Task::none()
            }
            Message::SaveProxy => {
                let trimmed = self.proxy_input.trim();
                self.config.proxy_url = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                self.media_http = media::build_media_http_client(self.config.proxy_url.as_deref());
                self.status_banner = Some(
                    "Прокси сохранён (перезапустите SCPulse для применения к HTTP-пулу).".into(),
                );
                Task::none()
            }
            Message::ToggleAutoplay(v) => {
                self.config.autoplay_station = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::ToggleOsd(v) => {
                self.config.osd_enabled = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::SetOsdCorner(c) => {
                self.config.osd_corner = c;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::ToggleDiscordRpc(v) => {
                self.config.discord_rpc_enabled = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::ToggleWinterMode(v) => {
                self.config.winter_mode = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::ToggleFullscreenVisualizer(v) => {
                self.config.fullscreen_visualizer = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::SetCrossfadeSecs(secs) => {
                self.config.crossfade_secs = secs.min(5);
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::CheckForUpdates => {
                self.update_check_status = Some("Проверяем обновления...".into());
                let client = self.media_http.clone();
                Task::perform(media::fetch_latest_github_release(client), |res| {
                    Message::UpdateCheckFinished(res, true)
                })
            }
            Message::UpdateCheckFinished(res, manual) => {
                let current_ver = env!("CARGO_PKG_VERSION");
                match res {
                    Some((tag, url)) if media::is_newer_version(&tag, current_ver) => {
                        self.available_update = Some((tag.clone(), url));
                        self.update_check_status = Some(format!("Доступна новая версия {tag}!"));
                    }
                    Some((tag, _)) => {
                        self.available_update = None;
                        if manual {
                            self.update_check_status = Some(format!(
                                "У вас установлена последняя версия (v{current_ver}, релиз {tag})."
                            ));
                        }
                    }
                    None => {
                        if manual {
                            self.update_check_status =
                                Some("Не удалось проверить обновления (нет сети или лимит GitHub).".into());
                        }
                    }
                }
                Task::none()
            }
            Message::ToggleOfflineCache(v) => {
                self.config.offline_cache_enabled = v;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::ClearAudioCache => {
                if !self.confirm_clear_cache {
                    self.confirm_clear_cache = true;
                    return Task::none();
                }
                self.confirm_clear_cache = false;
                let _ = self.cmd_tx.send(PlayerCommand::ClearAudioCache);
                self.cache_size_bytes = 0;
                self.status_banner = Some("Офлайн-кэш аудио очищен.".into());
                Task::none()
            }
            Message::SelectOutputDevice(dev) => {
                self.config.output_device = dev.clone();
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::SetOutputDevice(dev.clone()));
                self.status_banner = Some(format!(
                    "Устройство вывода переключено: {}",
                    dev.as_deref().unwrap_or("Системное по умолчанию")
                ));
                Task::none()
            }
            Message::ToggleAutostart(v) => {
                self.config.autostart_minimized = v;
                let _ = self.cmd_tx.send(PlayerCommand::SetAutostart(v));
                Task::none()
            }
            Message::ToggleEqualizer(enabled) => {
                self.config.equalizer.enabled = enabled;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::SetEqualizer(self.config.equalizer.clone()));
                Task::none()
            }
            Message::SelectEqPreset(name, bands) => {
                self.config.equalizer.enabled = name != "Плоский";
                self.config.equalizer.preset = name.to_string();
                self.config.equalizer.bands_db = bands;
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::SetEqualizer(self.config.equalizer.clone()));
                Task::none()
            }
            Message::EqBandChanged(idx, db) => {
                if idx < 5 {
                    self.config.equalizer.enabled = true;
                    self.config.equalizer.preset = "Свой".to_string();
                    self.config.equalizer.bands_db[idx] = db.clamp(-12.0, 12.0);
                    let _ = self
                        .cmd_tx
                        .send(PlayerCommand::SetEqualizer(self.config.equalizer.clone()));
                }
                Task::none()
            }
            Message::ResetEqualizer => {
                self.config.equalizer.enabled = false;
                self.config.equalizer.preset = "Плоский".to_string();
                self.config.equalizer.bands_db = [0.0; 5];
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::SetEqualizer(self.config.equalizer.clone()));
                Task::none()
            }
        }
    }

    pub(crate) fn handle_core_event(&mut self, ev: CoreEvent) -> Task<Message> {
        match ev {
            CoreEvent::StateChanged(snap) => {
                let snap = *snap;
                self.last_synced_pos_ms = snap.position_ms;
                self.display_position_ms = snap.position_ms;
                self.pos_frac_ms = 0.0;
                self.snapshot = snap;
                Task::none()
            }
            CoreEvent::PositionSync(real_ms) => {
                self.last_synced_pos_ms = real_ms;
                if self.seek_preview_ms.is_none() {
                    let drift = (real_ms as i64 - self.display_position_ms as i64).abs();
                    if drift > 350 || self.display_position_ms > real_ms.saturating_add(250) {
                        self.display_position_ms = real_ms;
                        self.pos_frac_ms = 0.0;
                    }
                }
                Task::none()
            }
            CoreEvent::TrackStarted(track) => {
                self.last_synced_pos_ms = 0;
                self.display_position_ms = 0;
                self.pos_frac_ms = 0.0;
                self.lyrics_focus_idx = 0.0;
                self.lyrics_scroll_y = 0.0;
                if self.pending_captcha.is_none() {
                    self.status_banner = None;
                }
                // Update in-memory history immediately without blocking on redb disk I/O
                self.history_tracks.retain(|t| t.id != track.id);
                self.history_tracks.insert(0, (*track).clone());
                self.history_tracks
                    .truncate(scpulse_core::MAX_HISTORY_ENTRIES);

                let track_clone = (*track).clone();
                self.snapshot.current_track = Some(*track);
                self.snapshot.status = PlaybackStatus::Playing;

                let media_task = self.prefetch_tracks(std::slice::from_ref(&track_clone), 1);
                let hd_task = self.fetch_hd_artwork_for_track(&track_clone);
                let lyrics_task = self.fetch_lyrics_for_track(&track_clone);
                Task::batch([media_task, hd_task, lyrics_task])
            }
            CoreEvent::AccountSynced(profile) => {
                self.username = Some(profile.username);
                self.is_syncing = false;
                self.status_banner = Some("Аккаунт SoundCloud синхронизирован!".into());
                if let Some(url) = profile.avatar_url {
                    self.fetch_user_avatar(url)
                } else {
                    Task::none()
                }
            }
            CoreEvent::LikesUpdated(likes) => {
                self.liked_tracks = likes;
                self.is_syncing = false;
                self.prefetch_visible_media()
            }
            CoreEvent::PlaylistsUpdated(pls) => {
                self.playlists = pls;
                self.is_syncing = false;
                self.prefetch_visible_media()
            }
            CoreEvent::StreamFeedUpdated(feed) => {
                self.stream_feed = feed;
                self.is_syncing = false;
                self.prefetch_visible_media()
            }
            CoreEvent::SearchResults { query, tracks } => {
                self.last_search_query = query;
                self.search_results = tracks;
                self.is_searching = false;
                self.status_banner = None;
                self.prefetch_visible_media()
            }
            CoreEvent::ArtistLoaded(profile) => {
                let profile = *profile;
                self.artist_loading = false;
                self.artist_loading_name = None;
                let avatar_task = self.fetch_artist_avatar(&profile);
                self.artist_profile = Some(profile);
                let media_task = self.prefetch_visible_media();
                Task::batch([avatar_task, media_task])
            }
            CoreEvent::FavoriteArtistsUpdated(artists) => {
                self.favorite_artists = artists;
                if self.active_tab == ActiveTab::Artists {
                    self.prefetch_artist_avatars()
                } else {
                    Task::none()
                }
            }
            CoreEvent::WaveUpdated { tracks, .. } => {
                self.wave_loading = false;
                self.wave_tracks = tracks;
                self.prefetch_visible_media()
            }
            CoreEvent::LikeToggled {
                track_id, liked, ..
            } => {
                for list in [
                    &mut self.stream_feed,
                    &mut self.search_results,
                    &mut self.history_tracks,
                    &mut self.active_queue,
                ] {
                    for t in list.iter_mut() {
                        if t.id == track_id {
                            t.liked = liked;
                        }
                    }
                }
                if let Some(profile) = &mut self.artist_profile {
                    for t in profile
                        .popular_tracks
                        .iter_mut()
                        .chain(profile.latest_tracks.iter_mut())
                    {
                        if t.id == track_id {
                            t.liked = liked;
                        }
                    }
                }
                if let Some(cur) = &mut self.snapshot.current_track {
                    if cur.id == track_id {
                        cur.liked = liked;
                    }
                }
                Task::none()
            }
            CoreEvent::AuthStatusChanged {
                authenticated,
                username,
            } => {
                self.username = if authenticated { username } else { None };
                Task::none()
            }
            CoreEvent::CaptchaRequired { .. } => {
                self.pending_captcha = None;
                self.banner_action = BannerAction::OpenInBrowser;
                self.status_banner = Some(
                    "Лайк сохранён локально. Для синхронизации с аккаунтом можно открыть трек на SoundCloud:"
                        .into(),
                );
                Task::none()
            }
            CoreEvent::QueueUpdated(tracks) => {
                self.active_queue = tracks;
                self.prefetch_visible_media()
            }
            CoreEvent::AudioCacheSizeUpdated(bytes) => {
                self.cache_size_bytes = bytes;
                Task::none()
            }
            CoreEvent::ConfigUpdated(cfg) => {
                self.config = *cfg;
                Task::none()
            }
            CoreEvent::SyncFinished { .. } => {
                self.is_syncing = false;
                Task::none()
            }
            CoreEvent::AuthExpired => {
                self.is_syncing = false;
                self.banner_action = BannerAction::Relogin;
                self.status_banner = Some(
                    "Сессия SoundCloud истекла — нажмите «Войти снова» для повторной авторизации."
                        .into(),
                );
                Task::none()
            }
            CoreEvent::Notice(msg) => {
                self.banner_action = BannerAction::None;
                self.status_banner = Some(msg);
                Task::none()
            }
            CoreEvent::Error(err) => {
                self.is_searching = false;
                self.is_syncing = false;
                self.artist_loading = false;
                self.wave_loading = false;
                self.banner_action = BannerAction::None;
                self.status_banner = Some(err);
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
