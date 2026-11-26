//! Pure classification of a drag & drop payload into one testable action plan.
//!
//! The shell gives us a bag of paths plus (optionally) dropped text. Every decision — what to
//! play, what to pair, what to refuse, and what the drag overlay should say — is made here so
//! the UI and the tests run exactly the same rules. No OS and no libVLC calls live in this file.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use crate::library::MediaKind;
use crate::open_media::{classify, Target};
use crate::subtitles::SubtitleFormat;

/// Extensions that carry subtitle cues. `sub` is included because Windows subtitle files often
/// use it even though VFM's own renderer handles SRT/VTT/ASS/SSA.
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "vtt", "ass", "ssa", "sub"];
/// Playlist formats VFM expands into a queue when dropped.
pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8", "pls"];

/// What a single dropped item is. This is a *classification*, not an action: several kinds can
/// arrive in one drop and [`plan_drop`] decides what to do with the combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropKind {
    Media,
    Subtitle,
    Playlist,
    Folder,
    /// Dropped text that looks like a network location.
    Link,
    Unsupported,
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Classify one path without touching the file system beyond `is_dir`.
pub fn classify_path(path: &Path) -> DropKind {
    if path.is_dir() {
        return DropKind::Folder;
    }
    let ext = extension(path);
    if SUBTITLE_EXTENSIONS.contains(&ext.as_str()) || SubtitleFormat::from_path(path).is_some() {
        return DropKind::Subtitle;
    }
    if PLAYLIST_EXTENSIONS.contains(&ext.as_str()) {
        return DropKind::Playlist;
    }
    if MediaKind::from_path(path).is_some() {
        return DropKind::Media;
    }
    DropKind::Unsupported
}

/// The single decision a drop produces. The i18n key behind each variant is [`DropAction::hint_key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropAction {
    /// Play the first item; the rest go to the queue in natural order.
    Play,
    /// Attach to the media that is already playing.
    AddSubtitle,
    /// No media yet: keep the subtitle and apply it to the next thing that opens.
    AddSubtitleLater,
    /// Expand the playlist into queued streams and play the first one.
    LoadPlaylist,
    /// Open the dropped link as a network stream.
    OpenLink,
    /// Refuse the drop with a clear message; never blank the current picture.
    Unsupported,
}

impl Default for DropAction {
    /// An empty drop must never be mistaken for "play something".
    fn default() -> Self {
        Self::Unsupported
    }
}

impl DropAction {
    /// Key in `i18n::KEYS` used by the translucent drag overlay.
    pub fn hint_key(self) -> &'static str {
        match self {
            Self::Play => "drop.play",
            Self::AddSubtitle | Self::AddSubtitleLater => "drop.subtitle",
            Self::LoadPlaylist => "drop.playlist",
            Self::OpenLink => "drop.stream",
            Self::Unsupported => "drop.unsupported",
        }
    }
}

/// Everything one drop produced, already separated by kind so the shell never has to re-classify.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropPlan {
    pub action: DropAction,
    pub media: Vec<PathBuf>,
    pub subtitles: Vec<PathBuf>,
    pub playlists: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub links: Vec<String>,
    pub unsupported: Vec<PathBuf>,
}

impl DropPlan {
    pub fn is_empty(&self) -> bool {
        self.media.is_empty()
            && self.subtitles.is_empty()
            && self.playlists.is_empty()
            && self.folders.is_empty()
            && self.links.is_empty()
            && self.unsupported.is_empty()
    }
}

/// Compare two strings the way a human expects a file list to sort: `ep2` comes before `ep10`.
/// Digit runs compare as numbers (including leading zeros); everything else compares
/// case-insensitively, with the original bytes as a stable tie-breaker.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ac = a.chars().collect::<Vec<_>>();
    let bc = b.chars().collect::<Vec<_>>();
    let (mut i, mut j) = (0usize, 0usize);
    while i < ac.len() && j < bc.len() {
        if ac[i].is_ascii_digit() && bc[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < ac.len() && ac[i].is_ascii_digit() {
                i += 1;
            }
            while j < bc.len() && bc[j].is_ascii_digit() {
                j += 1;
            }
            let da = ac[si..i].iter().collect::<String>();
            let db = bc[sj..j].iter().collect::<String>();
            let ta = da.trim_start_matches('0');
            let tb = db.trim_start_matches('0');
            let cmp = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
            if cmp != Ordering::Equal {
                return cmp;
            }
            // Same value: fewer leading zeros first.
            let cmp = (da.len() - ta.len()).cmp(&(db.len() - tb.len()));
            if cmp != Ordering::Equal {
                return cmp;
            }
        } else {
            let ca = ac[i].to_ascii_lowercase();
            let cb = bc[j].to_ascii_lowercase();
            let cmp = ca.cmp(&cb).then_with(|| ac[i].cmp(&bc[j]));
            if cmp != Ordering::Equal {
                return cmp;
            }
            i += 1;
            j += 1;
        }
    }
    ac.len().cmp(&bc.len())
}

