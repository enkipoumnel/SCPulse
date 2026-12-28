use super::*;
impl ScPulseUi {
    fn refresh_like_flags(&mut self) {
        let ids: std::collections::HashSet<_> = self.liked_tracks.iter().map(|t| t.id).collect();
        for t in self
            .playlists
            .iter_mut()
            .flat_map(|p| &mut p.tracks)
            .chain(&mut self.wave_tracks)
            .chain(&mut self.stream_feed)
            .chain(&mut self.active_queue)
            .chain(&mut self.search_results)
            .chain(&mut self.history_tracks)
            .chain(
                self.artist_profile
                    .iter_mut()
                    .flat_map(|p| p.popular_tracks.iter_mut().chain(&mut p.latest_tracks)),
            )
        {
            t.liked = ids.contains(&t.id);
        }
    }
    pub(crate) fn handle_core_event(&mut self, ev: CoreEvent) -> Task<Message> {
        if matches!(
            &ev,
            CoreEvent::LikesUpdated(_) | CoreEvent::AuthStatusChanged { .. }
        ) {
            self.filtered.take();
        }
        if matches!(
            &ev,
            CoreEvent::TrackStarted(_)
                | CoreEvent::Preferences(_)
                | CoreEvent::LikesUpdated(_)
                | CoreEvent::AuthStatusChanged { .. }
        ) {
            self.top_artists.take();
        }
        match ev {
            CoreEvent::PlaylistMoved {
                playlist,
                from,
                to,
                id,
            } => {
                if let Some(list) = self.playlists.iter_mut().find(|p| p.id == playlist) {
                    if to < list.tracks.len() && list.tracks.get(from).map(|t| t.id) == Some(id) {
                        let t = list.tracks.remove(from);
                        list.tracks.insert(to, t);
                    }
                }
                Task::none()
            }
            CoreEvent::Preferences(prefs) => {
                self.report = None;
                if self.active_tab == ActiveTab::Stats {
                    let _ = self.cmd_tx.send(PlayerCommand::Report(self.period));
                }
                self.prefs = *prefs;
                self.wave_tracks.retain(|t| self.prefs.allows(t));
                if self.search_from_for_you {
                    self.search_results.retain(|t| self.prefs.allows(t));
                }
                Task::none()
            }
            CoreEvent::Report(period, report) => {
                if self.period == period {
                    self.report = Some(report);
                }
                Task::none()
            }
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
                if self.main_window.is_none() {
                    self.display_position_ms = real_ms;
                }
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
                // Update in-memory history immediately without blocking on redb disk I/O
                self.history_tracks.retain(|t| t.id != track.id);
                self.history_tracks.insert(0, (*track).clone());
                self.history_tracks
                    .truncate(scpulse_core::MAX_HISTORY_ENTRIES);

                let track_clone = (*track).clone();
                self.snapshot.current_track = Some(*track);
                self.snapshot.status = PlaybackStatus::Playing;

                self.queue_page = 0;
                if self.main_window.is_none() {
                    if self.overlay.is_some() {
                        return self.fetch_hd_artwork_for_track(&track_clone);
                    }
                    return Task::none();
                }
                let media_task = self.prefetch_tracks(std::slice::from_ref(&track_clone), 1);
                let hd_task = self.fetch_hd_artwork_for_track(&track_clone);
                let lyrics_task = self.fetch_lyrics_for_track(&track_clone);
                Task::batch([media_task, hd_task, lyrics_task])
            }
            CoreEvent::AccountSynced(profile) => {
                self.username = Some(profile.username);
                self.user_avatar_url = profile.avatar_url.clone();
                if self.main_window.is_none() {
                    return Task::none();
                }
                if let Some(url) = profile.avatar_url {
                    self.fetch_user_avatar(url)
                } else {
                    Task::none()
                }
            }
            CoreEvent::LikesUpdated(likes) => {
                self.liked_tracks = likes;
                self.refresh_like_flags();
                self.prefetch_visible_media()
            }
            CoreEvent::PlaylistsUpdated(pls) => {
                let selected = if let ActiveTab::PlaylistDetail(idx) = self.active_tab {
                    self.playlists.get(idx).map(|p| p.id)
                } else {
                    None
                };
                self.drag = None;
                self.playlists = pls;
                if let Some(id) = selected {
                    self.active_tab = self
                        .playlists
                        .iter()
                        .position(|p| p.id == id)
                        .map(ActiveTab::PlaylistDetail)
                        .unwrap_or(ActiveTab::Playlists);
                }
                self.refresh_like_flags();
                self.prefetch_visible_media()
            }
            CoreEvent::StreamFeedUpdated(feed) => {
                self.stream_feed = feed;
                self.refresh_like_flags();
                self.prefetch_visible_media()
            }
            CoreEvent::MixPreview { query, cover } => {
                if !self.pending_mixes.contains(&query) {
                    return Task::none();
                }
                if let Some((id, url)) = cover {
                    let client = self.media_http.clone();
                    Task::perform(
                        async move {
                            let bytes = media::fetch_artwork_bytes(client, id, url).await?;
                            mix_backdrop(&bytes)
                        },
                        move |handle| Message::MixCoverLoaded(query.clone(), id, handle),
                    )
                } else {
                    self.pending_mixes.remove(&query);
                    Task::none()
                }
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
                let avatar_task = if self.main_window.is_some() {
                    self.fetch_artist_avatar(&profile)
                } else {
                    Task::none()
                };
                self.artist_profile = Some(profile);
                let media_task = self.prefetch_visible_media();
                Task::batch([avatar_task, media_task])
            }
            CoreEvent::FavoriteArtistsUpdated(artists) => {
                self.favorite_artists = artists;
                if self.main_window.is_some() && self.active_tab == ActiveTab::Artists {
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
                if !authenticated {
                    self.report = None;
                    self.menu = None;
                    self.drag = None;
                    self.user_avatar_url = None;
                    self.user_avatar = None;
                    self.is_syncing = false;
                    self.active_tab = ActiveTab::Home;
                    self.previous_tab = ActiveTab::Home;
                    self.fullscreen_player = false;
                    self.liked_tracks.clear();
                    self.pending_mixes.clear();
                    self.mix_covers.clear();
                    self.playlists.clear();
                    self.stream_feed.clear();
                    self.favorite_artists.clear();
                    self.wave_tracks.clear();
                    self.active_queue.clear();
                    self.history_tracks.clear();
                    self.search_results.clear();
                    self.search_query.clear();
                    self.last_search_query.clear();
                    self.likes_filter.clear();
                    self.artist_profile = None;
                    self.artist_loading = false;
                    self.is_searching = false;
                    self.wave_loading = false;

                    self.banner_action = BannerAction::None;
                    self.manual_token_input.clear();
                    self.lyrics_track_id = None;
                    self.lyrics_state = LyricsState::Idle;
                    self.current_hd_artwork = None;
                    self.snapshot = PlayerSnapshot {
                        volume: self.config.volume,
                        ..Default::default()
                    };
                }
                self.username = if authenticated { username } else { None };
                Task::none()
            }
            CoreEvent::SyncStarted => {
                self.is_syncing = true;
                Task::none()
            }
            CoreEvent::QueueUpdated(tracks) => {
                self.active_queue = tracks;
                self.queue_page = 0;
                self.drag = None;
                self.prefetch_visible_media()
            }
            CoreEvent::AudioCacheSizeUpdated(bytes) => {
                self.cache_size_bytes = bytes;
                Task::none()
            }
            CoreEvent::ConfigUpdated(cfg) => {
                if self.config.proxy_url != cfg.proxy_url {
                    self.media_http = media::build_media_http_client(cfg.proxy_url.as_deref());
                }
                self.config = *cfg;
                Task::none()
            }
            CoreEvent::SyncFinished { ok } => {
                if self.is_syncing
                    && (self.status_banner.is_none()
                        || self
                            .status_banner
                            .as_deref()
                            .is_some_and(|s| s.starts_with("Синхронизируем")))
                {
                    let message = if ok {
                        "Библиотека обновлена"
                    } else {
                        "Не все разделы удалось обновить. Проверьте подключение и повторите синхронизацию."
                    };
                    self.status_banner = Some(message.into());
                    self.banner_action = BannerAction::None;
                }
                self.is_syncing = false;
                Task::none()
            }
            CoreEvent::AuthExpired => {
                self.is_syncing = false;
                self.banner_action = BannerAction::Relogin;
                self.status_banner =
                    Some("Не удалось восстановить сессию SoundCloud. Библиотека сохранена.".into());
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
