//! Phase 4 glue between vfm-core library/queue state and the Slint LibraryWindow / queue
//! panel. All mutations to the queue and database happen here on the UI thread; libVLC is
//! never touched from this module (callers provide a small playback sink trait).

use std::path::{Path, PathBuf};

use slint::{SharedString, VecModel};
use vfm_core::{
    parse_m3u, FolderScanner, LibraryEntry, LibraryFilter, LibraryStore, MediaItem, MediaKind,
    Queue, ScanOptions, SortMode, StreamEntry, ViewMode,
};

use crate::{LibraryWindow, MediaRow, PlayerWindow, QueueRow};

// Re-exports used by the shell's wiring.
pub use vfm_core::ThumbnailCache;

/// Which library section is showing. Mirrors the sidebar index in Slint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Home,
    Videos,
    Music,
    Network,
    Playlists,
    Recent,
    Pinned,
    Folders,
}

impl Section {
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Videos,
            2 => Self::Music,
            3 => Self::Network,
            4 => Self::Playlists,
            5 => Self::Recent,
            6 => Self::Pinned,
            7 => Self::Folders,
            _ => Self::Home,
        }
    }

    /// Inverse of [`Section::from_index`], so code that moves the section can also move the
    /// sidebar highlight to match instead of leaving them out of step.
    pub fn index(self) -> i32 {
        match self {
            Self::Home => 0,
            Self::Videos => 1,
            Self::Music => 2,
            Self::Network => 3,
            Self::Playlists => 4,
            Self::Recent => 5,
            Self::Pinned => 6,
            Self::Folders => 7,
        }
    }

    /// i18n key naming the section, for the breadcrumb.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Home => "library.home",
            Self::Videos => "library.videos",
            Self::Music => "library.music",
            Self::Network => "library.network",
            Self::Playlists => "library.playlists",
            Self::Recent => "library.recent",
            Self::Pinned => "library.pinned",
            Self::Folders => "library.folders",
        }
    }
}

/// Where the user has been in the library, so Back/Forward can walk that path.
///
/// The sidebar used to be decremented instead, which is not navigation: it ignored where the
/// user had actually been and could not go forward again after a Back.
#[derive(Debug, Clone, Default)]
pub struct NavHistory {
    steps: Vec<Section>,
    /// Index of the shown step. Only meaningful when `steps` is non-empty.
    pos: usize,
}

impl NavHistory {
    pub fn new(start: Section) -> Self {
        Self {
            steps: vec![start],
            pos: 0,
        }
    }

    pub fn current(&self) -> Option<Section> {
        self.steps.get(self.pos).copied()
    }

    /// How many steps are remembered. Used by the cap and by the tests.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Show `section`. Going somewhere new drops the forward branch, exactly like a browser.
    pub fn visit(&mut self, section: Section) {
        if self.is_empty() {
            *self = Self::new(section);
            return;
        }
        if self.current() == Some(section) {
            return;
        }
        self.steps.truncate(self.pos + 1);
        self.steps.push(section);
        self.pos = self.len() - 1;
    }

    pub fn can_back(&self) -> bool {
        self.pos > 0
    }

    pub fn can_forward(&self) -> bool {
        self.len() > 1 && self.pos + 1 < self.len()
    }

    pub fn back(&mut self) -> Option<Section> {
        if !self.can_back() {
            return None;
        }
        self.pos -= 1;
        self.steps.get(self.pos).copied()
    }

    pub fn forward(&mut self) -> Option<Section> {
        if !self.can_forward() {
            return None;
        }
        self.pos += 1;
        self.steps.get(self.pos).copied()
    }

    /// Cap the stack so a long browsing session cannot grow it without bound.
    pub fn trim(&mut self, max: usize) {
        if max == 0 || self.len() <= max {
            return;
        }
        let drop = self.len() - max;
        self.steps.drain(0..drop);
        self.pos = self.pos.saturating_sub(drop);
    }
}

/// State owned by the library controller.
pub struct LibraryController {
    pub section: Section,
    /// Sections the user has opened, for Back/Forward.
    pub nav: NavHistory,
    pub query: String,
    pub sort: SortMode,
    pub view: ViewMode,
    pub rows: Vec<LibraryEntry>,
    pub selected: Option<usize>,
    pub thumbs: ThumbnailCache,
    scan_cancel: Option<vfm_core::ScanCancellation>,
}

impl LibraryController {
    pub fn new(thumbs: ThumbnailCache) -> Self {
        Self {
            section: Section::Home,
            nav: NavHistory::new(Section::Home),
            query: String::new(),
            sort: SortMode::NameAsc,
            view: ViewMode::List,
            rows: Vec::new(),
            selected: None,
            thumbs,
            scan_cancel: None,
        }
    }