/// Sort paths the way Explorer sorts episodes: numeric runs stay in numeric order.
pub fn sort_natural(paths: &mut [PathBuf]) {
    paths.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        natural_cmp(&an, &bn)
    });
}

/// Turn a bag of dropped paths and optional text into one plan.
///
/// `has_playing_media` only changes the subtitle outcome: with media on screen the subtitle is
/// attached immediately; without it the subtitle is kept for the next video instead of being
/// thrown away. Priority when several kinds arrive together is media/folders, playlist, link,
/// subtitle, unsupported. A video and a subtitle dropped together are paired by the caller
/// using the two separate lists.
pub fn plan_drop(paths: &[PathBuf], text: Option<&str>, has_playing_media: bool) -> DropPlan {
    let mut plan = DropPlan::default();
    for path in paths {
        match classify_path(path) {
            DropKind::Media => plan.media.push(path.clone()),
            DropKind::Subtitle => plan.subtitles.push(path.clone()),
            DropKind::Playlist => plan.playlists.push(path.clone()),
            DropKind::Folder => plan.folders.push(path.clone()),
            DropKind::Unsupported => plan.unsupported.push(path.clone()),
            DropKind::Link => {
                // A path is never a link; this arm exists so the enum stays exhaustive.
                plan.unsupported.push(path.clone());
            }
        }
    }
    if let Some(text) = text {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            match classify(trimmed) {
                Some(Target::Location(url)) => plan.links.push(url),
                Some(Target::File(path)) if path.exists() => match classify_path(&path) {
                    DropKind::Media => plan.media.push(path),
                    DropKind::Subtitle => plan.subtitles.push(path),
                    DropKind::Playlist => plan.playlists.push(path),
                    DropKind::Folder => plan.folders.push(path),
                    DropKind::Link | DropKind::Unsupported => plan.unsupported.push(path),
                },
                _ => {}
            }
        }
    }
    sort_natural(&mut plan.media);
    sort_natural(&mut plan.subtitles);
    sort_natural(&mut plan.playlists);
    sort_natural(&mut plan.folders);

    plan.action = if !plan.folders.is_empty() || !plan.media.is_empty() {
        DropAction::Play
    } else if !plan.playlists.is_empty() {
        DropAction::LoadPlaylist
    } else if !plan.links.is_empty() {
        DropAction::OpenLink
    } else if !plan.subtitles.is_empty() {
        if has_playing_media {
            DropAction::AddSubtitle
        } else {
            DropAction::AddSubtitleLater
        }
    } else {
        DropAction::Unsupported
    };
    plan
}

