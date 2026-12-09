//! WP-04: what each context menu offers, in one place.
//!
//! The windows render menus, this module decides their contents. Keeping the item lists here
//! (instead of inline in Slint) means a shortcut, an icon and a translated label always agree,
//! the library and the player can never drift apart, and the tests can assert that no menu
//! offers an action the app cannot perform.

use crate::i18n;
use slint::{Image, SharedString};
use vfm_core::library::LibraryEntry;
#[cfg(test)]
use vfm_core::library::MediaKind;
use vfm_core::Language;

/// Actions offered while a row is being dragged. They mirror the toolbar names, so the chip
/// says exactly what dropping will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget {
    Play,
    AddToQueue,
    Stream,
}

impl DropTarget {
    pub const ALL: [Self; 3] = [Self::Play, Self::AddToQueue, Self::Stream];

    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

/// Per-row actions in the player's queue panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueMenuItem {
    PlayNext,
    PlayNow,
    Remove,
}

impl QueueMenuItem {
    pub const ALL: [Self; 3] = [Self::PlayNext, Self::PlayNow, Self::Remove];

    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

/// Which menu a right-click belongs to (G-17: one shared list for every place was the defect),
/// so a window asks for the items of the *context* it was opened on.
///
/// The reference design also has playlist and folder menus; the browser has neither playlists
/// nor folder rows yet (WP-07), so no menu offers what the app cannot do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuContext {
    /// Right-click on the browser body: the actions the library offers as a whole.
    Browser,
    /// Right-click on a library row that has no file attached (a network stream).
    StreamRow,
    /// Right-click on a library row backed by a local media file.
    FileRow,
    /// Right-click on the playing surface: the player commands.
    Player,
}

/// Every menu a context can produce, in the order the UI expects them.
pub const BROWSER_ROW_KEYS: [&str; 5] = [
    "context.open-files",
    "library.add-folder",
    "library.add-stream",
    "action.settings",
    "customize.title",
];

/// A stream row cannot be pinned to the on-disk list, so it offers its own, shorter menu.
pub const STREAM_ROW_KEYS: [&str; 4] = [
    "action.play-now",
    "queue.add-to",
    "action.settings",
    "customize.title",
];

/// A local file row: what can be done with exactly this file.
pub const FILE_ROW_KEYS: [&str; 5] = [
    "action.play-now",
    "queue.add-to",
    "library.pin",
    "context.show-in-folder",
    "customize.title",
];

const BROWSER_ROW_ICONS: [&str; 5] = [
    "assets/icons/menu/browse.svg",
    "assets/icons/menu/add.svg",
    "assets/icons/menu/network.svg",
    "assets/icons/menu/settings.svg",
    "assets/icons/menu/equalizer.svg",
];

const STREAM_ROW_ICONS: [&str; 4] = [
    "assets/icons/menu/play.svg",
    "assets/icons/menu/queue.svg",
    "assets/icons/menu/settings.svg",
    "assets/icons/menu/equalizer.svg",
];

const FILE_ROW_ICONS: [&str; 5] = [
    "assets/icons/menu/play.svg",
    "assets/icons/menu/queue.svg",
    "assets/icons/menu/home.svg",
    "assets/icons/menu/browse.svg",
    "assets/icons/menu/equalizer.svg",
];

/// Shortcut badge shown on the right of a player menu row, empty when the row has none.
pub fn shortcut(key: &str, language: Language) -> String {
    match key {
        "shortcut.play" | "shortcut.stop" | "shortcut.previous" | "shortcut.next"
        | "shortcut.record" | "shortcut.hide-ui" | "shortcut.quit" => {
            i18n::translate(language, key).to_owned()
        }
        // Every other row uses the standard navigation key only; no badge is invented.
        _ => String::new(),
    }
}

/// Player menu rows, matching the reference right-click menu order: a command block, a
/// separator, the three level submenus, a separator and the settings/playlist/open/quit block.
pub const PLAYER_ROW_KEYS: [&str; 15] = [
    "action.play",
    "action.stop",
    "action.previous-item",
    "action.next-item",
    "action.snapshot",
    "menu.hide-ui",
    "settings.playback",
    "action.video",
    "action.audio",
    "action.subtitles",
    "action.more-settings",
    "action.playlist",
    "action.open-media",
    "customize.title",
    "menu.quit",
];

