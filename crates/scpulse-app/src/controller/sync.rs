use scpulse_core::{CoreEvent, CredentialStore};
use scpulse_sc::ResolvedResource;
use tracing::{info, warn};

use super::*;

impl CoreController {
    pub(super) fn spawn_sync_account(&self) {
        info!("Syncing personal SoundCloud account...");
        let sc = self.sc.clone();
        let bg_tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let profile = sc.get_me().await;
            let (likes, playlists, stream_feed) = match &profile {
                Ok(prof) => {
                    let uid = prof.id;
                    let likes = Some(sc.get_liked_tracks(uid, 2_000).await);
                    let playlists = Some(sc.get_user_playlists(uid).await);
                    let stream_feed = Some(sc.get_stream_feed(40).await);
                    (likes, playlists, stream_feed)
                }
                Err(_) => (None, None, None),
            };
            let client_id = sc.current_client_id().await;
            let _ = bg_tx.send(BgResult::SyncCompleted {
                profile,
                likes,
                playlists,
                stream_feed,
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
                client_id,
            } => {
                self.persist_client_id_value(client_id);
                let profile = match profile {
                    Ok(p) => p,
                    Err(scpulse_sc::ScError::Unauthorized(_)) => {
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
                        Ok(likes) => {
                            self.liked_ids = likes.iter().map(|t| t.id).collect();
                            self.liked_tracks = likes;
                            let _ = self.db.save_liked_tracks(&self.liked_tracks);
                            let _ = self
                                .event_tx
                                .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));
                            info!(
                                "Cached {} SoundCloud liked tracks locally",
                                self.liked_tracks.len()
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

                let _ = self.event_tx.send(CoreEvent::SyncFinished { ok: sync_ok });
            }
            BgResult::SearchFinished {
                query,
                res,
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
                        let _ = self
                            .event_tx
                            .send(CoreEvent::SearchResults { query, tracks });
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
