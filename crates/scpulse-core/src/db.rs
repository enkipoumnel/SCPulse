use crate::config::AppConfig;
use crate::models::{FavoriteArtist, Playlist, Track, UserProfile};
use anyhow::{Context, Result};
use redb::{Database, ReadableTable, TableDefinition};
use std::path::PathBuf;
use std::sync::Arc;
use tracing::warn;

const CONFIG_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("config");
const PROFILE_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("user_profile");
const LIKES_TABLE: TableDefinition<u32, &[u8]> = TableDefinition::new("liked_tracks");
const PLAYLISTS_TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("playlists");
const STATS: TableDefinition<(u64, i32, u64), &[u8]> = TableDefinition::new("listening_by_day");
const PREFS: TableDefinition<u64, &[u8]> = TableDefinition::new("discovery_preferences");
const HISTORY_TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("play_history");
const FAVORITE_ARTISTS_TABLE: TableDefinition<u32, &[u8]> =
    TableDefinition::new("favorite_artists");
const LOCAL_LIKES_TABLE: TableDefinition<u32, &[u8]> = TableDefinition::new("local_only_likes");

pub const MAX_HISTORY_ENTRIES: usize = 200;

/// Ultra-fast pure-Rust ACID embedded storage (`redb`) for sub-50ms cold start.
#[derive(Clone)]
pub struct LocalDb {
    db: Arc<Database>,
    data_dir: PathBuf,
}