/// Text for the translucent overlay while the drag is still in progress.
/// More than one media file means "add to queue" rather than "play" — that is what will happen.
pub fn overlay_hint(
    paths: &[PathBuf],
    text: Option<&str>,
    has_playing_media: bool,
) -> &'static str {
    let plan = plan_drop(paths, text, has_playing_media);
    if plan.action == DropAction::Play && plan.media.len() + plan.folders.len() > 1 {
        "drop.queue"
    } else {
        plan.action.hint_key()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::VIDEO_EXTENSIONS;

    fn p(name: &str) -> PathBuf {
        PathBuf::from(name)
    }

    #[test]
    fn classifies_every_drop_kind() {
        assert_eq!(classify_path(Path::new("movie.mkv")), DropKind::Media);
        assert_eq!(classify_path(Path::new("song.mp3")), DropKind::Media);
        assert_eq!(classify_path(Path::new("Movie.SRT")), DropKind::Subtitle);
        assert_eq!(classify_path(Path::new("Movie.sub")), DropKind::Subtitle);
        assert_eq!(classify_path(Path::new("list.m3u8")), DropKind::Playlist);
        assert_eq!(classify_path(Path::new("list.pls")), DropKind::Playlist);
        assert_eq!(classify_path(Path::new("notes.txt")), DropKind::Unsupported);
        let dir = std::env::temp_dir().join(format!("vfm-drop-kind-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok();
        assert_eq!(classify_path(&dir), DropKind::Folder);
        std::fs::remove_dir(&dir).ok();
    }

    #[test]
    fn natural_order_puts_episode_2_before_episode_10() {
        let mut files = vec![
            p("Show/S01E10.mkv"),
            p("Show/S01E02.mkv"),
            p("Show/S01E1.mkv"),
            p("Show/S01E9.mkv"),
        ];
        sort_natural(&mut files);
        let names = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec!["S01E1.mkv", "S01E02.mkv", "S01E9.mkv", "S01E10.mkv"]
        );
    }

    #[test]
    fn a_single_video_plays_immediately() {
        let plan = plan_drop(&[p("movie.mkv")], None, true);
        assert_eq!(plan.action, DropAction::Play);
        assert_eq!(plan.media, vec![p("movie.mkv")]);
        assert_eq!(overlay_hint(&[p("movie.mkv")], None, true), "drop.play");
    }

    #[test]
    fn several_videos_queue_in_natural_order() {
        let paths = [p("E10.mkv"), p("E2.mkv")];
        let plan = plan_drop(&paths, None, true);
        assert_eq!(plan.media, vec![p("E2.mkv"), p("E10.mkv")]);
        assert_eq!(overlay_hint(&paths, None, true), "drop.queue");
    }

    #[test]
    fn video_and_subtitle_are_kept_separate_for_pairing() {
        let plan = plan_drop(&[p("movie.ar.srt"), p("movie.mkv")], None, true);
        assert_eq!(plan.action, DropAction::Play);
        assert_eq!(plan.media, vec![p("movie.mkv")]);
        assert_eq!(plan.subtitles, vec![p("movie.ar.srt")]);
    }

    #[test]
    fn a_subtitle_attaches_now_only_when_media_is_playing() {
        let paths = [p("movie.srt")];
        assert_eq!(
            plan_drop(&paths, None, true).action,
            DropAction::AddSubtitle
        );
        assert_eq!(
            plan_drop(&paths, None, false).action,
            DropAction::AddSubtitleLater
        );
        assert_eq!(overlay_hint(&paths, None, false), "drop.subtitle");
    }

    #[test]
    fn playlist_and_link_get_their_own_actions() {
        assert_eq!(
            plan_drop(&[p("channels.m3u")], None, false).action,
            DropAction::LoadPlaylist
        );
        let plan = plan_drop(&[], Some("https://example.test/live.m3u8"), false);
        assert_eq!(plan.action, DropAction::OpenLink);
        assert_eq!(plan.links, vec!["https://example.test/live.m3u8"]);
        assert_eq!(
            overlay_hint(&[], Some("https://example.test/live.m3u8"), false),
            "drop.stream"
        );
    }

    #[test]
    fn unsupported_input_is_reported_without_touching_playback() {
        let plan = plan_drop(&[p("notes.txt")], None, false);
        assert_eq!(plan.action, DropAction::Unsupported);
        assert_eq!(plan.unsupported, vec![p("notes.txt")]);
        assert_eq!(plan.media.len(), 0);
        assert_eq!(
            overlay_hint(&[p("notes.txt")], None, false),
            "drop.unsupported"
        );
    }

    #[test]
    fn empty_drop_is_unsupported() {
        let plan = plan_drop(&[], None, false);
        assert!(plan.is_empty());
        assert_eq!(plan.action, DropAction::Unsupported);
    }

    #[test]
    fn every_action_has_a_stable_overlay_key() {
        for action in [
            DropAction::Play,
            DropAction::AddSubtitle,
            DropAction::AddSubtitleLater,
            DropAction::LoadPlaylist,
            DropAction::OpenLink,
            DropAction::Unsupported,
        ] {
            assert!(action.hint_key().starts_with("drop."));
        }
    }

    #[test]
    fn video_extensions_still_match_after_the_new_classifier() {
        // Guard against the classifier and the library list drifting apart.
        for ext in VIDEO_EXTENSIONS {
            assert_eq!(
                classify_path(Path::new(&format!("v.{ext}"))),
                DropKind::Media
            );
        }
    }
}
