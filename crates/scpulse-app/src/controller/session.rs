use super::*;
use scpulse_sc::ScError;

impl CoreController {
    pub(super) fn begin_login(&mut self, manual: Option<String>) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        let tx = self.bg_tx.clone();
        let sc = self.sc.clone();
        let proxy = self.config.proxy_url.clone();
        tokio::spawn(async move {
            let login = async {
                let mut rejected = None;
                if manual.is_none() {
                    if let Some(existing) = sc.current_token().await {
                        match sc.get_me().await {
                            Ok(user) => {
                                return Ok((sc.current_token().await.unwrap_or(existing), user))
                            }
                            Err(ScError::Unauthorized(401)) => rejected = Some(existing),
                            Err(err) => {
                                return Err(format!(
                                    "Не удалось проверить сессию. Повторите позже. {err}"
                                ))
                            }
                        }
                    }
                }
                let candidate = if let Some(token) = manual {
                    token.trim().trim_start_matches("OAuth ").trim().to_owned()
                } else {
                    let recovered = if rejected.is_none() {
                        refresh_oauth_token_silently(proxy.as_deref(), None).await
                    } else {
                        None
                    };
                    if let Some(token) = recovered {
                        match sc.validate_login(&token).await {
                            Ok(profile) => return Ok((token, profile)),
                            Err(ScError::Unauthorized(401)) => rejected = Some(token),
                            Err(err) => return Err(format!("Не удалось проверить сессию: {err}")),
                        }
                    }
                    login_via_temporary_webview(proxy.as_deref(), rejected.as_deref())
                        .await
                        .map_err(|e| describe_webview_error(&e))?
                };
                let profile = sc
                    .validate_login(&candidate)
                    .await
                    .map_err(|e| format!("Не удалось подтвердить вход: {e}"))?;
                Ok((candidate, profile))
            };
            tokio::select! {
                _=tx.closed()=>{},
                result=login=>{let _=tx.send(BgResult::LoginFinished(result));}
            }
        });
    }

    pub(super) async fn accept_login(&mut self, token: String, profile: UserProfile) {
        if self
            .profile
            .as_ref()
            .is_some_and(|old| old.id != profile.id)
        {
            self.reset_account().await;
        }
        self.sc.set_oauth_token(Some(token.clone())).await;
        self.sc.bind_account(Some(profile.id)).await;
        if let Err(e) = CredentialStore::save_oauth_token(&token) {
            let _ = self.event_tx.send(CoreEvent::Error(format!(
                "Сессия доступна только до закрытия приложения: {e}"
            )));
        }
        self.install_profile(profile);
        self.spawn_sync_account();
    }

    pub(super) fn install_profile(&mut self, profile: UserProfile) {
        if self.profile.is_none() {
            self.capture_time(true);
            self.prefs = self.db.preferences(profile.id);
            self.announce_preferences();
            if let Err(e) = self.db.restore_account_preferences(profile.id) {
                warn!("Could not restore local preferences: {e}");
            }
            self.local_only_likes = self.db.load_local_only_likes();
            self.local_removed_like_ids =
                self.db.load_local_removed_like_ids().into_iter().collect();
            self.favorite_artists = self.db.load_favorite_artists();
            let _ = self.event_tx.send(CoreEvent::FavoriteArtistsUpdated(
                self.favorite_artists.clone(),
            ));
        }
        let _ = self.db.save_profile(&profile);
        self.profile = Some(profile.clone());
        let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
            authenticated: true,
            username: Some(profile.username),
        });
    }

    async fn reset_account(&mut self) {
        // Close the previous inbox. Late results (including sync and login)
        // cannot repopulate the new account.
        (self.bg_tx, self.bg_rx) = mpsc::unbounded_channel();
        self.sc.set_oauth_token(None).await;
        self.sc.bind_account(None).await;

        self.sc = self.sc.signed_out();
        self.syncing = false;
        self.signing_in = false;
        self.checking = false;
        self.original_order.clear();
        if let Err(e) = self.db.clear_account_cache() {
            let _ = self
                .event_tx
                .send(CoreEvent::Error(format!("Ошибка очистки библиотеки: {e}")));
        }
        self.capture_time(true);
        self.profile = None;
        self.prefs = self.db.preferences(0);
        self.announce_preferences();
        self.liked_tracks.clear();
        self.liked_ids.clear();
        self.local_only_likes.clear();
        self.local_removed_like_ids.clear();
        self.playlists.clear();
        self.favorite_artists.clear();
        self.wave_tracks.clear();
        self.queue.clear();
        self.queue_index = 0;
        self.stop_playback();
        self.emit_queue();
        let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
            authenticated: false,
            username: None,
        });
    }

    pub(super) async fn logout(&mut self) {
        self.reset_account().await;
        if let Err(e) = CredentialStore::delete_oauth_token() {
            let _ = self
                .event_tx
                .send(CoreEvent::Error(format!("Не удалось удалить токен: {e}")));
        }
        clear_persistent_auth_profile();
    }
}