impl LocalDb {
    pub fn open_default() -> Result<Self> {
        let data_dir = crate::app_data_dir()?;
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("Failed to create app data dir: {}", data_dir.display()))?;
        let db_path = data_dir.join("scpulse_cache.redb");
        Self::open_at(db_path, data_dir)
    }

    pub fn open_at(db_path: PathBuf, data_dir: PathBuf) -> Result<Self> {
        let db = Database::create(&db_path)
            .with_context(|| format!("Failed to open redb database at {}", db_path.display()))?;

        // Ensure all tables exist upfront
        let write_txn = db.begin_write()?;
        {
            let _ = write_txn.open_table(CONFIG_TABLE)?;
            let _ = write_txn.open_table(STATS)?;
            let _ = write_txn.open_table(PREFS)?;
            let _ = write_txn.open_table(PROFILE_TABLE)?;
            let _ = write_txn.open_table(LIKES_TABLE)?;
            let _ = write_txn.open_table(PLAYLISTS_TABLE)?;
            let _ = write_txn.open_table(HISTORY_TABLE)?;
            let _ = write_txn.open_table(FAVORITE_ARTISTS_TABLE)?;
            let _ = write_txn.open_table(LOCAL_LIKES_TABLE)?;
        }
        write_txn.commit()?;

        Ok(Self {
            db: Arc::new(db),
            data_dir,
        })
    }

    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    pub fn preferences(&self, user: u64) -> crate::Preferences {
        let read = || -> Result<_> {
            let tx = self.db.begin_read()?;
            let table = tx.open_table(PREFS)?;
            let value = table.get(user)?;
            Ok(match value {
                Some(v) => serde_json::from_slice(v.value())?,
                None => crate::Preferences::default(),
            })
        };
        read().unwrap_or_else(|e| {
            warn!("Preferences: {e}");
            Default::default()
        })
    }
    pub fn save_preferences(&self, user: u64, prefs: &crate::Preferences) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(PREFS)?
            .insert(user, serde_json::to_vec(prefs)?.as_slice())?;
        tx.commit()?;
        Ok(())
    }
    pub fn listen(
        &self,
        key: (u64, i32, u64),
        track: &Track,
        ms: u64,
        started: bool,
    ) -> Result<()> {
        let tx = self.db.begin_write()?;
        {
            let mut table = tx.open_table(STATS)?;
            let mut item: crate::Listening = match table.get(key)? {
                Some(v) => serde_json::from_slice(v.value())?,
                None => crate::Listening {
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    ..Default::default()
                },
            };
            item.ms += ms;
            item.plays += u64::from(started);
            table.insert(key, serde_json::to_vec(&item)?.as_slice())?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn report(&self, user: u64, period: crate::Period) -> Result<crate::Report> {
        let (from, to) = period.bounds(chrono::Local::now().date_naive());
        let tx = self.db.begin_read()?;
        let table = tx.open_table(STATS)?;
        let rows = table.range((user, from, 0)..=(user, to, u64::MAX))?;
        Ok(crate::Report::build(rows.flatten().filter_map(|(k, v)| {
            let (_, day, id) = k.value();
            Some((day, id, serde_json::from_slice(v.value()).ok()?))
        })))
    }
    pub fn load_config(&self) -> AppConfig {
        let read_txn = match self.db.begin_read() {
            Ok(tx) => tx,
            Err(err) => {
                warn!("LocalDb load_config begin_read failed: {err}");
                return AppConfig::default();
            }
        };
        let table = match read_txn.open_table(CONFIG_TABLE) {
            Ok(t) => t,
            Err(err) => {
                warn!("LocalDb load_config open_table failed: {err}");
                return AppConfig::default();
            }
        };
        let guard = match table.get("app_config") {
            Ok(Some(g)) => g,
            Ok(None) => return AppConfig::default(),
            Err(err) => {
                warn!("LocalDb load_config get failed: {err}");
                return AppConfig::default();
            }
        };
        match serde_json::from_slice(guard.value()) {
            Ok(cfg) => cfg,
            Err(err) => {
                warn!("LocalDb load_config JSON parse failed (using defaults): {err}");
                AppConfig::default()
            }
        }
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<()> {
        let bytes = serde_json::to_vec(config)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(CONFIG_TABLE)?;
            table.insert("app_config", bytes.as_slice())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_profile(&self) -> Option<UserProfile> {
        let read_txn = self.db.begin_read().ok()?;
        let table = read_txn.open_table(PROFILE_TABLE).ok()?;
        let guard = table.get("me").ok()??;
        match serde_json::from_slice(guard.value()) {
            Ok(p) => Some(p),
            Err(err) => {
                warn!("LocalDb load_profile JSON parse failed: {err}");
                None
            }
        }
    }

    pub fn save_profile(&self, profile: &UserProfile) -> Result<()> {
        let bytes = serde_json::to_vec(profile)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(PROFILE_TABLE)?;
            table.insert("me", bytes.as_slice())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    /// Restore only the local preferences belonging to the authenticated user.
    pub fn restore_account_preferences(&self, user_id: u64) -> Result<()> {
        let read = self.db.begin_read()?;
        let table = read.open_table(CONFIG_TABLE)?;
        if let Some(data) = table.get(format!("local_account_{user_id}").as_str())? {
            let (likes, removed, artists): (Vec<Track>, Vec<u64>, Vec<FavoriteArtist>) =
                serde_json::from_slice(data.value())?;
            self.save_local_only_likes(&likes)?;
            self.save_local_removed_like_ids(&removed)?;
            self.save_favorite_artists(&artists)?;
        }
        Ok(())
    }

    pub fn clear_account_cache(&self) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        {
            let mut profile_tbl = write_txn.open_table(PROFILE_TABLE)?;
            let _ = profile_tbl.remove("me")?;
        }
        if let Some(profile) = self.load_profile() {
            let archive = serde_json::to_vec(&(
                self.load_local_only_likes(),
                self.load_local_removed_like_ids(),
                self.load_favorite_artists(),
            ))?;
            write_txn.open_table(CONFIG_TABLE)?.insert(
                format!("local_account_{}", profile.id).as_str(),
                archive.as_slice(),
            )?;
        }
        write_txn
            .open_table(CONFIG_TABLE)?
            .remove("local_removed_like_ids")?;
        write_txn.delete_table(HISTORY_TABLE)?;
        write_txn.open_table(HISTORY_TABLE)?;
        write_txn.delete_table(FAVORITE_ARTISTS_TABLE)?;
        write_txn.open_table(FAVORITE_ARTISTS_TABLE)?;
        write_txn.delete_table(LOCAL_LIKES_TABLE)?;
        write_txn.open_table(LOCAL_LIKES_TABLE)?;
        write_txn.delete_table(LIKES_TABLE)?;
        write_txn.open_table(LIKES_TABLE)?;
        write_txn.delete_table(PLAYLISTS_TABLE)?;
        write_txn.open_table(PLAYLISTS_TABLE)?;
        write_txn.commit()?;
        Ok(())
    }

    pub fn save_liked_tracks(&self, tracks: &[Track]) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        write_txn.delete_table(LIKES_TABLE)?;
        {
            let mut table = write_txn.open_table(LIKES_TABLE)?;
            for (idx, track) in tracks.iter().enumerate() {
                let bytes = serde_json::to_vec(track)?;
                table.insert(idx as u32, bytes.as_slice())?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_liked_tracks(&self) -> Vec<Track> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(LIKES_TABLE) else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        if let Ok(iter) = table.iter() {
            for item in iter.flatten() {
                if let Ok(track) = serde_json::from_slice::<Track>(item.1.value()) {
                    tracks.push(track);
                }
            }
        }
        tracks
    }

    pub fn save_playlist(&self, playlist: &Playlist) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(PLAYLISTS_TABLE)?
            .insert(playlist.id, serde_json::to_vec(playlist)?.as_slice())?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_playlists(&self, playlists: &[Playlist]) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        write_txn.delete_table(PLAYLISTS_TABLE)?;
        {
            let mut table = write_txn.open_table(PLAYLISTS_TABLE)?;
            for pl in playlists {
                let bytes = serde_json::to_vec(pl)?;
                table.insert(pl.id, bytes.as_slice())?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_playlists(&self) -> Vec<Playlist> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(PLAYLISTS_TABLE) else {
            return Vec::new();
        };
        let mut playlists = Vec::new();
        if let Ok(iter) = table.iter() {
            for item in iter.flatten() {
                if let Ok(pl) = serde_json::from_slice::<Playlist>(item.1.value()) {
                    playlists.push(pl);
                }
            }
        }
        playlists
    }

    pub fn record_history(&self, track: &Track, timestamp_ms: u64) -> Result<()> {
        let bytes = serde_json::to_vec(track)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(HISTORY_TABLE)?;
            table.insert(timestamp_ms, bytes.as_slice())?;

            use redb::ReadableTableMetadata;
            while table.len()? > MAX_HISTORY_ENTRIES as u64 {
                table.pop_first()?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_history(&self) -> Vec<Track> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(HISTORY_TABLE) else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        if let Ok(iter) = table.iter() {
            for item in iter.rev().flatten() {
                if let Ok(track) = serde_json::from_slice::<Track>(item.1.value()) {
                    tracks.push(track);
                }
            }
        }
        tracks
    }

    pub fn save_favorite_artists(&self, artists: &[FavoriteArtist]) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(FAVORITE_ARTISTS_TABLE)?;
            let keys: Vec<u32> = table.iter()?.flatten().map(|(k, _)| k.value()).collect();
            for k in keys {
                let _ = table.remove(k)?;
            }
            for (idx, artist) in artists.iter().enumerate() {
                let bytes = serde_json::to_vec(artist)?;
                table.insert(idx as u32, bytes.as_slice())?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_favorite_artists(&self) -> Vec<FavoriteArtist> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(FAVORITE_ARTISTS_TABLE) else {
            return Vec::new();
        };
        let mut artists = Vec::new();
        if let Ok(iter) = table.iter() {
            for item in iter.flatten() {
                if let Ok(a) = serde_json::from_slice::<FavoriteArtist>(item.1.value()) {
                    artists.push(a);
                }
            }
        }
        artists
    }

    pub fn save_local_only_likes(&self, tracks: &[Track]) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(LOCAL_LIKES_TABLE)?;
            let keys: Vec<u32> = table.iter()?.flatten().map(|(k, _)| k.value()).collect();
            for k in keys {
                let _ = table.remove(k)?;
            }
            for (idx, track) in tracks.iter().enumerate() {
                let bytes = serde_json::to_vec(track)?;
                table.insert(idx as u32, bytes.as_slice())?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_local_only_likes(&self) -> Vec<Track> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(LOCAL_LIKES_TABLE) else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        if let Ok(iter) = table.iter() {
            for item in iter.flatten() {
                if let Ok(t) = serde_json::from_slice::<Track>(item.1.value()) {
                    tracks.push(t);
                }
            }
        }
        tracks
    }

    pub fn save_local_removed_like_ids(&self, ids: &[u64]) -> Result<()> {
        let bytes = serde_json::to_vec(ids)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(CONFIG_TABLE)?;
            table.insert("local_removed_like_ids", bytes.as_slice())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn load_local_removed_like_ids(&self) -> Vec<u64> {
        let Ok(read_txn) = self.db.begin_read() else {
            return Vec::new();
        };
        let Ok(table) = read_txn.open_table(CONFIG_TABLE) else {
            return Vec::new();
        };
        let Ok(Some(guard)) = table.get("local_removed_like_ids") else {
            return Vec::new();
        };
        serde_json::from_slice(guard.value()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn roundtrip_config_and_likes() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("scpulse_test_{unique}"));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LocalDb::open_at(dir.join("test.redb"), dir.clone()).unwrap();

        let mut cfg = db.load_config();
        assert!(cfg.autoplay_station);
        cfg.volume = 0.42;
        db.save_config(&cfg).unwrap();
        assert!((db.load_config().volume - 0.42).abs() < 1e-5);

        let sample_track = Track {
            id: 12345,
            title: "Resonance".into(),
            artist: "HOME".into(),
            artist_id: None,
            duration_ms: 212_000,
            playback_count: None,
            artwork_url: Some("https://i1.sndcdn.com/artworks-000-large.jpg".into()),
            waveform_url: None,
            permalink_url: "https://soundcloud.com/home-2001/resonance".into(),
            liked: true,
            track_authorization: None,
            transcodings: vec![],
        };

        db.save_liked_tracks(std::slice::from_ref(&sample_track))
            .unwrap();
        let loaded = db.load_liked_tracks();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title, "Resonance");
        assert_eq!(
            loaded[0].artwork_small().as_deref(),
            Some("https://i1.sndcdn.com/artworks-000-badge.jpg")
        );

        db.save_profile(&UserProfile {
            id: 1,
            username: "alice".into(),
            permalink: "alice".into(),
            avatar_url: None,
        })
        .unwrap();
        db.save_local_only_likes(&loaded).unwrap();
        db.save_local_removed_like_ids(&[22]).unwrap();
        db.record_history(&sample_track, 1).unwrap();
        db.clear_account_cache().unwrap();
        db.restore_account_preferences(2).unwrap();
        assert!(db.load_profile().is_none());
        assert!(db.load_history().is_empty());
        assert!(db.load_liked_tracks().is_empty());
        assert!(db.load_local_only_likes().is_empty());
        assert!(db.load_local_removed_like_ids().is_empty());
        db.restore_account_preferences(1).unwrap();
        assert_eq!(db.load_local_only_likes()[0].id, 12345);
        assert_eq!(db.load_local_removed_like_ids(), [22]);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
