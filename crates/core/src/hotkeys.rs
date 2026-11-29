//! Hotkey map with canonical key combos, conflict detection and TOML import/export.
//! Pure logic — no UI and no OS key-event translation (the shell maps physical keys to
//! the canonical strings defined here).

use serde::{Deserialize, Serialize};

/// Groups used by the shortcut dialog so 46 actions read as a list of sections instead of
/// one long column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Playback,
    Seeking,
    Audio,
    Subtitles,
    Video,
    Interface,
    Bookmarks,
    Files,
}

impl Category {
    pub fn all() -> &'static [Category] {
        &[
            Self::Playback,
            Self::Seeking,
            Self::Audio,
            Self::Subtitles,
            Self::Video,
            Self::Interface,
            Self::Bookmarks,
            Self::Files,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Playback => "Playback",
            Self::Seeking => "Seeking & speed",
            Self::Audio => "Audio",
            Self::Subtitles => "Subtitles",
            Self::Video => "Video & window",
            Self::Interface => "Interface",
            Self::Bookmarks => "Bookmarks",
            Self::Files => "Files & library",
        }
    }

    /// i18n key for the heading, so the dialog localises with everything else.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Playback => "hotkey.cat.playback",
            Self::Seeking => "hotkey.cat.seeking",
            Self::Audio => "hotkey.cat.audio",
            Self::Subtitles => "hotkey.cat.subtitles",
            Self::Video => "hotkey.cat.video",
            Self::Interface => "hotkey.cat.interface",
            Self::Bookmarks => "hotkey.cat.bookmarks",
            Self::Files => "hotkey.cat.files",
        }
    }
}

/// Actions a hotkey can trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    TogglePlay,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
    SeekForward,
    SeekBackward,
    Fullscreen,
    PictureInPicture,
    ToggleQueue,
    ToggleLibrary,
    ToggleSettings,
    Subtitles,
    Audio,
    Video,
    Bookmark,
    BookmarkNext,
    BookmarkPrevious,
    ToggleSidebar,
    FrameStep,
    Snapshot,
    Repeat,
    Shuffle,
    HideUi,
    Quit,
    OpenFile,
    OpenFolder,
    OpenNetwork,
    Search,
    Back,
    Forward,
    AbLoop,
    RateUp,
    RateDown,
    RateReset,
    ZoomCycle,
    /// Shift subtitle cues 100 ms earlier (G).
    SubtitleEarlier,
    /// Shift subtitle cues 100 ms later (H).
    SubtitleLater,
    /// Shift audio 50 ms earlier, the sibling of the subtitle sync keys.
    AudioDelayEarlier,
    /// Shift audio 50 ms later.
    AudioDelayLater,
    /// Turn the subtitle track off and back on again.
    ToggleSubtitles,
    /// Step through the aspect ratios the sidebar offers.
    AspectRatioCycle,
}