    /// Reload the visible rows from the store for the current section.
    pub fn reload(&mut self, db: &LibraryStore) -> Result<(), rusqlite::Error> {
        let mut entries = match self.section {
            Section::Home => {
                let mut e = db.recent_entries(24)?;
                // Continue-watching first: items with a saved position but not watched.
                e.sort_by_key(|x| (!x.watched && x.position_ms > 0) as u8);
                e.reverse();
                e
            }
            Section::Videos => db
                .all_entries()?
                .into_iter()
                .filter(|e| e.kind == MediaKind::Video)
                .collect(),
            Section::Music => db
                .all_entries()?
                .into_iter()
                .filter(|e| e.kind == MediaKind::Music)
                .collect(),
            Section::Network => {
                // Streams are shown as synthetic entries with a `stream:` prefix.
                db.streams()?
                    .into_iter()
                    .map(|s| {
                        let mut e = LibraryEntry::new(PathBuf::from(format!("stream:{}", s.url)))
                            .unwrap_or_else(|| LibraryEntry {
                                path: PathBuf::from(&s.url),
                                title: s.title.clone(),
                                kind: MediaKind::Stream,
                                duration_ms: 0,
                                size_bytes: 0,
                                added: 0,
                                last_played: 0,
                                position_ms: 0,
                                watched: false,
                                pinned: false,
                                thumbnail: None,
                            });
                        e.kind = MediaKind::Stream;
                        e.title = s.title;
                        e
                    })
                    .collect()
            }
            Section::Playlists => Vec::new(), // populated on demand when a playlist is opened
            Section::Recent => db.recent_entries(200)?,
            Section::Pinned => db.pinned_entries()?,
            Section::Folders => {
                let mut out = Vec::new();
                for folder in db.folders()? {
                    out.extend(db.entries_in_folder(&folder)?);
                }
                // de-duplicate by path (folders can overlap)
                let mut seen = std::collections::HashSet::new();
                out.retain(|e| seen.insert(e.path.clone()));
                out
            }
        };
        let filter = LibraryFilter {
            query: self.query.clone(),
            kind: None,
            unwatched_only: false,
            sort: self.sort,
        };
        entries = filter.apply(entries);
        self.rows = entries;
        self.selected = None;
        Ok(())
    }

    /// Start a cancellable incremental folder scan, upserting each discovered file.
    pub fn scan_folder(
        &mut self,
        db: &LibraryStore,
        folder: &Path,
        replace: bool,
    ) -> Result<usize, rusqlite::Error> {
        if replace {
            let existing = db.entries_in_folder(folder)?;
            for e in &existing {
                db.set_watched(&e.path, false)?; // keep rows; caller may delete if desired
            }
        }
        db.add_folder(folder)?;
        let scanner = FolderScanner::new();
        self.scan_cancel = Some(scanner.cancellation());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut count = 0;
        for entry in scanner.scan(folder, &ScanOptions::default()) {
            if self.scan_cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                break;
            }
            let mut entry = entry;
            entry.added = now;
            db.upsert_entry(&entry)?;
            count += 1;
        }
        self.scan_cancel = None;
        self.reload(db)?;
        Ok(count)
    }

    #[allow(dead_code)] // wired when the scan-progress UI lands
    pub fn cancel_scan(&self) {
        if let Some(c) = &self.scan_cancel {
            c.cancel();
        }
    }

    pub fn entry(&self, index: usize) -> Option<&LibraryEntry> {
        self.rows.get(index)
    }

    #[allow(dead_code)] // wired to the library context menu in Phase 7
    pub fn mark_watched(
        &mut self,
        db: &LibraryStore,
        index: usize,
        watched: bool,
    ) -> Result<(), rusqlite::Error> {
        if let Some(e) = self.rows.get(index) {
            db.set_watched(&e.path, watched)?;
            self.reload(db)?;
        }
        Ok(())
    }

    pub fn toggle_pin(&mut self, db: &LibraryStore, index: usize) -> Result<bool, rusqlite::Error> {
        let Some(e) = self.rows.get(index) else {
            return Ok(false);
        };
        let next = !e.pinned;
        db.set_pinned(&e.path, next)?;
        self.reload(db)?;
        Ok(next)
    }
}

