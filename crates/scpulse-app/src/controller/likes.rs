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
        let Some(_) = &self.profile else {
            let _ = self.event_tx.send(CoreEvent::Error(
                "Войдите в SoundCloud, чтобы сохранять лайки.".into(),
            ));
            return;
        };

        let target = !self.liked_ids.contains(&track.id);
        self.record_local_like_override(&track, target);
        self.apply_local_like_state(track, target);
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
        let added = self.db.save_local_only_likes(&self.local_only_likes);
        let removed: Vec<u64> = self.local_removed_like_ids.iter().copied().collect();
        if let Err(err) = added.and_then(|_| self.db.save_local_removed_like_ids(&removed)) {
            let _ = self.event_tx.send(CoreEvent::Error(format!(
                "Не удалось сохранить избранное: {err}"
            )));
        }
    }

    pub(super) fn apply_local_like_state(&mut self, track_clone: Track, target_liked: bool) {
        let track_id = track_clone.id;
        let track_title = track_clone.title.clone();
        let track_artist = track_clone.artist.clone();
        for q_track in self.queue.iter_mut().chain(&mut self.wave_tracks) {
            if q_track.id == track_id {
                q_track.liked = target_liked;
            }
        }
        if target_liked {
            self.liked_ids.insert(track_id);
            let mut liked_copy = track_clone;
            liked_copy.liked = true;
            self.liked_tracks.retain(|t| t.id != track_id);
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
                "♥ В избранном"
            } else {
                "♡ Удалено из избранного"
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