impl Action {
    pub fn all() -> &'static [Action] {
        &[
            Self::TogglePlay,
            Self::Play,
            Self::Pause,
            Self::Stop,
            Self::Next,
            Self::Previous,
            Self::VolumeUp,
            Self::VolumeDown,
            Self::Mute,
            Self::SeekForward,
            Self::SeekBackward,
            Self::Fullscreen,
            Self::PictureInPicture,
            Self::ToggleQueue,
            Self::ToggleLibrary,
            Self::ToggleSettings,
            Self::Subtitles,
            Self::Audio,
            Self::Video,
            Self::Bookmark,
            Self::BookmarkNext,
            Self::BookmarkPrevious,
            Self::ToggleSidebar,
            Self::FrameStep,
            Self::Snapshot,
            Self::Repeat,
            Self::Shuffle,
            Self::HideUi,
            Self::Quit,
            Self::OpenFile,
            Self::OpenFolder,
            Self::OpenNetwork,
            Self::Search,
            Self::Back,
            Self::Forward,
            Self::AbLoop,
            Self::RateUp,
            Self::RateDown,
            Self::RateReset,
            Self::ZoomCycle,
            Self::SubtitleEarlier,
            Self::SubtitleLater,
            Self::AudioDelayEarlier,
            Self::AudioDelayLater,
            Self::ToggleSubtitles,
            Self::AspectRatioCycle,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TogglePlay => "Play / Pause",
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Stop => "Stop",
            Self::Next => "Next item",
            Self::Previous => "Previous item",
            Self::VolumeUp => "Volume up",
            Self::VolumeDown => "Volume down",
            Self::Mute => "Mute",
            Self::SeekForward => "Seek forward",
            Self::SeekBackward => "Seek back",
            Self::Fullscreen => "Fullscreen",
            Self::PictureInPicture => "Picture in picture",
            Self::ToggleQueue => "Show queue",
            Self::ToggleLibrary => "Show library",
            Self::ToggleSettings => "Settings",
            Self::Subtitles => "Subtitles",
            Self::Audio => "Audio tracks",
            Self::Video => "Video tracks",
            Self::Bookmark => "Add bookmark",
            Self::BookmarkNext => "Next bookmark",
            Self::BookmarkPrevious => "Previous bookmark",
            Self::ToggleSidebar => "Show sidebar",
            Self::FrameStep => "Next frame",
            Self::Snapshot => "Take snapshot",
            Self::Repeat => "Cycle repeat",
            Self::Shuffle => "Toggle shuffle",
            Self::HideUi => "Hide interface",
            Self::Quit => "Quit",
            Self::OpenFile => "Open file",
            Self::OpenFolder => "Open folder",
            Self::OpenNetwork => "Open network stream",
            Self::Search => "Search library",
            Self::Back => "Go back",
            Self::Forward => "Go forward",
            Self::AbLoop => "A-B loop",
            Self::RateUp => "Faster playback",
            Self::RateDown => "Slower playback",
            Self::RateReset => "Normal playback speed",
            Self::ZoomCycle => "Cycle zoom",
            Self::SubtitleEarlier => "Subtitle earlier",
            Self::SubtitleLater => "Subtitle later",
            Self::AudioDelayEarlier => "Audio earlier",
            Self::AudioDelayLater => "Audio later",
            Self::ToggleSubtitles => "Subtitles on / off",
            Self::AspectRatioCycle => "Cycle aspect ratio",
        }
    }

    /// Which group the shortcut dialog files this action under.
    pub fn category(self) -> Category {
        match self {
            Self::TogglePlay
            | Self::Play
            | Self::Pause
            | Self::Stop
            | Self::Next
            | Self::Previous
            | Self::Repeat
            | Self::Shuffle
            | Self::AbLoop => Category::Playback,
            Self::SeekForward
            | Self::SeekBackward
            | Self::FrameStep
            | Self::RateUp
            | Self::RateDown
            | Self::RateReset => Category::Seeking,
            Self::VolumeUp
            | Self::VolumeDown
            | Self::Mute
            | Self::Audio
            | Self::AudioDelayEarlier
            | Self::AudioDelayLater => Category::Audio,
            Self::Subtitles
            | Self::SubtitleEarlier
            | Self::SubtitleLater
            | Self::ToggleSubtitles => Category::Subtitles,
            Self::Fullscreen
            | Self::PictureInPicture
            | Self::Video
            | Self::Snapshot
            | Self::ZoomCycle
            | Self::AspectRatioCycle => Category::Video,
            Self::ToggleQueue
            | Self::ToggleLibrary
            | Self::ToggleSettings
            | Self::ToggleSidebar
            | Self::HideUi
            | Self::Quit
            | Self::Back
            | Self::Forward => Category::Interface,
            Self::Bookmark | Self::BookmarkNext | Self::BookmarkPrevious => Category::Bookmarks,
            Self::OpenFile | Self::OpenFolder | Self::OpenNetwork | Self::Search => Category::Files,
        }
    }

    /// Whether holding the key should keep firing the action.
    ///
    /// Only actions that *step* a value are repeatable. Everything else is a toggle or a
    /// one-shot side effect, and OS key repeat would run it many times a second: holding
    /// `Space` would flicker play/pause, holding `R` would fill the disk with snapshots,
    /// holding `B` would keep rewriting the A-B loop and holding `Ctrl+B` would bury the
    /// bookmark list in duplicates of the same second.
    pub fn allows_auto_repeat(self) -> bool {
        matches!(
            self,
            Self::VolumeUp
                | Self::VolumeDown
                | Self::SeekForward
                | Self::SeekBackward
                | Self::RateUp
                | Self::RateDown
                | Self::SubtitleEarlier
                | Self::SubtitleLater
                | Self::AudioDelayEarlier
                | Self::AudioDelayLater
                | Self::FrameStep
                | Self::BookmarkNext
                | Self::BookmarkPrevious
        )
    }
}

/// A single action-to-key binding. `key` is a canonical combo e.g. "Ctrl+Shift+F".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub action: Action,
    pub key: String,
}

impl Binding {
    pub fn new(action: Action, key: impl Into<String>) -> Self {
        Self {
            action,
            key: key.into(),
        }
    }
}