/// Convert a core entry into the Slint row representation.
pub fn to_slint(entry: &LibraryEntry, thumbs: &ThumbnailCache, duration_label: String) -> MediaRow {
    let subtitle = match entry.kind {
        MediaKind::Stream => String::from("network stream"),
        MediaKind::Music => entry.title.clone(),
        MediaKind::Video => {
            let ep = entry
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            ep
        }
    };
    let (has_thumbnail, thumbnail) = match thumbs.get(&entry.path) {
        Some(p) => (true, slint::Image::load_from_path(&p).unwrap_or_default()),
        None => (false, slint::Image::default()),
    };
    MediaRow {
        path: SharedString::from(entry.path.to_string_lossy().as_ref()),
        title: SharedString::from(entry.title.as_str()),
        subtitle: SharedString::from(subtitle.as_str()),
        kind: SharedString::from(entry.kind.name()),
        duration: SharedString::from(duration_label.as_str()),
        size: SharedString::from(entry.size_label().as_str()),
        progress: entry.progress(),
        watched: entry.watched,
        pinned: entry.pinned,
        has_thumbnail,
        thumbnail,
    }
}

/// Move the library to `section`: update the controller, optionally record the step in the
/// Back/Forward history, reload the rows and sync the sidebar highlight, breadcrumb and the
/// network panel. Every entry point (sidebar click, Back, Forward, the `Search`/`Back`/
/// `Forward` bindings) goes through here so the widget can never disagree with the controller.
pub fn apply_section(
    win: &LibraryWindow,
    db: &LibraryStore,
    controller: &std::sync::Mutex<LibraryController>,
    section: Section,
    record: bool,
) -> Result<(), rusqlite::Error> {
    {
        let mut c = controller.lock().unwrap();
        c.section = section;
        if record {
            c.nav.visit(section);
            c.nav.trim(50);
        }
        c.reload(db)?;
        push_rows(win, &c);
        // Read the flags from the same lock that just changed the history, so the arrows can
        // never disagree with where the controller actually is.
        win.set_can_go_back(c.nav.can_back());
        win.set_can_go_forward(c.nav.can_forward());
    }
    win.set_sidebar_index(section.index());
    win.set_breadcrumb(
        crate::i18n::translate(crate::i18n::ui_language(), section.i18n_key()).into(),
    );
    let network = section == Section::Network;
    win.set_show_network_form(network);
    if network {
        win.set_input_mode(3);
    }
    Ok(())
}

pub fn push_rows(win: &LibraryWindow, controller: &LibraryController) {
    let model = VecModel::<MediaRow>::default();
    for entry in &controller.rows {
        let duration = if entry.duration_ms > 0 {
            vfm_core::format_timecode(entry.duration_ms)
        } else {
            String::new()
        };
        model.push(to_slint(entry, &controller.thumbs, duration));
    }
    win.set_rows(slint::ModelRc::new(model));
}

pub fn queue_rows(queue: &Queue) -> Vec<QueueRow> {
    queue
        .items()
        .iter()
        .map(|item| QueueRow {
            path: SharedString::from(item.path.to_string_lossy().as_ref()),
            title: SharedString::from(item.title.as_str()),
            duration: if item.duration_ms > 0 {
                SharedString::from(vfm_core::format_timecode(item.duration_ms).as_str())
            } else {
                SharedString::default()
            },
            playing: false,
        })
        .collect()
}

pub fn push_queue_rows(win: &PlayerWindow, queue: &Queue) {
    let model = VecModel::<QueueRow>::default();
    for mut row in queue_rows(queue) {
        if let Some(i) = queue.current_index() {
            row.playing = queue
                .items()
                .get(i)
                .map(|m| row.path.as_str() == m.path.to_string_lossy().as_ref())
                .unwrap_or(false);
        }
        model.push(row);
    }
    win.set_queue_rows(slint::ModelRc::new(model));
    win.set_queue_current(queue.current_index().map(|i| i as i32).unwrap_or(-1));
}

/// Read a stream source from pasted text. A URL is used directly; a local M3U file is parsed.
pub fn stream_entries_from_text(text: &str) -> Vec<StreamEntry> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let path = Path::new(trimmed);
    if path.is_file() {
        if let Ok(content) = std::fs::read_to_string(path) {
            let parsed = parse_m3u(&content, Some(trimmed));
            if !parsed.is_empty() {
                return parsed;
            }
        }
        return Vec::new();
    }
    if trimmed.to_ascii_lowercase().ends_with(".m3u8")
        || trimmed.to_ascii_lowercase().ends_with(".m3u")
    {
        // Remote playlist: hand the URL to libVLC, which expands it itself.
        return vec![StreamEntry {
            url: trimmed.to_string(),
            title: Path::new(trimmed)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| trimmed.to_string()),
        }];
    }
    vec![StreamEntry {
        url: trimmed.to_string(),
        title: trimmed.to_string(),
    }]
}

