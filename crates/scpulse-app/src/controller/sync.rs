use scpulse_core::{CoreEvent, CredentialStore};
use scpulse_sc::ResolvedResource;
use tracing::{info, warn};

use super::*;

impl CoreController {
    pub(super) fn spawn_sync_account(&self) {
        info!("Syncing personal SoundCloud account...");
        let sc = self.sc.clone();
        let bg_tx = self.bg_tx.clone();
        let proxy = self.config.proxy_url.clone();
        tokio::spawn(async move {
            let mut profile = sc.get_me().await;
            if matches!(profile, Err(scpulse_sc::ScError::Unauthorized(401))) {
                if let Some(fresh_token) = refresh_oauth_token_silently(proxy.as_deref()).await {
                    let _ = CredentialStore::save_oauth_token(&fresh_token);
                    sc.set_oauth_token(Some(fresh_token)).await;
                    profile = sc.get_me().await;
                }
            }
            let (likes, playlists, stream_feed, followings) = match &profile {
                Ok(prof) => {
                    let uid = prof.id;
                    let likes = Some(sc.get_liked_tracks(uid, 2_000).await);
                    let playlists = Some(sc.get_user_playlists(uid).await);
                    let stream_feed = Some(sc.get_stream_feed(40).await);
                    let followings = Some(sc.get_user_followings(uid, 200).await);
                    (likes, playlists, stream_feed, followings)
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
        if self.liked_tracks.is_empty() {
            if auto_start {
                let _ = self.event_tx.send(CoreEvent::Error(
                    "Добавьте хотя бы один трек в Избранное, чтобы запустить «Мою волну».".into(),
                ));
            }
            return;
        }
        // Pick up to 5 varied seed tracks from the user's likes using fast xorshift64
        let len = self.liked_tracks.len();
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
            let id = self.liked_tracks[idx].id;
            if used.insert(id) {
                seed_ids.push(id);
            }
        }
        let exclude_ids = self.liked_ids.clone();
        let sc = self.sc.clone();
        let bg_tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = sc.generate_like_wave(&seed_ids, &exclude_ids, 36).await;
            let client_id = sc.current_client_id().await;
            let _ = bg_tx.send(BgResult::WaveGenerated {
                res,
                auto_start,
                client_id,
            });
        });
    }

    pub(super) async fn handle_bg_result(&mut self, result: BgResult) {
        match result {
            BgResult::CaptchaSolved { res, retry_like } => match res {
                Ok(cookie) => {
                    self.sc.set_datadome_cookie(Some(cookie)).await;
                    if let (Some((track_id, target_liked)), Some(profile)) =
                        (retry_like, &self.profile)
                    {
                        match self
                            .sc
                            .set_track_like(profile.id, track_id, target_liked)
                            .await
                        {
                            Ok(()) => {
                                self.local_only_likes.retain(|t| t.id != track_id);
                                self.local_removed_like_ids.remove(&track_id);
                                self.persist_local_like_overrides();
                                let _ = self.event_tx.send(CoreEvent::Notice(
                                    "Лайк синхронизирован с аккаунтом SoundCloud.".into(),
                                ));
                            }
                            Err(scpulse_sc::ScError::CaptchaBlocked(_)) => {
                                let _ = self.event_tx.send(CoreEvent::Error(
                                    "Лайк сохранён локально в SCPulse. Антибот SoundCloud блокирует удалённую запись лайков из сторонних клиентов — при необходимости поставьте лайк на сайте SoundCloud.".into(),
                                ));
                            }
                            Err(err) => {
                                let _ = self.event_tx.send(CoreEvent::Error(format!(
                                    "Лайк сохранён локально (ошибка синхронизации с SoundCloud: {err})"
                                )));
                            }
                        }
                    }
                }
                Err(err) => {
                    let _ = self.event_tx.send(CoreEvent::Error(format!(
                        "CAPTCHA: {}",
                        describe_webview_error(&err)
                    )));
                }
            },
            BgResult::WebViewLoginFinished(res) => match res {
                Ok(token) => {
                    if let Err(err) = CredentialStore::save_oauth_token(&token) {
                        warn!("Could not persist token in Credential Manager: {err}");
                    }
                    self.sc.set_oauth_token(Some(token)).await;
                    self.spawn_sync_account();
                }
                Err(err) => {
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(describe_webview_error(&err)));
                }
            },
            BgResult::SyncCompleted {
                profile,
                likes,
                playlists,
                stream_feed,
                followings,
                client_id,
            } => {
                self.persist_client_id_value(client_id);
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

                let _ = self.db.save_profile(&profile);
                let username = profile.username.clone();
                self.profile = Some(profile.clone());

                let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
                    authenticated: true,
                    username: Some(username),
                });
                let _ = self.event_tx.send(CoreEvent::AccountSynced(profile));

                let mut sync_ok = true;
                if let Some(likes_res) = likes {
                    match likes_res {
                        Ok(remote_likes) => {
                            let remote_ids: HashSet<u64> =
                                remote_likes.iter().map(|t| t.id).collect();

                            // Prune local overrides that SoundCloud already reflects
                            self.local_only_likes.retain(|t| !remote_ids.contains(&t.id));
                            self.local_removed_like_ids
                                .retain(|id| remote_ids.contains(id));
                            self.persist_local_like_overrides();

                            // Merge: keep local-only likes at the top, followed by SoundCloud likes
                            // (excluding tracks explicitly unliked locally).
                            let mut merged: Vec<Track> =
                                Vec::with_capacity(self.local_only_likes.len() + remote_likes.len());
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
                            let _ = self.db.save_liked_tracks(&self.liked_tracks);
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
                            let _ = self.db.save_playlists(&self.playlists);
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
                        }
                    }
                }

                if self.wave_tracks.is_empty() && !self.liked_tracks.is_empty() {
                    self.spawn_generate_wave(false);
                }

                let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: sync_ok });
            }
            BgResult::WaveGenerated {
                res,
                auto_start,
                client_id,
            } => {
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
                        self.wave_tracks = tracks.clone();
                        let _ = self.event_tx.send(CoreEvent::WaveUpdated {
                            tracks: tracks.clone(),
                            auto_started: auto_start,
                        });
                        if auto_start && !tracks.is_empty() {
                            self.queue = tracks;
                            self.emit_queue();
                            self.queue_index = 0;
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
                query,
                res,
                client_id,
                auto_play,
            } => {
                self.persist_client_id_value(client_id);
                match res {
                    Ok(mut tracks) => {
                        for t in &mut tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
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
                        let _ = self.event_tx.send(CoreEvent::SearchResults {
                            query,
                            tracks: tracks.clone(),
                        });
                        if auto_play && !tracks.is_empty() {
                            self.queue = tracks;
                            self.emit_queue();
                            self.queue_index = 0;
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
            BgResult::ResolveUrlFinished { res, client_id } => {
                self.persist_client_id_value(client_id);
                match res {
                    Ok(ResolvedResource::Track(mut track)) => {
                        track.liked = self.liked_ids.contains(&track.id);
                        self.queue = vec![track];
                        self.emit_queue();
                        self.queue_index = 0;
                        self.start_current_track().await;
                    }
                    Ok(ResolvedResource::Playlist(mut pl)) => {
                        for t in &mut pl.tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        if !pl.tracks.is_empty() {
                            self.queue = pl.tracks;
                            self.emit_queue();
                            self.queue_index = 0;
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
            BgResult::ArtistLoaded { res, client_id } => {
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
            BgResult::RetrySkipTrack { generation } => {
                if generation == self.playback_gen && self.queue_index + 1 < self.queue.len() {
                    self.queue_index += 1;
                    self.start_current_track().await;
                }
            }
        }
    }
}