/// Normalise a user-supplied combo into the canonical display form.
/// Modifiers are ordered Ctrl, Alt, Shift; the main key is last.
pub fn normalize_combo(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // A literal '+' key: "Ctrl++" / "+" / "Shift++".
    if trimmed.ends_with("++") {
        let head = &trimmed[..trimmed.len() - 1];
        let parts = normalize_parts(head);
        let mut out = parts;
        out.push("+".to_string());
        return out.join("+");
    }
    if trimmed == "+" {
        return "+".to_string();
    }

    normalize_parts(trimmed).join("+")
}

fn normalize_parts(input: &str) -> Vec<String> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut main: Option<String> = None;

    for raw in input.split(|c: char| c == '+' || c.is_whitespace()) {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" | "cmd" | "command" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            " " | "space" | "spacebar" => set_main(&mut main, "Space"),
            "esc" | "escape" => set_main(&mut main, "Escape"),
            "enter" | "return" => set_main(&mut main, "Enter"),
            "del" | "delete" => set_main(&mut main, "Delete"),
            "pgup" | "pageup" => set_main(&mut main, "PageUp"),
            "pgdn" | "pagedown" => set_main(&mut main, "PageDown"),
            "arrowleft" | "left" => set_main(&mut main, "ArrowLeft"),
            "arrowright" | "right" => set_main(&mut main, "ArrowRight"),
            "arrowup" | "up" => set_main(&mut main, "ArrowUp"),
            "arrowdown" | "down" => set_main(&mut main, "ArrowDown"),
            _ => {
                let canonical =
                    if lower.len() == 1 && lower.chars().all(|c| c.is_ascii_alphabetic()) {
                        lower.to_ascii_uppercase()
                    } else if lower.starts_with('f')
                        && lower.len() > 1
                        && lower[1..].chars().all(|c| c.is_ascii_digit())
                    {
                        format!("F{}", &lower[1..])
                    } else {
                        let mut chars = part.chars();
                        match chars.next() {
                            Some(c) => c.to_ascii_uppercase().to_string() + chars.as_str(),
                            None => part.to_string(),
                        }
                    };
                set_main(&mut main, &canonical);
            }
        }
    }

    let mut out = Vec::new();
    if ctrl {
        out.push("Ctrl".to_string());
    }
    if alt {
        out.push("Alt".to_string());
    }
    if shift {
        out.push("Shift".to_string());
    }
    if let Some(key) = main {
        out.push(key);
    }
    out
}

fn set_main(slot: &mut Option<String>, value: &str) {
    if slot.is_none() {
        *slot = Some(value.to_string());
    }
}

/// Two actions bound to the same canonical combo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub key: String,
    pub first: Action,
    pub second: Action,
}

pub fn find_conflicts(bindings: &[Binding]) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    for (i, a) in bindings.iter().enumerate() {
        let key = normalize_combo(&a.key);
        if key.is_empty() {
            continue;
        }
        for b in bindings.iter().skip(i + 1) {
            if normalize_combo(&b.key) == key {
                conflicts.push(Conflict {
                    key: key.clone(),
                    first: a.action,
                    second: b.action,
                });
                break;
            }
        }
    }
    conflicts.sort_by(|a, b| a.key.cmp(&b.key));
    conflicts
}