/// Shortcut translation keys, aligned one to one with [`PLAYER_ROW_KEYS`].
pub const PLAYER_ROW_SHORTCUT_KEYS: [&str; 15] = [
    "shortcut.play",
    "shortcut.stop",
    "shortcut.previous",
    "shortcut.next",
    "shortcut.record",
    "shortcut.hide-ui",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "shortcut.quit",
];

/// Icons of the player menu rows, in the same order.
pub const PLAYER_ROW_ICONS: [&str; 15] = [
    "assets/icons/menu/play.svg",
    "assets/icons/menu/stop.svg",
    "assets/icons/menu/previous.svg",
    "assets/icons/menu/next.svg",
    "assets/icons/menu/snapshot.svg",
    "assets/icons/menu/hide-ui.svg",
    "assets/icons/menu/playback.svg",
    "assets/icons/menu/video.svg",
    "assets/icons/menu/audio.svg",
    "assets/icons/menu/subtitles.svg",
    "assets/icons/menu/settings.svg",
    "assets/icons/menu/playlists.svg",
    "assets/icons/menu/browse.svg",
    "assets/icons/menu/settings.svg",
    "assets/icons/menu/close.svg",
];

/// Player menu labels, aligned one to one with [`PLAYER_ROW_KEYS`].
pub fn player_menu(language: Language) -> Vec<SharedString> {
    PLAYER_ROW_KEYS
        .iter()
        .map(|key| SharedString::from(i18n::translate(language, key)))
        .collect()
}

/// Shortcut badges, aligned one to one with [`PLAYER_ROW_KEYS`].
pub fn player_shortcuts(language: Language) -> Vec<SharedString> {
    PLAYER_ROW_SHORTCUT_KEYS
        .iter()
        .map(|key| SharedString::from(shortcut(key, language)))
        .collect()
}

/// Icons, aligned one to one with [`PLAYER_ROW_KEYS`].
pub fn player_icons() -> Vec<Image> {
    PLAYER_ROW_ICONS
        .iter()
        .map(|icon| icon_image(icon))
        .collect()
}

/// Why a drop onto the stream target was refused, or an empty string when it is allowed.
pub fn drop_rejection(entry: &LibraryEntry, language: Language) -> String {
    if entry.is_stream() {
        String::new()
    } else {
        i18n::translate(language, "drop.stream.only-streams").to_owned()
    }
}
/// Labels of the menu for `context`, aligned one to one with [`menu_icons`].
pub fn menu_labels(
    context: MenuContext,
    entry: Option<&LibraryEntry>,
    language: Language,
) -> Vec<SharedString> {
    menu_keys(context)
        .iter()
        .map(|key| match (*key, entry) {
            // Pinning is one action with two outcomes, so the row says which one it will do.
            ("library.pin", Some(entry)) if entry.pinned => {
                SharedString::from(i18n::translate(language, "library.unpin"))
            }
            (key, _) => SharedString::from(i18n::translate(language, key)),
        })
        .collect()
}

/// Icons of the menu for `context`, aligned one to one with [`menu_labels`].
pub fn menu_icons(context: MenuContext) -> Vec<Image> {
    let icons: &[&str] = match context {
        MenuContext::Browser => &BROWSER_ROW_ICONS,
        MenuContext::StreamRow => &STREAM_ROW_ICONS,
        MenuContext::FileRow => &FILE_ROW_ICONS,
        MenuContext::Player => &PLAYER_ROW_ICONS,
    };
    icons.iter().map(|icon| icon_image(icon)).collect()
}

/// Translation keys of the menu for `context`, in visual order. The contexts differ only here,
/// which is also what the tests pin down.
fn menu_keys(context: MenuContext) -> &'static [&'static str] {
    match context {
        MenuContext::Browser => &BROWSER_ROW_KEYS,
        MenuContext::StreamRow => &STREAM_ROW_KEYS,
        MenuContext::FileRow => &FILE_ROW_KEYS,
        MenuContext::Player => &PLAYER_ROW_KEYS,
    }
}
/// What a menu row does. One enum for every menu, so an index resolved for a context can
/// only reach the action that context displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    PlayNow,
    AddToQueue,
    TogglePin,
    ShowInFolder,
    OpenFiles,
    AddFolder,
    AddStream,
    Settings,
    Customize,
    PlayAll,
    Player(i32),
}

