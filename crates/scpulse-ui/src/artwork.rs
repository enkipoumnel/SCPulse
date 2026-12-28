use super::*;
impl ScPulseUi {
    pub(crate) fn prefetch_tracks(&mut self, tracks: &[Track], max_count: usize) -> Task<Message> {
        let mut tasks = Vec::new();
        for track in tracks.iter().take(max_count) {
            if track.artwork_url.is_some() && self.artwork_requested.insert(track.id) {
                // Prefer SoundCloud's native 100x100 `-large.jpg` (9x fewer pixels than 300x300 -> 9x faster CPU blitting!)
                if let Some(url) = track.artwork_url.clone() {
                    let id = track.id;
                    let client = self.media_http.clone();
                    tasks.push(Task::perform(
                        async move {
                            media::fetch_artwork_bytes(client, id, url)
                                .await
                                .map(image::Handle::from_bytes)
                        },
                        move |res| Message::ArtworkLoaded(id, res),
                    ));
                }
            }
            if track.waveform_url.is_some() && self.waveform_requested.insert(track.id) {
                if let Some(url) = track.waveform_url.clone() {
                    let id = track.id;
                    let client = self.media_http.clone();
                    tasks.push(Task::perform(
                        media::fetch_waveform(client, url, 72),
                        move |res| Message::WaveformLoaded(id, res),
                    ));
                }
            }
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    pub(crate) fn prefetch_visible_media(&mut self) -> Task<Message> {
        if self.main_window.is_none() {
            return Task::none();
        }
        let mut visible: Vec<Track> = Vec::with_capacity(40);
        let mut seen: HashSet<u64> = HashSet::with_capacity(48);
        let mut push_unique = |t: Track| {
            if seen.insert(t.id) {
                visible.push(t);
            }
        };

        if let Some(cur) = self.snapshot.current_track.clone() {
            push_unique(cur);
        }
        let page_size = views::PAGE_SIZE;
        match self.active_tab {
            ActiveTab::Home => {
                if let Some(first_wave) = self.wave_tracks.first().cloned() {
                    push_unique(first_wave);
                }
                if let Some(first_like) = self.liked_tracks.first().cloned() {
                    push_unique(first_like);
                }
                if let Some(first_stream) = self.stream_feed.first().cloned() {
                    push_unique(first_stream);
                }
                if let Some(first_hist) = self.history_tracks.first().cloned() {
                    push_unique(first_hist);
                }
                if let Some(first_pl_track) = self.playlists.first().and_then(|p| p.tracks.first())
                {
                    push_unique(first_pl_track.clone());
                }
                for t in self.home_featured_tracks() {
                    push_unique(t);
                }
                for t in self.home_feed_tracks().take(6).cloned() {
                    push_unique(t);
                }
                for t in self.home_release_tracks().take(10).cloned() {
                    push_unique(t);
                }
            }
            ActiveTab::Likes => {
                let start = self.list_page * page_size;
                if let Some(indices) = self.filtered_likes() {
                    for &i in indices.iter().skip(start).take(page_size) {
                        push_unique(self.liked_tracks[i].clone());
                    }
                } else {
                    for t in self.liked_tracks.iter().skip(start).take(page_size) {
                        push_unique(t.clone());
                    }
                }
            }
            ActiveTab::Stream => {
                let start = self.list_page * page_size;
                for t in self.stream_feed.iter().skip(start).take(page_size).cloned() {
                    push_unique(t);
                }
            }
            ActiveTab::Search => {
                let start = self.list_page * page_size;
                for t in self
                    .search_results
                    .iter()
                    .skip(start)
                    .take(page_size)
                    .cloned()
                {
                    push_unique(t);
                }
            }
            ActiveTab::History => {
                let start = self.list_page * page_size;
                for t in self
                    .history_tracks
                    .iter()
                    .skip(start)
                    .take(page_size)
                    .cloned()
                {
                    push_unique(t);
                }
            }
            ActiveTab::Playlists => {
                for pl in &self.playlists {
                    if let Some(first) = pl.tracks.first() {
                        push_unique(first.clone());
                    }
                }
            }
            ActiveTab::PlaylistDetail(idx) => {
                if let Some(pl) = self.playlists.get(idx) {
                    let start = self.list_page * page_size;
                    for t in pl.tracks.iter().skip(start).take(page_size).cloned() {
                        push_unique(t);
                    }
                }
            }
            ActiveTab::Queue => {
                for t in self
                    .active_queue
                    .iter()
                    .skip(self.snapshot.queue_index + self.queue_page * page_size)
                    .take(page_size)
                    .cloned()
                {
                    push_unique(t);
                }
            }
            ActiveTab::Artist => {
                if let Some(profile) = &self.artist_profile {
                    for t in profile.popular_tracks.iter().take(25).cloned() {
                        push_unique(t);
                    }
                    for t in profile.latest_tracks.iter().take(20).cloned() {
                        push_unique(t);
                    }
                }
            }
            ActiveTab::Artists => {
                let avatar_task = self.prefetch_artist_avatars();
                let max_count = visible.len().min(64);
                let tracks_task = self.prefetch_tracks(&visible, max_count);
                return Task::batch([avatar_task, tracks_task]);
            }
            ActiveTab::ForYou => {
                let queries: Vec<_> = views::mix_queries()
                    .filter(|q| {
                        !self.mix_covers.contains_key(*q)
                            && self.pending_mixes.insert(q.to_string())
                    })
                    .map(str::to_owned)
                    .collect();
                if !queries.is_empty() {
                    let _ = self.cmd_tx.send(PlayerCommand::PreviewMixes(queries));
                }
                // Prefetch covers for the 3 special cards (Wave, Forgotten Hits, Daily Mix)
                if let Some(t) = self
                    .wave_tracks
                    .first()
                    .or_else(|| self.liked_tracks.first())
                {
                    push_unique(t.clone());
                }
                if let Some(t) = playable_tracks(&self.liked_tracks).next() {
                    push_unique(t.clone());
                }
                if let Some(t) = playable_tracks(&self.liked_tracks).next_back() {
                    push_unique(t.clone());
                }
                // Prefetch sample track covers for the auto-discovered Top Artists row
                let top = views::top_artists(self);
                for t in self
                    .liked_tracks
                    .iter()
                    .chain(&self.history_tracks)
                    .filter(|t| top.iter().any(|a| a.3 == t.id))
                {
                    push_unique(t.clone());
                }
                let avatar_task = self.prefetch_artist_avatars();
                let max_count = visible.len().min(64);
                let tracks_task = self.prefetch_tracks(&visible, max_count);
                return Task::batch([avatar_task, tracks_task]);
            }
            _ => {}
        }
        // Also prefetch first 8 upcoming queue items for the right panel
        if !self.active_queue.is_empty() {
            let start = self
                .snapshot
                .queue_index
                .min(self.active_queue.len().saturating_sub(1));
            for t in self.active_queue[start..]
                .iter()
                .skip(self.queue_page * page_size)
                .take(8)
                .cloned()
            {
                push_unique(t);
            }
        }
        let max_count = visible.len().min(64);
        self.prefetch_tracks(&visible, max_count)
    }

    pub(crate) fn hd_artwork_for(&self, track_id: u64) -> Option<&image::Handle> {
        if let Some((hd_id, ref bundle)) = self.current_hd_artwork {
            if hd_id == track_id {
                return Some(&bundle.handle);
            }
        }
        self.artwork_cache.get(&track_id)
    }

    pub(crate) fn blurred_artwork_for(&self, track_id: u64) -> Option<&image::Handle> {
        if let Some((hd_id, ref bundle)) = self.current_hd_artwork {
            if hd_id == track_id {
                return bundle.blurred.as_ref();
            }
        }
        None
    }

    pub(crate) fn cover_accent_for(&self, track_id: u64) -> iced::Color {
        if let Some((hd_id, ref bundle)) = self.current_hd_artwork {
            if hd_id == track_id {
                return bundle.accent;
            }
        }
        theme::colors().accent
    }

    pub(crate) fn fetch_user_avatar(&self, avatar_url: String) -> Task<Message> {
        use std::hash::{Hash, Hasher};
        let mut key = std::collections::hash_map::DefaultHasher::new();
        avatar_url.hash(&mut key);
        let id = key.finish();
        let hd_url = avatar_url
            .replace("-large.", "-t300x300.")
            .replace("-badge.", "-t300x300.");
        let client = self.media_http.clone();
        Task::perform(
            async move {
                media::fetch_artwork_bytes(client, id, hd_url)
                    .await
                    .map(image::Handle::from_bytes)
            },
            move |image| Message::UserAvatarLoaded(avatar_url.clone(), image),
        )
    }

    pub(crate) fn artist_avatar_for(&self, artist_id: u64) -> Option<&image::Handle> {
        self.artist_avatar_cache.get(&artist_id)
    }

    pub(crate) fn fetch_artist_avatar(&mut self, profile: &ArtistProfile) -> Task<Message> {
        if self.artist_avatar_cache.contains_key(&profile.id) {
            return Task::none();
        }
        let Some(url) = profile.avatar_hd() else {
            return Task::none();
        };
        let artist_id = profile.id;
        self.artist_avatar_requested.insert(artist_id);
        let cache_key = artist_id.wrapping_add(900_000_000_000);
        let client = self.media_http.clone();
        Task::perform(
            async move {
                media::fetch_hd_artwork_bytes(client, cache_key, url)
                    .await
                    .map(image::Handle::from_bytes)
            },
            move |res| Message::ArtistAvatarLoaded(artist_id, res),
        )
    }

    pub(crate) fn prefetch_artist_avatars(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for artist in self.favorite_artists.iter().take(48) {
            if self.artist_avatar_cache.contains_key(&artist.id) {
                continue;
            }
            if !self.artist_avatar_requested.insert(artist.id) {
                continue;
            }
            if let Some(url) = artist.avatar_medium() {
                let artist_id = artist.id;
                let cache_key = artist_id.wrapping_add(900_000_000_000);
                let client = self.media_http.clone();
                tasks.push(Task::perform(
                    async move {
                        media::fetch_artwork_bytes(client, cache_key, url)
                            .await
                            .map(image::Handle::from_bytes)
                    },
                    move |res| Message::ArtistAvatarLoaded(artist_id, res),
                ));
            }
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    pub(crate) fn fetch_hd_artwork_for_track(&self, track: &Track) -> Task<Message> {
        if self
            .current_hd_artwork
            .as_ref()
            .is_some_and(|(id, _)| *id == track.id)
        {
            return Task::none();
        }
        let Some(url) = track.artwork_url.clone() else {
            return Task::none();
        };
        let id = track.id;
        let client = self.media_http.clone();
        Task::perform(
            async move {
                media::fetch_hd_artwork_bytes(client, id, url)
                    .await
                    .map(build_hd_artwork_bundle)
            },
            move |res| Message::HdArtworkLoaded(id, res),
        )
    }

    pub(crate) fn fetch_lyrics_for_track(&mut self, track: &Track) -> Task<Message> {
        if self.lyrics_track_id == Some(track.id) && !matches!(self.lyrics_state, LyricsState::Idle)
        {
            return Task::none();
        }
        self.lyrics_track_id = Some(track.id);
        self.lyrics_state = LyricsState::Loading;
        let id = track.id;
        let title = track.title.clone();
        let artist = track.artist.clone();
        let duration_ms = track.duration_ms;
        let client = self.media_http.clone();
        Task::perform(
            media::fetch_lyrics(client, title, artist, duration_ms),
            move |state| Message::LyricsLoaded(id, state),
        )
    }
}
