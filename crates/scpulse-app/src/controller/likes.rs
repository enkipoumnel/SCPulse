use scpulse_core::{CoreEvent, Track};

use super::*;

impl CoreController {
    pub(super) async fn toggle_like_current_track(&mut self) {
        let Some(track) = self.queue.get(self.queue_index).cloned() else {
            return;
        };
        self.toggle_like_track(track).await;
    }

    pub(super) async fn toggle_like_track(&mut self, track: Track) {
        let Some(profile) = &self.profile else {
            let _ = self.event_tx.send(CoreEvent::Error(
                "Войдите в SoundCloud, чтобы сохранять лайки.".into(),
            ));
            return;
        };

        let currently_liked = self.liked_ids.contains(&track.id) || track.liked;
        let target_liked = !currently_liked;
        let track_id = track.id;
        let track_clone = track;

        let remote_res = self
            .sc
            .set_track_like(profile.id, track_id, target_liked)
            .await;

        match remote_res {
            Ok(()) => {
                self.local_only_likes.retain(|t| t.id != track_id);
                self.local_removed_like_ids.remove(&track_id);
                self.persist_local_like_overrides();
                self.apply_local_like_state(track_clone, target_liked);
            }
            Err(scpulse_sc::ScError::CaptchaBlocked(captcha_url)) => {
                self.record_local_like_override(&track_clone, target_liked);
                self.apply_local_like_state(track_clone, target_liked);
                let _ = self.event_tx.send(CoreEvent::CaptchaRequired {
                    url: captcha_url,
                    track_id,
                    target_liked,
                });
            }
            Err(err) => {
                if !target_liked {
                    // Never trap a local like in an unremovable state if remote delete fails
                    self.record_local_like_override(&track_clone, false);
                    self.apply_local_like_state(track_clone, false);
                }
                let _ = self.event_tx.send(CoreEvent::Error(
                    if matches!(err, scpulse_sc::ScError::Unauthorized(_)) {
                        "Сессия SoundCloud истекла (401) — войдите снова, чтобы синхронизировать лайки.".into()
                    } else {
                        format!("Не удалось синхронизировать лайк с SoundCloud: {err}")
                    },
                ));
            }
        }
    }

    pub(super) fn record_local_like_override(&mut self, track: &Track, target_liked: bool) {
        if target_liked {
            self.local_removed_like_ids.remove(&track.id);
            self.local_only_likes.retain(|t| t.id != track.id);
            let mut copy = track.clone();
            copy.liked = true;
            self.local_only_likes.insert(0, copy);
        } else {
            self.local_only_likes.retain(|t| t.id != track.id);
            self.local_removed_like_ids.insert(track.id);
        }
        self.persist_local_like_overrides();
    }

    pub(super) fn persist_local_like_overrides(&self) {
        let _ = self.db.save_local_only_likes(&self.local_only_likes);
        let removed: Vec<u64> = self.local_removed_like_ids.iter().copied().collect();
        let _ = self.db.save_local_removed_like_ids(&removed);
    }

    pub(super) fn apply_local_like_state(&mut self, track_clone: Track, target_liked: bool) {
        let track_id = track_clone.id;
        let track_title = track_clone.title.clone();
        let track_artist = track_clone.artist.clone();
        for q_track in &mut self.queue {
            if q_track.id == track_id {
                q_track.liked = target_liked;
            }
        }
        if target_liked {
            self.liked_ids.insert(track_id);
            let mut liked_copy = track_clone;
            liked_copy.liked = true;
            self.liked_tracks.insert(0, liked_copy);
        } else {
            self.liked_ids.remove(&track_id);
            self.liked_tracks.retain(|t| t.id != track_id);
        }
        let _ = self.db.save_liked_tracks(&self.liked_tracks);
        let _ = self.event_tx.send(CoreEvent::LikeToggled {
            track_id,
            title: track_title.clone(),
            liked: target_liked,
        });
        let _ = self
            .event_tx
            .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));

        if self.config.osd_enabled {
            let prefix = if target_liked {
                "♥ Liked"
            } else {
                "♡ Unliked"
            };
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: format!("{prefix}: {track_title}"),
                subtitle: track_artist,
                liked: target_liked,
            });
        }
        self.emit_snapshot();
    }
}
