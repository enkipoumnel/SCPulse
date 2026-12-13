use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tracing::{debug, warn};

/// Zero-ping local disk audio cache with automatic LRU eviction.
/// Cached tracks replay directly from disk without touching the network during competitive games.
#[derive(Clone)]
pub struct AudioDiskCache {
    dir: PathBuf,
    max_bytes: u64,
}

impl AudioDiskCache {
    pub fn new(app_data_dir: &Path, max_mb: u32) -> Self {
        let dir = app_data_dir.join("audio_cache");
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            max_bytes: (max_mb.max(50) as u64) * 1024 * 1024,
        }
    }

    /// Checks whether a completed cached audio file exists for `track_id`.
    /// Returns `(file_path, mime_type)` if present.
    pub fn lookup(&self, track_id: u64) -> Option<(PathBuf, &'static str)> {
        for (ext, mime) in [("m4a", "audio/mp4"), ("mp3", "audio/mpeg")] {
            let path = self.dir.join(format!("track_{track_id}.{ext}"));
            if path.exists() {
                // Refresh mtime so eviction order is least-recently-used, not first-in-first-out
                if let Ok(file) = fs::File::options().write(true).open(&path) {
                    let _ = file.set_modified(SystemTime::now());
                }
                return Some((path, mime));
            }
        }
        None
    }

    /// Returns `(temp_path, final_path)` for streaming tee-to-disk recording.
    pub fn paths_for_recording(&self, track_id: u64, mime_type: &str) -> (PathBuf, PathBuf) {
        let ext = if mime_type.to_ascii_lowercase().contains("mpeg") {
            "mp3"
        } else {
            "m4a"
        };
        let tmp = self.dir.join(format!("track_{track_id}.{ext}.tmp"));
        let final_path = self.dir.join(format!("track_{track_id}.{ext}"));
        (tmp, final_path)
    }

    /// Finalizes a completed temporary cache file and enforces the max MB LRU budget.
    pub fn commit_temp(&self, tmp_path: &Path, final_path: &Path) {
        if let Err(err) = fs::rename(tmp_path, final_path) {
            warn!(
                "Could not finalize audio cache file {}: {err}",
                final_path.display()
            );
            let _ = fs::remove_file(tmp_path);
            return;
        }
        debug!("Cached track to disk: {}", final_path.display());
        self.enforce_lru_budget();
    }

    pub fn total_size_bytes(&self) -> u64 {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        entries
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    pub fn clear_all(&self) -> u64 {
        let mut removed_bytes = 0u64;
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        removed_bytes = removed_bytes.saturating_add(meta.len());
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
        removed_bytes
    }

    fn enforce_lru_budget(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(PathBuf, u64, SystemTime)> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if path.extension().and_then(|s| s.to_str()) == Some("tmp") {
                    return None;
                }
                let meta = e.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                Some((path, meta.len(), modified))
            })
            .collect();

        let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
        if total <= self.max_bytes {
            return;
        }

        // Evict oldest files first
        files.sort_by_key(|(_, _, modified)| *modified);
        for (path, len, _) in files {
            if total <= self.max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                debug!("LRU evicted cached track: {}", path.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn disk_cache_commit_lookup_and_clear() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("scpulse_cache_test_{unique}"));
        let cache = AudioDiskCache::new(&dir, 50);

        assert!(cache.lookup(42).is_none());
        let (tmp, final_path) = cache.paths_for_recording(42, "audio/mp4");
        fs::write(&tmp, b"fake-m4a-data").unwrap();
        cache.commit_temp(&tmp, &final_path);

        let (found, mime) = cache.lookup(42).unwrap();
        assert_eq!(found, final_path);
        assert_eq!(mime, "audio/mp4");
        assert_eq!(cache.total_size_bytes(), 13);

        assert_eq!(cache.clear_all(), 13);
        assert!(cache.lookup(42).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