pub fn item_from_entry(entry: &LibraryEntry) -> MediaItem {
    let mut item = MediaItem::new(entry.path.clone());
    item.title = entry.title.clone();
    item.duration_ms = entry.duration_ms;
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_index_round_trips() {
        for i in 0..8 {
            let s = Section::from_index(i);
            assert_eq!(Section::index(s), i, "{s:?} must map back to {i}");
            assert!(!s.i18n_key().is_empty());
        }
        // Anything out of range falls back to Home rather than panicking.
        assert_eq!(Section::from_index(99).index(), 0);
        assert_eq!(Section::from_index(-3).index(), 0);
    }

    #[test]
    fn nav_history_walks_the_path_the_user_took() {
        let mut h = NavHistory::new(Section::Home);
        assert!(!h.can_back());
        assert!(!h.can_forward());
        h.visit(Section::Videos);
        h.visit(Section::Music);
        assert_eq!(h.current(), Some(Section::Music));
        assert_eq!(h.back(), Some(Section::Videos));
        assert_eq!(h.back(), Some(Section::Home));
        assert_eq!(h.back(), None, "must stop at the first step");
        assert_eq!(h.forward(), Some(Section::Videos));
        assert_eq!(h.forward(), Some(Section::Music));
        assert_eq!(h.forward(), None, "must stop at the newest step");
    }

    #[test]
    fn a_new_visit_drops_the_forward_branch() {
        let mut h = NavHistory::new(Section::Home);
        h.visit(Section::Videos);
        h.visit(Section::Music);
        h.back();
        assert!(h.can_forward());
        h.visit(Section::Playlists);
        assert!(
            !h.can_forward(),
            "branching must discard the old forward steps"
        );
        assert_eq!(h.current(), Some(Section::Playlists));
        assert_eq!(h.back(), Some(Section::Videos));
    }

    #[test]
    fn revisiting_the_same_section_is_not_a_step() {
        let mut h = NavHistory::new(Section::Home);
        h.visit(Section::Home);
        assert_eq!(h.len(), 1, "the current section must not push a no-op step");
        h.visit(Section::Recent);
        h.visit(Section::Recent);
        assert_eq!(
            h.len(),
            2,
            "a repeat visit must not add a second Recent step"
        );
        assert_eq!(h.back(), Some(Section::Home));
    }

    #[test]
    fn trimming_keeps_the_current_step_reachable() {
        let mut h = NavHistory::new(Section::Home);
        for s in [
            Section::Videos,
            Section::Music,
            Section::Recent,
            Section::Pinned,
        ] {
            h.visit(s);
        }
        assert_eq!(h.len(), 5);
        h.back();
        h.back();
        assert_eq!(h.current(), Some(Section::Music));
        h.trim(3);
        assert_eq!(h.len(), 3, "the two oldest steps must go");
        assert_eq!(
            h.current(),
            Some(Section::Music),
            "trim must not move the user"
        );
        // forward() itself moves the user, so the expectation follows the move.
        assert_eq!(h.forward(), Some(Section::Recent));
        assert_eq!(h.current(), Some(Section::Recent));
        h.trim(0);
        assert_eq!(h.len(), 3, "a zero cap must not wipe the history");
        assert_eq!(h.current(), Some(Section::Recent));
    }

    #[test]
    fn section_indices_map_to_sections() {
        assert_eq!(Section::from_index(0), Section::Home);
        assert_eq!(Section::from_index(1), Section::Videos);
        assert_eq!(Section::from_index(3), Section::Network);
        assert_eq!(Section::from_index(7), Section::Folders);
        assert_eq!(Section::from_index(99), Section::Home);
    }

    #[test]
    fn stream_text_handles_urls_and_playlists() {
        let direct = stream_entries_from_text("  https://example.test/live.m3u8  ");
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].url, "https://example.test/live.m3u8");
        assert!(stream_entries_from_text("   ").is_empty());

        let dir = std::env::temp_dir().join(format!("vfm-m3u-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m3u = dir.join("list.m3u8");
        std::fs::write(
            &m3u,
            "#EXTM3U\n#EXTINF:-1,Channel A\nhttps://example.test/a.m3u8\n",
        )
        .unwrap();
        let parsed = stream_entries_from_text(m3u.to_string_lossy().as_ref());
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Channel A");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn queue_rows_reflect_items() {
        let mut q = Queue::default();
        q.enqueue(MediaItem::new("a.mkv"));
        q.enqueue(MediaItem::new("b.mkv"));
        let rows = queue_rows(&q);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "a");
        assert!(!rows[0].playing);
    }

    #[test]
    fn entry_to_media_item_preserves_metadata() {
        let mut e = LibraryEntry::new("ep.mkv").unwrap();
        e.title = "Episode 1".into();
        e.duration_ms = 42_000;
        let item = item_from_entry(&e);
        assert_eq!(item.title, "Episode 1");
        assert_eq!(item.duration_ms, 42_000);
        assert_eq!(item.path, e.path);
    }
}