impl MenuAction {
    /// The action behind a translation key; `None` for keys no menu offers.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "action.play-now" => Some(Self::PlayNow),
            "queue.add-to" => Some(Self::AddToQueue),
            "library.pin" => Some(Self::TogglePin),
            "context.show-in-folder" => Some(Self::ShowInFolder),
            "context.open-files" => Some(Self::OpenFiles),
            "library.add-folder" => Some(Self::AddFolder),
            "library.add-stream" => Some(Self::AddStream),
            "action.settings" => Some(Self::Settings),
            "customize.title" => Some(Self::Customize),
            "library.play-all" => Some(Self::PlayAll),
            _ => None,
        }
    }
}

/// Which row menu a library entry needs.
pub fn row_context(entry: &LibraryEntry) -> MenuContext {
    if entry.is_stream() {
        MenuContext::StreamRow
    } else {
        MenuContext::FileRow
    }
}

/// The action of row `item` in the menu of `context`, checked against that menu's own key list.
pub fn menu_action(context: MenuContext, item: i32) -> Option<MenuAction> {
    let key = usize::try_from(item)
        .ok()
        .and_then(|item| menu_keys(context).get(item));
    let Some(key) = key else {
        log::warn!("item {item} is not on the {context:?} menu");
        return None;
    };
    let key = *key;
    // The player menu is its own list of commands; a key it shares with the library menus
    // ("Customize player") belongs to the player there.
    if context == MenuContext::Player {
        return PLAYER_ROW_KEYS
            .iter()
            .position(|row| *row == key)
            .map(|index| MenuAction::Player(index as i32));
    }
    MenuAction::from_key(key)
}