pub fn default_bindings() -> Vec<Binding> {
    vec![
        Binding::new(Action::TogglePlay, "Space"),
        Binding::new(Action::Stop, "S"),
        Binding::new(Action::Previous, "P"),
        Binding::new(Action::Next, "N"),
        Binding::new(Action::VolumeUp, "ArrowUp"),
        Binding::new(Action::VolumeDown, "ArrowDown"),
        Binding::new(Action::Mute, "M"),
        Binding::new(Action::SeekForward, "ArrowRight"),
        Binding::new(Action::SeekBackward, "ArrowLeft"),
        Binding::new(Action::Fullscreen, "F"),
        Binding::new(Action::PictureInPicture, "Ctrl+P"),
        Binding::new(Action::ToggleQueue, "Q"),
        Binding::new(Action::ToggleLibrary, "Ctrl+L"),
        Binding::new(Action::ToggleSidebar, "Ctrl+E"),
        Binding::new(Action::ToggleSettings, "Ctrl+I"),
        Binding::new(Action::Subtitles, "V"),
        Binding::new(Action::Audio, "A"),
        Binding::new(Action::Video, "W"),
        Binding::new(Action::Bookmark, "Ctrl+B"),
        Binding::new(Action::BookmarkPrevious, "Ctrl+,"),
        Binding::new(Action::BookmarkNext, "Ctrl+."),
        Binding::new(Action::FrameStep, "E"),
        Binding::new(Action::Snapshot, "R"),
        Binding::new(Action::Repeat, "Ctrl+R"),
        // G/H are the documented subtitle-sync keys; shuffle moves to K so no key is bound twice.
        Binding::new(Action::SubtitleEarlier, "G"),
        Binding::new(Action::SubtitleLater, "H"),
        // Audio sync sits next to subtitle sync; Alt keeps it clear of the seek arrows.
        Binding::new(Action::AudioDelayEarlier, "Alt+J"),
        Binding::new(Action::AudioDelayLater, "Alt+K"),
        Binding::new(Action::ToggleSubtitles, "Ctrl+Shift+V"),
        Binding::new(Action::AspectRatioCycle, "Ctrl+Shift+Z"),
        Binding::new(Action::Shuffle, "K"),
        Binding::new(Action::HideUi, "Ctrl+\\"),
        Binding::new(Action::Quit, "Ctrl+Q"),
        Binding::new(Action::OpenFile, "Ctrl+O"),
        Binding::new(Action::OpenFolder, "Ctrl+D"),
        Binding::new(Action::OpenNetwork, "Ctrl+N"),
        Binding::new(Action::Search, "Ctrl+F"),
        Binding::new(Action::Back, "Alt+Left"),
        Binding::new(Action::Forward, "Alt+Right"),
        Binding::new(Action::AbLoop, "B"),
        Binding::new(Action::RateUp, "]"),
        Binding::new(Action::RateDown, "["),
        Binding::new(Action::RateReset, "="),
        Binding::new(Action::ZoomCycle, "Z"),
    ]
}

/// Bumped when the shipped defaults change, so a stored file is re-stamped.
pub const KEYS_VERSION: u32 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub version: u32,
    pub bindings: Vec<Binding>,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            version: KEYS_VERSION,
            bindings: default_bindings(),
        }
    }
}

impl HotkeyConfig {
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    pub fn from_toml(s: &str) -> Result<Self, toml::de::Error> {
        let mut parsed: Self = toml::from_str(s)?;
        // Stamp the current version: unknown actions are dropped by serde and actions this
        // build gained fall back to their default binding.
        parsed.version = KEYS_VERSION;
        Ok(parsed)
    }
}

