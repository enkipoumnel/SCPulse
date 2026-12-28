use super::*;
use scpulse_core::{Period, Preferences};

#[derive(Default)]
pub(super) struct Meter {
    pub position: u64,
    pub pending: u64,
    pub started: bool,
    pub day: i32,
}
impl Meter {
    fn sample(&mut self, position: u64) {
        let delta = position.saturating_sub(self.position);
        self.position = position;
        // Discontinuities (device reset, delayed seek) are not listening time.
        if delta <= 2000 {
            self.pending += delta;
        }
    }
}
impl CoreController {
    pub(super) fn account(&self) -> u64 {
        self.profile.as_ref().map_or(0, |p| p.id)
    }
    pub(super) fn capture_time(&mut self, flush: bool) {
        if self.status == PlaybackStatus::Playing {
            if let Some(audio) = &self.audio {
                self.meter
                    .sample(audio.telemetry().position_ms.load(Ordering::Relaxed));
            }
        }
        if self.meter.pending == 0 {
            return;
        }
        let day = scpulse_core::today();
        if !flush && self.meter.pending < 15000 && self.meter.day == day {
            return;
        }
        let Some(track) = self.queue.get(self.queue_index) else {
            return;
        };
        let key = (self.account(), self.meter.day, track.id);
        if let Err(e) = self
            .db
            .listen(key, track, self.meter.pending, self.meter.started)
        {
            warn!("Listening time: {e}");
            return;
        }
        self.meter.pending = 0;
        self.meter.started = false;
        self.meter.day = day;
    }
    pub(super) fn request_report(&mut self, period: Period) {
        self.capture_time(true);
        let db = self.db.clone();
        let user = self.account();
        let tx = self.bg_tx.clone();
        tokio::task::spawn_blocking(move || {
            let result = db.report(user, period).map_err(|e| e.to_string());
            let _ = tx.send(BgResult::Report(user, period, result.map(Box::new)));
        });
    }
    pub(super) fn announce_preferences(&self) {
        let _ = self
            .event_tx
            .send(CoreEvent::Preferences(Box::new(Preferences {
                orders: Default::default(),
                tracks: self.prefs.tracks.clone(),
                artists: self.prefs.artists.clone(),
                names: self.prefs.names.clone(),
            })));
    }
    pub(super) fn change_block(&mut self, track: Option<u64>, artist: Option<u64>, name: String) {
        fn toggle<K: Ord>(map: &mut std::collections::BTreeMap<K, String>, key: K, name: String) {
            if map.remove(&key).is_none() {
                map.insert(key, name);
            }
        }
        if let Some(id) = track {
            toggle(&mut self.prefs.tracks, id, name)
        } else if self.prefs.names.contains_key(&name.trim().to_lowercase()) {
            self.prefs.names.remove(&name.trim().to_lowercase());
        } else if let Some(id) = artist {
            toggle(&mut self.prefs.artists, id, name)
        } else {
            toggle(&mut self.prefs.names, name.trim().to_lowercase(), name)
        }
        self.save_preferences();
        self.announce_preferences();
        self.wave_tracks.retain(|t| self.prefs.allows(t));
        // Preserve the playing track and explicitly queued music.
        let mut i = 0;
        let mut ranks = Vec::new();
        self.queue.retain(|t| {
            let keep = i <= self.queue_index
                || self.original_order[i] < self.manual_count
                || self.prefs.allows(t);
            if keep {
                ranks.push(self.original_order[i])
            }
            i += 1;
            keep
        });
        if ranks.len() != self.original_order.len() {
            let mut sorted = ranks.clone();
            sorted.sort_unstable();
            self.original_order = ranks
                .into_iter()
                .map(|rank| sorted.binary_search(&rank).unwrap())
                .collect();
            self.preload = None;
            self.emit_queue();
        }
    }
    fn save_preferences(&self) {
        if let Err(e) = self.db.save_preferences(self.account(), &self.prefs) {
            let _ = self
                .event_tx
                .send(CoreEvent::Error(format!("Ошибка сохранения настроек: {e}")));
        }
    }
    pub(super) fn move_track(&mut self, playlist: Option<u64>, from: usize, to: usize, id: u64) {
        if from == to {
            return;
        }
        if let Some(pid) = playlist {
            let Some(list) = self.playlists.iter_mut().find(|p| p.id == pid) else {
                return;
            };
            if to >= list.tracks.len() || list.tracks.get(from).map(|t| t.id) != Some(id) {
                return;
            }
            let item = list.tracks.remove(from);
            list.tracks.insert(to, item);
            self.prefs
                .orders
                .insert(pid, list.tracks.iter().map(|t| t.id).collect());
            if let Err(e) = self.db.save_playlist(list) {
                warn!("Playlist cache: {e}");
            }
            let _ = self.event_tx.send(CoreEvent::PlaylistMoved {
                playlist: pid,
                from,
                to,
                id,
            });
            self.save_preferences();
        } else {
            if to >= self.queue.len() || self.queue.get(from).map(|t| t.id) != Some(id) {
                return;
            }
            self.preload = None;
            let current = self.original_order[self.queue_index];
            let item = self.queue.remove(from);
            self.queue.insert(to, item);
            let rank = self.original_order.remove(from);
            self.original_order.insert(to, rank);
            self.queue_index = self
                .original_order
                .iter()
                .position(|&i| i == current)
                .unwrap();
            if !self.shuffle {
                self.original_order = (0..self.queue.len()).collect();
                if self.manual_count > 0 {
                    self.manual_count = self.queue.len();
                }
            }
            self.emit_queue();
            self.emit_snapshot();
        }
    }
    pub(super) fn similar(
        &mut self,
        seeds: Vec<u64>,
        artist: Option<(u64, String)>,
        title: String,
    ) {
        self.search_id += 1;
        let search_id = self.search_id;
        let sc = self.sc.clone();
        let tx = self.bg_tx.clone();
        let intent = self.intent;
        tokio::spawn(async move {
            let mut res = if artist.is_some() {
                sc.generate_like_wave(&seeds, &HashSet::new(), 60).await
            } else if let Some(&seed) = seeds.first() {
                sc.get_track_station(seed, 40).await
            } else {
                Ok(vec![])
            };
            if let Ok(tracks) = &mut res {
                tracks.retain(|t| {
                    !seeds.contains(&t.id)
                        && artist.as_ref().is_none_or(|(id, name)| {
                            t.artist_id != Some(*id) && !t.artist.eq_ignore_ascii_case(name)
                        })
                });
            }
            let _ = tx.send(BgResult::SearchFinished {
                intent,
                search_id,
                query: title,
                res,
                client_id: sc.current_client_id().await,
                auto_play: true,
                first_id: None,
            });
        });
    }
    pub(super) fn effective_volume(&self) -> f32 {
        if self.manual_duck || self.discord_active {
            self.config.volume.min(0.10)
        } else {
            self.config.volume
        }
    }
    pub(super) fn update_duck(&self) {
        if let Some(audio) = &self.audio {
            audio.set_volume(self.effective_volume());
        }
        self.emit_snapshot();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_only_played_progress() {
        let mut m = super::Meter::default();
        for p in [500, 500, 45000, 45500, 200, 700] {
            m.sample(p)
        }
        assert_eq!(m.pending, 1500);
    }
}
