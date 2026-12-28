use scpulse_core::CoreEvent;
use scpulse_sc::ResolvedResource;
use tracing::{info, warn};

use super::*;

impl CoreController {
    pub(super) fn spawn_sync_account(&mut self) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        let _ = self.event_tx.send(CoreEvent::SyncStarted);
        info!("Syncing personal SoundCloud account...");
        let sc = self.sc.clone();
        let bg_tx = self.bg_tx.clone();
        let cached = self.playlists.clone();
        let owner = self.profile.as_ref().map(|p| p.id);
        tokio::spawn(async move {
            let profile = sc.get_me().await;
            let (likes, playlists, stream_feed, followings) = match &profile {
                Ok(prof) => {
                    let uid = prof.id;
                    let (likes, playlists, stream, followings) = tokio::join!(
                        sc.get_liked_tracks(uid, 2000),
                        sc.sync_playlists(
                            uid,
                            if owner == Some(uid) {
                                cached
                            } else {
                                Vec::new()
                            }
                        ),
                        sc.get_stream_feed(40),
                        sc.get_user_followings(uid, 200)
                    );
                    (Some(likes), Some(playlists), Some(stream), Some(followings))
                }
                Err(_) => (None, None, None, None),
            };
            let client_id = sc.current_client_id().await;
            let _ = bg_tx.send(BgResult::SyncCompleted {
                profile,
                likes,
                playlists,
                stream_feed,
                followings,
                client_id,
            });
        });
    }

    pub(super) fn spawn_generate_wave(&mut self, auto_start: bool) {
        let eligible: Vec<_> = self
            .liked_tracks
            .iter()
            .filter(|t| self.prefs.allows(t))
            .collect();
        if eligible.is_empty() {
            if auto_start {
                let _ = self.event_tx.send(CoreEvent::Error(
                    "Добавьте хотя бы один трек в Избранное, чтобы запустить «Мою волну».".into(),
                ));
            }
            return;
        }
        // Pick up to 5 varied seed tracks from the user's likes using fast xorshift64
        let len = eligible.len();
        let mut seed_ids = Vec::with_capacity(5);
        let mut used = HashSet::new();
        let desired = len.min(5);
        for _ in 0..(desired * 4) {
            if seed_ids.len() >= desired {
                break;
            }
            let mut x = self.rng_seed.max(1);
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.rng_seed = x;
            let idx = (x as usize) % len;
            let id = eligible[idx].id;
            if used.insert(id) {
                seed_ids.push(id);
            }
        }
        let intent = self.intent;
        let exclude_ids = self.liked_ids.clone();
        let sc = self.sc.clone();
        let bg_tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = sc.generate_like_wave(&seed_ids, &exclude_ids, 36).await;
            let client_id = sc.current_client_id().await;
            let _ = bg_tx.send(BgResult::WaveGenerated {
                intent,
                res,
                auto_start,
                client_id,
            });
        });
    }

    pub(super) async fn handle_bg_result(&mut self, result: BgResult) {
        match result {
            BgResult::Report(user, period, result) => {
                if self.account() != user {
                    return;
                }
                let _ = self.event_tx.send(match result {
                    Ok(data) => CoreEvent::Report(period, data),
                    Err(e) => CoreEvent::Error(format!("Статистика: {e}")),
                });
            }
            BgResult::Station {
                generation,
                tracks,
                advance,
            } => {
                if generation == self.playback_gen {
                    self.station_ready(tracks, advance).await;
                }
            }
            BgResult::Prepared {
                generation,
                fade,
                result,
            } => {
                self.persist_client_id_if_changed().await;
                self.play_ready(generation, fade, result);
            }
            BgResult::AudioStarted { generation, result } => self.audio_started(generation, result),
            BgResult::LoginFinished(res) => {
                self.signing_in = false;
                match res {
                    Ok((token, profile)) => self.accept_login(token, profile).await,
                    Err(err) => {
                        let _ = self.event_tx.send(CoreEvent::Error(err));
                    }
                }
            }
            BgResult::SessionChecked(res) => {
                self.checking = false;
                if matches!(res, Err(scpulse_sc::ScError::Unauthorized(401)))
                    && !self.signing_in
                    && !self.syncing
                {
                    let _ = self.event_tx.send(CoreEvent::AuthExpired);
                }
            }
            BgResult::SyncCompleted {
                profile,
                likes,
                playlists,
                stream_feed,
                followings,
                client_id,
            } => {
                self.persist_client_id_value(client_id);
                self.syncing = false;
                let profile = match profile {
                    Ok(p) => p,
                    Err(scpulse_sc::ScError::Unauthorized(401)) => {
                        let _ = self.event_tx.send(CoreEvent::AuthExpired);
                        let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: false });
                        return;
                    }
                    Err(err) => {
                        let _ = self.event_tx.send(CoreEvent::Error(format!(
                            "Ошибка синхронизации аккаунта SoundCloud: {err}"
                        )));
                        let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: false });
                        return;
                    }
                };

                if self.profile.as_ref().is_some_and(|p| p.id != profile.id) {
                    let _ = self.event_tx.send(CoreEvent::AuthExpired);
                    let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: false });
                    return;
                }
                self.sc.bind_account(Some(profile.id)).await;
                self.install_profile(profile.clone());
                let _ = self.event_tx.send(CoreEvent::AccountSynced(profile));

                let mut sync_ok = true;
                if let Some(likes_res) = likes {
                    match likes_res {
                        Ok(remote_likes) => {
                            // Keep overrides even when the server temporarily agrees.
                            // Merge: keep local-only likes at the top, followed by SoundCloud likes
                            // (excluding tracks explicitly unliked locally).
                            let mut merged: Vec<Track> = Vec::with_capacity(
                                self.local_only_likes.len() + remote_likes.len(),
                            );
                            let mut seen = HashSet::new();
                            for t in &self.local_only_likes {
                                if seen.insert(t.id) {
                                    let mut copy = t.clone();
                                    copy.liked = true;
                                    merged.push(copy);
                                }
                            }
                            for t in remote_likes {
                                if !self.local_removed_like_ids.contains(&t.id) && seen.insert(t.id)
                                {
                                    merged.push(t);
                                }
                            }

                            self.liked_ids = merged.iter().map(|t| t.id).collect();
                            self.liked_tracks = merged;
                            for track in self.queue.iter_mut().chain(&mut self.wave_tracks) {
                                track.liked = self.liked_ids.contains(&track.id);
                            }
                            self.emit_snapshot();
                            sync_ok &= self.db.save_liked_tracks(&self.liked_tracks).is_ok();
                            let _ = self
                                .event_tx
                                .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));
                            info!(
                                "Cached {} liked tracks locally ({} local-only preserved)",
                                self.liked_tracks.len(),
                                self.local_only_likes.len()
                            );
                        }
                        Err(err) => {
                            warn!("Failed to sync liked tracks: {err}");
                            sync_ok = false;
                        }
                    }
                }

                if let Some(pls_res) = playlists {
                    match pls_res {
                        Ok(playlists) => {
                            self.playlists = playlists;
                            for p in &mut self.playlists {
                                self.prefs.apply_order(p);
                            }
                            sync_ok &= self.db.save_playlists(&self.playlists).is_ok();
                            let _ = self
                                .event_tx
                                .send(CoreEvent::PlaylistsUpdated(self.playlists.clone()));
                            info!(
                                "Cached {} SoundCloud playlists locally",
                                self.playlists.len()
                            );
                        }
                        Err(err) => {
                            warn!("Failed to sync playlists (keeping local cache): {err}");
                            sync_ok = false;
                            let _ = self.event_tx.send(CoreEvent::Error(format!(
                                "Не удалось обновить плейлисты SoundCloud (сохранён локальный кэш): {err}"
                            )));
                        }
                    }
                }

                if let Some(feed_res) = stream_feed {
                    match feed_res {
                        Ok(feed) => {
                            let _ = self.event_tx.send(CoreEvent::StreamFeedUpdated(feed));
                        }
                        Err(err) => {
                            warn!("Failed to sync stream feed: {err}");
                            sync_ok = false;
                        }
                    }
                }

                if let Some(follow_res) = followings {
                    match follow_res {
                        Ok(sc_followed) => {
                            let mut existing_ids: HashSet<u64> =
                                self.favorite_artists.iter().map(|a| a.id).collect();
                            for artist in sc_followed {
                                if existing_ids.insert(artist.id) {
                                    self.favorite_artists.push(artist);
                                }
                            }
                            let _ = self.db.save_favorite_artists(&self.favorite_artists);
                            let _ = self.event_tx.send(CoreEvent::FavoriteArtistsUpdated(
                                self.favorite_artists.clone(),
                            ));
                            info!(
                                "Synced {} favorite/followed SoundCloud artists",
                                self.favorite_artists.len()
                            );
                        }
                        Err(err) => {
                            warn!("Failed to sync SoundCloud followings: {err}");
                            sync_ok = false;
                        }
                    }
                }

                if self.wave_tracks.is_empty() && !self.liked_tracks.is_empty() {
                    self.spawn_generate_wave(false);
                }

                let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: sync_ok });
            }
            BgResult::WaveGenerated {
                intent,
                res,
                auto_start,
                client_id,
            } => {
                let auto_start = auto_start && intent == self.intent;
                self.persist_client_id_value(client_id);
                match res {
                    Ok(mut tracks) => {
                        for t in &mut tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        // Shuffle Wave tracks with Fisher-Yates so every run feels fresh
                        for i in (1..tracks.len()).rev() {
                            let mut x = self.rng_seed.max(1);
                            x ^= x << 13;
                            x ^= x >> 7;
                            x ^= x << 17;
                            self.rng_seed = x;
                            let j = (x as usize) % (i + 1);
                            tracks.swap(i, j);
                        }
                        tracks.retain(|t| self.prefs.allows(t));
                        if tracks.is_empty() && auto_start {
                            let _ = self.event_tx.send(CoreEvent::Notice(
                                "Нет доступных рекомендаций. Проверьте исключения в настройках."
                                    .into(),
                            ));
                        }
                        self.wave_tracks = tracks.clone();
                        let _ = self.event_tx.send(CoreEvent::WaveUpdated {
                            tracks: tracks.clone(),
                            auto_started: auto_start,
                        });
                        if auto_start && !tracks.is_empty() {
                            self.replace_queue(tracks, 0);
                            self.manual_count = 0;
                            self.start_current_track().await;
                        }
                    }
                    Err(err) => {
                        if auto_start {
                            let _ = self.event_tx.send(CoreEvent::Error(format!(
                                "Не удалось собрать «Мою волну»: {err}"
                            )));
                        }
                    }
                }
            }
            BgResult::SearchFinished {
                intent,
                search_id,
                query,
                res,
                client_id,
                auto_play,
                first_id,
            } => {
                if search_id != self.search_id {
                    return;
                }
                let discovery = auto_play;
                let auto_play = auto_play && intent == self.intent;
                self.persist_client_id_value(client_id);
                match res {
                    Ok(mut tracks) => {
                        for t in &mut tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        if discovery {
                            tracks.retain(|t| self.prefs.allows(t));
                        }
                        if auto_play && tracks.len() > 1 {
                            for i in (1..tracks.len()).rev() {
                                let mut x = self.rng_seed.max(1);
                                x ^= x << 13;
                                x ^= x >> 7;
                                x ^= x << 17;
                                self.rng_seed = x;
                                let j = (x as usize) % (i + 1);
                                tracks.swap(i, j);
                            }
                        }
                        if let Some(index) =
                            first_id.and_then(|id| tracks.iter().position(|t| t.id == id))
                        {
                            tracks.swap(0, index);
                        }
                        let _ = self.event_tx.send(CoreEvent::SearchResults {
                            query,
                            tracks: tracks.clone(),
                        });
                        if auto_play && !tracks.is_empty() {
                            self.replace_queue(tracks, 0);
                            self.manual_count = 0;
                            self.start_current_track().await;
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .event_tx
                            .send(CoreEvent::Error(format!("Search error: {err}")));
                    }
                }
            }
            BgResult::ResolveUrlFinished {
                intent,
                res,
                client_id,
            } => {
                if intent != self.intent {
                    return;
                }
                self.persist_client_id_value(client_id);
                match res {
                    Ok(ResolvedResource::Track(mut track)) => {
                        track.liked = self.liked_ids.contains(&track.id);
                        self.replace_queue(vec![track], 0);
                        self.start_current_track().await;
                    }
                    Ok(ResolvedResource::Playlist(mut pl)) => {
                        for t in &mut pl.tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        if !pl.tracks.is_empty() {
                            self.replace_queue(pl.tracks, 0);
                            self.start_current_track().await;
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .event_tx
                            .send(CoreEvent::Error(format!("URL resolve error: {err}")));
                    }
                }
            }
            BgResult::ArtistLoaded {
                artist_request,
                res,
                client_id,
            } => {
                if artist_request != self.artist_request {
                    return;
                }
                self.persist_client_id_value(client_id);
                match res {
                    Ok(mut profile) => {
                        for t in &mut profile.popular_tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        for t in &mut profile.latest_tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        let _ = self
                            .event_tx
                            .send(CoreEvent::ArtistLoaded(Box::new(profile)));
                    }
                    Err(err) => {
                        let _ = self.event_tx.send(CoreEvent::Error(format!(
                            "Не удалось открыть профиль артиста: {err}"
                        )));
                    }
                }
            }
        }
    }
}