/// Bundled icon used by a menu row, from the crate's `assets/` directory - the same source the
/// screens use through `@image-url`.
fn icon_image(relative: &str) -> Image {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(|root| root.join(relative));
    match path.as_deref().map(Image::load_from_path) {
        Some(Ok(image)) => image,
        Some(Err(error)) => {
            log::warn!("menu icon {relative} is not readable: {error}");
            Image::default()
        }
        None => {
            log::warn!("menu icon {relative} has no workspace root");
            Image::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pinned: bool) -> LibraryEntry {
        let mut entry = LibraryEntry::new("C:/media/hero.mkv").unwrap();
        entry.title = "Hero".into();
        entry.pinned = pinned;
        entry
    }

    #[test]
    fn drop_targets_round_trip_by_index() {
        for (index, item) in DropTarget::ALL.iter().enumerate() {
            assert_eq!(DropTarget::from_index(index as i32), Some(*item));
        }
        assert_eq!(DropTarget::from_index(-2), None);
    }

    #[test]
    fn queue_items_round_trip_by_index() {
        for (index, item) in QueueMenuItem::ALL.iter().enumerate() {
            assert_eq!(QueueMenuItem::from_index(index as i32), Some(*item));
        }
    }

    #[test]
    fn stream_drop_only_refuses_local_files() {
        let local = entry(false);
        assert!(!drop_rejection(&local, Language::En).is_empty());
        // Stream rows carry a `stream:` address; its extensionless URL has no media suffix,
        // so the entry is built the way the network section builds it.
        let mut stream = LibraryEntry::new("hero.mkv").unwrap();
        stream.path = "stream:https://example.test/live".into();
        stream.kind = MediaKind::Stream;
        assert!(stream.is_stream());
        assert!(drop_rejection(&stream, Language::En).is_empty());
    }

    #[test]
    fn every_offered_icon_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crate lives below the workspace root")
            .to_path_buf();
        let mut icons: Vec<&str> = BROWSER_ROW_ICONS.to_vec();
        icons.extend(STREAM_ROW_ICONS);
        icons.extend(FILE_ROW_ICONS);
        icons.extend(PLAYER_ROW_ICONS);
        for icon in icons {
            assert!(root.join(icon).is_file(), "missing menu icon {icon}");
        }
    }

    #[test]
    fn contexts_offer_only_their_own_items() {
        let browser = menu_keys(MenuContext::Browser);
        let stream = menu_keys(MenuContext::StreamRow);
        let file = menu_keys(MenuContext::FileRow);
        let player = menu_keys(MenuContext::Player);
        // A local file is not added again from its own row, and a stream has no folder to show.
        assert!(!file.contains(&"context.open-files"));
        assert!(!file.contains(&"library.add-folder"));
        assert!(!stream.contains(&"context.show-in-folder"));
        assert!(!stream.contains(&"library.pin"));
        assert!(file.contains(&"context.show-in-folder"));
        // The player menu never offers library actions, and the browser never offers transport.
        for key in player {
            assert!(!key.starts_with("library."), "player menu offers {key}");
        }
        for key in browser {
            assert!(!key.starts_with("action.play"), "browser menu offers {key}");
        }
        assert_ne!(browser.len(), player.len());
    }

    #[test]
    fn every_context_menu_is_labelled_and_illustrated() {
        for entry in [entry(false), entry(true)] {
            for context in [
                MenuContext::Browser,
                MenuContext::StreamRow,
                MenuContext::FileRow,
                MenuContext::Player,
            ] {
                for language in [Language::En, Language::Ar] {
                    let labels = menu_labels(context, Some(&entry), language);
                    assert_eq!(labels.len(), menu_icons(context).len(), "{context:?}");
                    assert!(!labels.is_empty(), "{context:?} has no rows");
                    assert!(labels.iter().all(|label| !label.is_empty()), "{context:?}");
                }
            }
        }
    }

    #[test]
    fn pin_row_says_what_it_will_do() {
        let pinned = menu_labels(MenuContext::FileRow, Some(&entry(true)), Language::En);
        let unpinned = menu_labels(MenuContext::FileRow, Some(&entry(false)), Language::En);
        let index = FILE_ROW_KEYS
            .iter()
            .position(|key| *key == "library.pin")
            .unwrap();
        assert_ne!(pinned[index], unpinned[index]);
        assert_eq!(pinned[index].as_str(), "Unpin");
        assert_eq!(unpinned[index].as_str(), "Pin to top");
    }

    #[test]
    fn every_menu_row_resolves_to_an_action_of_its_own_menu() {
        for context in [
            MenuContext::Browser,
            MenuContext::StreamRow,
            MenuContext::FileRow,
            MenuContext::Player,
        ] {
            for (index, _key) in menu_keys(context).iter().enumerate() {
                let action = menu_action(context, index as i32);
                assert!(action.is_some(), "{context:?} row {index} does nothing");
                if context == MenuContext::Player {
                    assert!(matches!(action, Some(MenuAction::Player(_))), "{context:?}");
                } else {
                    assert!(
                        !matches!(action, Some(MenuAction::Player(_))),
                        "{context:?}"
                    );
                }
            }
            // One past the end is not a row and must not silently run the last action.
            assert_eq!(menu_action(context, menu_keys(context).len() as i32), None);
        }
    }

    #[test]
    fn stream_and_file_rows_get_different_menus() {
        let mut stream = LibraryEntry::new("live.mkv").unwrap();
        stream.path = "stream:https://example.test/live".into();
        stream.kind = MediaKind::Stream;
        assert_eq!(row_context(&stream), MenuContext::StreamRow);
        assert_eq!(row_context(&entry(false)), MenuContext::FileRow);
        let stream_labels = menu_labels(MenuContext::StreamRow, Some(&stream), Language::En);
        let file_labels = menu_labels(MenuContext::FileRow, Some(&entry(false)), Language::En);
        let pin = i18n::translate(Language::En, "library.pin");
        let has_pin = |labels: &[SharedString]| labels.iter().any(|label| label == pin);
        assert!(!has_pin(&stream_labels), "{stream_labels:?}");
        assert!(has_pin(&file_labels), "{file_labels:?}");
    }

    #[test]
    fn show_in_folder_is_a_file_row_action_only() {
        let action = menu_action(MenuContext::FileRow, 3);
        assert!(
            matches!(action, Some(MenuAction::ShowInFolder)),
            "{action:?}"
        );
        assert_eq!(
            menu_keys(MenuContext::Browser)
                .iter()
                .position(|k| *k == "context.show-in-folder"),
            None,
        );
    }

    #[test]
    fn menus_are_translated_in_both_languages() {
        for language in [Language::En, Language::Ar] {
            let english = i18n::translate(language, "action.settings");
            assert!(!english.is_empty());
            // Every row of every menu must be translated, in both languages.
            for context in [
                MenuContext::Browser,
                MenuContext::StreamRow,
                MenuContext::FileRow,
                MenuContext::Player,
            ] {
                let labels = menu_labels(context, Some(&entry(false)), language);
                assert!(
                    labels.iter().all(|label| !label.is_empty()),
                    "{context:?} has an untranslated row"
                );
            }
        }
        assert_ne!(
            i18n::translate(Language::En, "queue.add-to"),
            i18n::translate(Language::Ar, "queue.add-to"),
        );
    }
}
