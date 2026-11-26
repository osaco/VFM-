//! Per-media subtitle sync memory, persisted as a small JSON file next to the settings.
//!
//! The rules are pure (so they are unit-tested); only the file read/write happens in the app.
//! A folder-level value is the fallback for a new episode of the same show, which gives the
//! "remember sync for the series" behaviour without inventing a preset the user never saved.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Remembered subtitle delay in milliseconds, keyed by media path and by show folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncMemory {
    by_media: BTreeMap<String, i64>,
    by_folder: BTreeMap<String, i64>,
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl SyncMemory {
    pub fn from_json(text: &str) -> Self {
        #[derive(serde::Deserialize, Default)]
        struct Wire {
            #[serde(default)]
            by_media: BTreeMap<String, i64>,
            #[serde(default)]
            by_folder: BTreeMap<String, i64>,
        }
        let wire: Wire = serde_json::from_str(text).unwrap_or_default();
        Self {
            by_media: wire.by_media,
            by_folder: wire.by_folder,
        }
    }

    pub fn to_json(&self) -> String {
        #[derive(serde::Serialize)]
        struct Wire<'a> {
            by_media: &'a BTreeMap<String, i64>,
            by_folder: &'a BTreeMap<String, i64>,
        }
        serde_json::to_string_pretty(&Wire {
            by_media: &self.by_media,
            by_folder: &self.by_folder,
        })
        .unwrap_or_else(|_| "{}".to_string())
    }

    /// Remember a delay for one media file and, when one does not exist yet, for its folder.
    pub fn remember(&mut self, media: &Path, delay_ms: i64) {
        let folder = media.parent().unwrap_or_else(|| Path::new(""));
        self.by_media.insert(key(media), delay_ms);
        self.by_folder.entry(key(folder)).or_insert(delay_ms);
    }

    /// Per-file delay first; otherwise the show folder; otherwise zero.
    pub fn delay_for(&self, media: &Path) -> i64 {
        let media_key = key(media);
        if let Some(delay) = self.by_media.get(&media_key) {
            return *delay;
        }
        let folder = media.parent().unwrap_or_else(|| Path::new(""));
        self.by_folder.get(&key(folder)).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.by_media.is_empty() && self.by_folder.is_empty()
    }
}

/// Path of the sync file for a data directory.
pub fn file_for(data_dir: &Path) -> PathBuf {
    data_dir.join("subtitle-sync.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_per_file_and_falls_back_to_the_show_folder() {
        let mut memory = SyncMemory::default();
        let ep1 = Path::new("D:/Shows/Show/S01E01.mkv");
        let ep2 = Path::new("D:/Shows/Show/S01E02.mkv");
        memory.remember(ep1, 500);
        assert_eq!(memory.delay_for(ep1), 500);
        assert_eq!(
            memory.delay_for(ep2),
            500,
            "next episode inherits the show delay"
        );
        memory.remember(ep2, -200);
        assert_eq!(memory.delay_for(ep2), -200);
        assert_eq!(
            memory.delay_for(ep1),
            500,
            "one file does not overwrite another"
        );
    }

    #[test]
    fn json_round_trip_preserves_delays() {
        let mut memory = SyncMemory::default();
        memory.remember(Path::new("D:/Show/Ep01.mkv"), 350);
        let text = memory.to_json();
        let restored = SyncMemory::from_json(&text);
        assert_eq!(restored, memory);
        assert_eq!(restored.delay_for(Path::new("D:/Show/Ep01.mkv")), 350);
    }

    #[test]
    fn corrupt_json_is_an_empty_memory_not_an_error() {
        let memory = SyncMemory::from_json("{not json");
        assert!(memory.is_empty());
        assert_eq!(memory.delay_for(Path::new("D:/Show/Ep01.mkv")), 0);
    }
}