/// Assign `key` to `action`, clearing that action's previous combo. Returns false (leaving
/// `bindings` untouched) when the combo already belongs to a different action.
pub fn apply_binding(bindings: &mut Vec<Binding>, action: Action, key: &str) -> bool {
    let key = normalize_combo(key);
    if key.is_empty() {
        return false;
    }
    if bindings
        .iter()
        .any(|b| b.action != action && normalize_combo(&b.key) == key)
    {
        return false;
    }
    if let Some(binding) = bindings.iter_mut().find(|b| b.action == action) {
        binding.key = key;
    } else {
        bindings.push(Binding::new(action, key));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_orders_modifiers_and_aliases() {
        assert_eq!(normalize_combo("shift+ctrl+a"), "Ctrl+Shift+A");
        assert_eq!(normalize_combo("control option f11"), "Ctrl+Alt+F11");
        assert_eq!(normalize_combo("cmd+shift+space"), "Ctrl+Shift+Space");
        assert_eq!(normalize_combo("esc"), "Escape");
        assert_eq!(normalize_combo("return"), "Enter");
        assert_eq!(normalize_combo("arrowleft"), "ArrowLeft");
        assert_eq!(normalize_combo("del"), "Delete");
    }

    #[test]
    fn normalize_single_letters_digits_and_plus() {
        assert_eq!(normalize_combo("b"), "B");
        assert_eq!(normalize_combo("7"), "7");
        assert_eq!(normalize_combo("ctrl++"), "Ctrl++");
        assert_eq!(normalize_combo("+"), "+");
        assert_eq!(normalize_combo(""), "");
    }

    #[test]
    fn find_conflicts_detects_duplicates() {
        let bindings = vec![
            Binding::new(Action::Play, "Ctrl+S"),
            Binding::new(Action::Stop, "ctrl+shift+s"),
            Binding::new(Action::Snapshot, "CTRL+S"),
            Binding::new(Action::Quit, "Ctrl+Q"),
        ];
        let c = find_conflicts(&bindings);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "Ctrl+S");
        assert_eq!(c[0].first, Action::Play);
        assert_eq!(c[0].second, Action::Snapshot);
    }

    #[test]
    fn defaults_have_no_conflicts() {
        assert!(find_conflicts(&default_bindings()).is_empty());
        assert!(default_bindings().len() >= 20);
    }

    #[test]
    fn toml_round_trip_and_version_upgrade() {
        let config = HotkeyConfig::default();
        let text = config.to_toml().unwrap();
        assert_eq!(HotkeyConfig::from_toml(&text).unwrap(), config);
        let future = text.replace("version = 1", "version = 99");
        assert_eq!(
            HotkeyConfig::from_toml(&future).unwrap().version,
            KEYS_VERSION
        );
    }

    #[test]
    fn apply_binding_respects_conflicts() {
        let mut bindings = default_bindings();
        // Ctrl+Q is bound to Quit by default; assigning it to another action must fail.
        assert!(!apply_binding(&mut bindings, Action::TogglePlay, "Ctrl+Q"));
        assert!(apply_binding(
            &mut bindings,
            Action::TogglePlay,
            "Ctrl+Alt+T"
        ));
        assert_eq!(
            bindings
                .iter()
                .find(|b| b.action == Action::TogglePlay)
                .unwrap()
                .key,
            "Ctrl+Alt+T"
        );
        assert!(!apply_binding(&mut bindings, Action::Stop, "ctrl+alt+t"));
        assert!(!apply_binding(&mut bindings, Action::Stop, "   "));
    }

    #[test]
    fn subtitle_sync_keys_are_bound_without_conflicts() {
        let bindings = default_bindings();
        let key = |action| {
            bindings
                .iter()
                .find(|b| b.action == action)
                .map(|b| b.key.as_str())
        };
        assert_eq!(key(Action::SubtitleEarlier), Some("G"));
        assert_eq!(key(Action::SubtitleLater), Some("H"));
        assert_eq!(key(Action::Shuffle), Some("K"));
        assert!(find_conflicts(&bindings).is_empty());
    }

    #[test]
    fn only_stepping_actions_repeat() {
        // Toggles and one-shots must fire once per physical press.
        for a in [
            Action::TogglePlay,
            Action::Stop,
            Action::Fullscreen,
            Action::PictureInPicture,
            Action::Snapshot,
            Action::Bookmark,
            Action::AbLoop,
            Action::HideUi,
            Action::Quit,
            Action::OpenFile,
            Action::ZoomCycle,
            Action::Mute,
        ] {
            assert!(!a.allows_auto_repeat(), "{a:?} must not auto-repeat");
        }
        for a in [
            Action::VolumeUp,
            Action::VolumeDown,
            Action::SeekForward,
            Action::SeekBackward,
            Action::RateUp,
            Action::RateDown,
            Action::SubtitleEarlier,
            Action::SubtitleLater,
            Action::FrameStep,
        ] {
            assert!(a.allows_auto_repeat(), "{a:?} should auto-repeat");
        }
        // Every declared action is deliberately in one camp or the other.
        assert_eq!(Action::all().len(), 46);
    }

    #[test]
    fn every_action_has_a_label() {
        assert_eq!(Action::all().len(), 46);
        for action in Action::all() {
            assert!(!action.label().is_empty());
        }
    }

    #[test]
    fn every_action_is_filed_in_a_category() {
        // A new action that nobody grouped would silently disappear from the dialog, which
        // sorts by category.
        for action in Action::all() {
            let cat = action.category();
            assert!(
                Category::all().contains(&cat),
                "{action:?} has an unknown category"
            );
            assert!(!cat.label().is_empty());
            assert!(cat.i18n_key().starts_with("hotkey.cat."));
        }
        // Each group must be reachable, otherwise the dialog renders an empty heading.
        for cat in Category::all() {
            assert!(
                Action::all().iter().any(|a| a.category() == *cat),
                "{cat:?} has no actions"
            );
        }
    }

    #[test]
    fn the_sync_and_track_actions_are_bound_and_unique() {
        let bindings = default_bindings();
        let key = |action| {
            bindings
                .iter()
                .find(|b| b.action == action)
                .map(|b| b.key.as_str())
        };
        assert_eq!(key(Action::AudioDelayEarlier), Some("Alt+J"));
        assert_eq!(key(Action::AudioDelayLater), Some("Alt+K"));
        assert_eq!(key(Action::ToggleSubtitles), Some("Ctrl+Shift+V"));
        assert_eq!(key(Action::AspectRatioCycle), Some("Ctrl+Shift+Z"));
        // Every action except the two redundant ones has a default binding.
        let unbound: Vec<Action> = Action::all()
            .iter()
            .copied()
            .filter(|a| key(*a).unwrap_or_default().is_empty())
            .collect();
        assert_eq!(unbound, vec![Action::Play, Action::Pause]);
        assert!(find_conflicts(&bindings).is_empty());
    }
}
