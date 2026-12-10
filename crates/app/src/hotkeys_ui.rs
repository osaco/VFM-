//! Hotkey persistence and the rows the shortcut dialog renders.

use std::path::{Path, PathBuf};

use slint::SharedString;
use vfm_core::hotkeys::{find_conflicts, normalize_combo, Action, Category, HotkeyConfig};
use vfm_core::Language;

use crate::i18n::translate;
use crate::HotkeyRow;

/// File name inside the data directory.
pub const FILE_NAME: &str = "hotkeys.toml";
/// Where import/export land until the native file picker arrives.
pub const EXCHANGE_NAME: &str = "hotkeys-exchange.toml";

pub fn load(dir: &Path) -> HotkeyConfig {
    let path = dir.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => HotkeyConfig::from_toml(&text).unwrap_or_default(),
        Err(_) => HotkeyConfig::default(),
    }
}

pub fn save(dir: &Path, config: &HotkeyConfig) -> std::io::Result<()> {
    let path = dir.join(FILE_NAME);
    let text = config
        .to_toml()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(path, text)
}

pub fn export(dir: &Path, config: &HotkeyConfig) -> Result<PathBuf, String> {
    let path = dir.join(EXCHANGE_NAME);
    let text = config.to_toml().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn import(dir: &Path) -> Result<HotkeyConfig, String> {
    let path = dir.join(EXCHANGE_NAME);
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    HotkeyConfig::from_toml(&text).map_err(|e| e.to_string())
}

/// i18n key for an action label.
pub fn label_key(action: Action) -> &'static str {
    match action {
        Action::TogglePlay => "hotkey.toggle_play",
        Action::Play => "hotkey.play",
        Action::Pause => "hotkey.pause",
        Action::Stop => "hotkey.stop",
        Action::Next => "hotkey.next",
        Action::Previous => "hotkey.previous",
        Action::VolumeUp => "hotkey.volume_up",
        Action::VolumeDown => "hotkey.volume_down",
        Action::Mute => "hotkey.mute",
        Action::SeekForward => "hotkey.seek_forward",
        Action::SeekBackward => "hotkey.seek_backward",
        Action::Fullscreen => "hotkey.fullscreen",
        Action::PictureInPicture => "hotkey.picture_in_picture",
        Action::ToggleQueue => "hotkey.toggle_queue",
        Action::ToggleLibrary => "hotkey.toggle_library",
        Action::ToggleSettings => "hotkey.toggle_settings",
        Action::Subtitles => "hotkey.subtitles",
        Action::Audio => "hotkey.audio",
        Action::Video => "hotkey.video",
        Action::Bookmark => "hotkey.bookmark",
        Action::BookmarkNext => "hotkey.bookmark_next",
        Action::BookmarkPrevious => "hotkey.bookmark_previous",
        Action::ToggleSidebar => "hotkey.toggle_sidebar",
        Action::FrameStep => "hotkey.frame_step",
        Action::Snapshot => "hotkey.snapshot",
        Action::Repeat => "hotkey.repeat",
        Action::Shuffle => "hotkey.shuffle",
        Action::HideUi => "hotkey.hide_ui",
        Action::Quit => "hotkey.quit",
        Action::OpenFile => "hotkey.open_file",
        Action::OpenFolder => "hotkey.open_folder",
        Action::OpenNetwork => "hotkey.open_network",
        Action::Search => "hotkey.search",
        Action::Back => "hotkey.back",
        Action::Forward => "hotkey.forward",
        Action::AbLoop => "hotkey.ab_loop",
        Action::RateUp => "hotkey.rate_up",
        Action::RateDown => "hotkey.rate_down",
        Action::RateReset => "hotkey.rate_reset",
        Action::ZoomCycle => "hotkey.zoom_cycle",
        Action::SubtitleEarlier => "hotkey.subtitle_earlier",
        Action::SubtitleLater => "hotkey.subtitle_later",
        Action::AudioDelayEarlier => "hotkey.audio_delay_earlier",
        Action::AudioDelayLater => "hotkey.audio_delay_later",
        Action::ToggleSubtitles => "hotkey.toggle_subtitles",
        Action::AspectRatioCycle => "hotkey.aspect_cycle",
    }
}

/// Action ids are positions in [`Action::all`], which is what the Slint rows carry.
pub fn action_index(action: Action) -> i32 {
    Action::all()
        .iter()
        .position(|candidate| *candidate == action)
        .unwrap_or(0) as i32
}

pub fn action_at(index: i32) -> Option<Action> {
    Action::all().get(index.max(0) as usize).copied()
}

/// Rows for the shortcut dialog, grouped by category in [`Category::all`] order.
///
/// `query` filters on the action name or the key combo (case-insensitive). When it matches,
/// the group heading is only drawn on the first row of that group, so a filtered list still
/// reads as sections rather than one long column.
pub fn rows_filtered(config: &HotkeyConfig, language: Language, query: &str) -> Vec<HotkeyRow> {
    let conflicts = find_conflicts(&config.bindings);
    let needle = query.trim().to_lowercase();

    let mut out = Vec::new();
    for category in Category::all() {
        let matched: Vec<Action> = Action::all()
            .iter()
            .copied()
            .filter(|action| action.category() == *category)
            .filter(|action| {
                if needle.is_empty() {
                    return true;
                }
                let label = translate(language, label_key(*action)).to_lowercase();
                let combo = config
                    .bindings
                    .iter()
                    .find(|b| b.action == *action)
                    .map(|b| b.key.to_lowercase())
                    .unwrap_or_default();
                // MAINE's search matched the canonical (English) action name
                // regardless of the UI language; 2HY matched only the
                // translated label, so an English query went dead in an
                // Arabic UI. Restore the canonical match as a third field:
                // the current-language label stays searchable (D-17b: Arabic
                // searches in Arabic), and the canonical English name works
                // in any UI language. Asymmetry kept from MAINE: the other
                // language's translated label is not searched.
                let canonical = translate(Language::En, label_key(*action)).to_lowercase();
                label.contains(&needle) || combo.contains(&needle) || canonical.contains(&needle)
            })
            .collect();
        if matched.is_empty() {
            continue;
        }
        let heading = translate(language, category.i18n_key());
        for (position, action) in matched.iter().enumerate() {
            let combo = config
                .bindings
                .iter()
                .find(|b| b.action == *action)
                .map(|b| b.key.clone())
                .unwrap_or_default();
            let conflict = conflicts.iter().any(|c| {
                c.key == normalize_combo(&combo) && (c.first == *action || c.second == *action)
            });
            out.push(HotkeyRow {
                label: translate(language, label_key(*action)).into(),
                combo: combo.into(),
                action: action_index(*action),
                conflict,
                header: if position == 0 {
                    heading.into()
                } else {
                    "".into()
                },
            });
        }
    }
    out
}

/// Unfiltered rows, the shape every caller used before the dialog grew a search box.
pub fn rows(config: &HotkeyConfig, language: Language) -> Vec<HotkeyRow> {
    rows_filtered(config, language, "")
}

/// Turn a captured key event into the canonical combo string.
///
/// Windows reports Ctrl+letter as an ASCII control character (Ctrl+B arrives as `0x02`),
/// so the letter is recovered from the code before normalising.
///
/// Slint's Win32 backend does not name special keys the way other backends do: arrow
/// keys, F-keys and company arrive as private-use codepoints (U+F700..), Escape as
/// `0x1b`, Delete as `0x7f`. Those are mapped to the same canonical names the bindings
/// use (`ArrowUp`, `F5`, ...) so the remappable table keeps working on Windows.
///
/// The produced character also depends on the active keyboard layout: with an Arabic
/// layout the physical F key types `ب`, so a plain text match would never hit the "F"
/// binding. Single characters are therefore mapped back to their physical key (US layout
/// symbol) before normalising, keeping hotkeys layout-independent.
pub fn combo_from(text: &str, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        // Multi-character text is either a canonical named key ("F11",
        // "ArrowLeft" — how bindings and programmatic paths spell them) or
        // IME/ligature output such as Arabic lam-alef: ONE physical press
        // producing two characters. D-17b ligature guard: only the canonical
        // names may become a shortcut key, so a single key press can never
        // capture a ligature string as its binding.
        if named_key_text(text) {
            return Some(normalize_combo(&with_modifiers(text, ctrl, shift, alt)));
        }
        // A layout may type one physical press as two characters (Arabic B is lam-alef).
        // If the active layout says so, the combo names the key, never the text.
        if let Some(key) = ligature_key(text, shift) {
            return Some(normalize_combo(&with_modifiers(
                &key.to_string(),
                ctrl,
                shift,
                alt,
            )));
        }
        return None;
    }
    let code = first as u32;
    let key = if code < 0x20 || code == 0x7f {
        // Whitespace and Enter have to win over the Ctrl+letter range: the same codes
        // double as Ctrl+I / Ctrl+J / Ctrl+H / Ctrl+M, and the plain key is what a user
        // pressing Tab, Enter or Backspace meant.
        match code {
            0x09 => "Tab",
            0x0a | 0x0d => "Enter",
            0x08 => "Backspace",
            0x1b => "Escape",
            0x7f => "Delete",
            // Slint encodes modifier keys themselves in this range. Treating Ctrl as
            // Ctrl+Q (0x11) would quit the app merely because Control was pressed.
            0x10..=0x18 => return None,
            1..=26 => {
                let letter = (b'A' + (code as u8 - 1)) as char;
                return Some(normalize_combo(&with_modifiers(
                    &letter.to_string(),
                    ctrl,
                    shift,
                    alt,
                )));
            }
            _ => return None,
        }
        .to_string()
    } else if first == ' ' {
        "Space".to_string()
    } else if let Some(named) = named_key(code) {
        named.to_string()
    } else {
        physical_key(first).to_string()
    };
    Some(normalize_combo(&with_modifiers(&key, ctrl, shift, alt)))
}

/// The canonical multi-character key names a binding may spell out.
///
/// Multi-character event text that is NOT one of these is IME/ligature output
/// (D-17b): one physical key press produced several characters, and capturing
/// that string as a shortcut key would corrupt the binding.
fn named_key_text(text: &str) -> bool {
    matches!(
        text,
        "Tab"
            | "Enter"
            | "Backspace"
            | "Escape"
            | "Delete"
            | "Space"
            | "ArrowUp"
            | "ArrowDown"
            | "ArrowLeft"
            | "ArrowRight"
            | "Insert"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "F1"
            | "F2"
            | "F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "F8"
            | "F9"
            | "F10"
            | "F11"
            | "F12"
    )
}

/// Slint's private-use codepoints for keys that have no printable text.
/// Verified empirically against the Win32 backend this app ships with: arrows occupy
/// U+F700..F703, F1..F12 continue from F704, and the navigation cluster lives around
/// F727..F72D. Codes without a canonical name here stay untouched.
fn named_key(code: u32) -> Option<&'static str> {
    Some(match code {
        0xf700 => "ArrowUp",
        0xf701 => "ArrowDown",
        0xf702 => "ArrowLeft",
        0xf703 => "ArrowRight",
        0xf704..=0xf70f => {
            static F_KEYS: [&str; 12] = [
                "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
            ];
            return F_KEYS.get((code - 0xf704) as usize).copied();
        }
        0xf727 => "Insert",
        0xf729 => "Home",
        0xf72b => "End",
        0xf72c => "PageUp",
        0xf72d => "PageDown",
        _ => return None,
    })
}

/// Map the character a key press produced back to the physical key that produced it.
///
/// Already-canonical characters (ASCII letters and digits) pass through unchanged, so an
/// English layout is unaffected. Any other character goes through `VkKeyScanW`, which
/// answers "which virtual key types this?" for the current layout; the virtual key is
/// then rendered as its US-layout symbol, matching how bindings are stored.
///
/// Shift guard (D-17b): `VkKeyScanW` also reports the modifiers needed to type the
/// character, and that output is deliberately DISCARDED here — it is used only as a
/// filter that rejects keys needing more than plain Shift (AltGr and friends). The
/// Shift state in every combo comes exclusively from the keyboard event's modifier
/// flags that the callers pass in; it is never inferred from the character's casing,
/// from `VkKeyScanW`, or from any cached state.
fn physical_key(first: char) -> char {
    if first.is_ascii_alphanumeric() {
        return first;
    }
    let produced = match remap_via_layout(first) {
        Some(key) => key,
        None => return first,
    };
    // Reject characters that need more than plain Shift to type (AltGr and friends): the
    // event's modifiers are reported separately, and a remap here would misattribute them.
    if produced.vk == 0 || (produced.mods & !1) != 0 {
        return first;
    }
    us_symbol(produced.vk).unwrap_or(first)
}

/// The character a virtual key types on the US layout, which is how bindings are stored.
fn us_symbol(vk: u32) -> Option<char> {
    match vk {
        0x41..=0x5A | 0x30..=0x39 => Some(vk as u8 as char),
        0xBA => Some(';'),
        0xBB => Some('='),
        0xBC => Some(','),
        0xBD => Some('-'),
        0xBE => Some('.'),
        0xBF => Some('/'),
        0xC0 => Some('`'),
        0xDB => Some('['),
        0xDC => Some('\\'),
        0xDD => Some(']'),
        0xDE => Some('\''),
        _ => None,
    }
}

struct ScannedKey {
    vk: u32,
    mods: u8,
}

// The only unsafe in this crate: one pure Win32 query with no preconditions on its
// arguments, in the same spirit the crate-wide deny comment already allows for.
#[allow(unsafe_code)]
#[cfg(windows)]
fn remap_via_layout(first: char) -> Option<ScannedKey> {
    use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;
    // VkKeyScanW only takes UTF-16 code units; anything outside the BMP cannot be a
    // single-key type anyway.
    if (first as u32) > 0xFFFF {
        return None;
    }
    let scanned = unsafe { VkKeyScanW(first as u16) };
    if scanned == -1 {
        return None;
    }
    Some(ScannedKey {
        vk: ((scanned & 0xff) as u8) as u32,
        mods: (((scanned >> 8) & 0xff) as u8) & 0b111,
    })
}

#[cfg(not(windows))]
fn remap_via_layout(_first: char) -> Option<ScannedKey> {
    None
}

#[cfg(windows)]
thread_local! {
    /// Text that one physical press types as two characters -> that virtual key, per shift
    /// state, for the layout the thread had when the table was built (rebuilt on a switch).
    static LIGATURES: std::cell::RefCell<Option<LigatureTable>> =
        const { std::cell::RefCell::new(None) };
}

/// The two-character outputs of a layout, which `VkKeyScanW` cannot reverse.
#[cfg(windows)]
struct LigatureTable {
    hkl: usize,
    plain: std::collections::HashMap<String, u32>,
    shifted: std::collections::HashMap<String, u32>,
}

#[cfg(windows)]
impl LigatureTable {
    fn new(hkl: usize) -> Self {
        Self {
            hkl,
            plain: std::collections::HashMap::new(),
            shifted: std::collections::HashMap::new(),
        }
    }

    fn get(&self, text: &str, shift: bool) -> Option<u32> {
        let table = if shift { &self.shifted } else { &self.plain };
        // A shifted press may type what the unshifted row types, so fall back to it.
        table.get(text).or_else(|| self.plain.get(text)).copied()
    }
}

/// The physical key behind text that a layout types as several characters.
///
/// Windows' Arabic (Saudi) layout types `VK_B` as the lam-alef ligature (U+0644 U+0627):
/// one press, two characters. `combo_from` treats multi-character text as IME output and
/// discards it (D-17b), which left the `B` binding dead under that layout — measured, with
/// the pre-fix binary: pressing B did nothing. The difference is that the layout itself
/// says one physical key produced this exact string, so the combo names that key and never
/// the ligature text. `VkKeyScanW` cannot answer this: it resolves characters, not strings.
#[cfg(windows)]
#[allow(unsafe_code)]
fn ligature_key(text: &str, shift: bool) -> Option<char> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    // SAFETY: pure query for the keyboard layout of this thread.
    let hkl = unsafe { GetKeyboardLayout(0) };
    LIGATURES.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().map(|table| table.hkl) != Some(hkl.0 as usize) {
            *slot = Some(scan_ligatures(hkl));
        }
        slot.as_ref()?.get(text, shift).and_then(us_symbol)
    })
}

#[cfg(not(windows))]
fn ligature_key(_text: &str, _shift: bool) -> Option<char> {
    None
}

/// Record every two-character output of `hkl`, with and without Shift.
#[cfg(windows)]
#[allow(unsafe_code)]
fn scan_ligatures(hkl: windows::Win32::UI::Input::KeyboardAndMouse::HKL) -> LigatureTable {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyExW, ToUnicodeEx, MAPVK_VK_TO_VSC,
    };
    let mut table = LigatureTable::new(hkl.0 as usize);
    for shift in [false, true] {
        // Only the shift bit is set: this is the key state a shifted press reports.
        let mut state = [0u8; 256];
        if shift {
            state[0x10] = 0x80;
        }
        for vk in 0x08u16..=0xFE {
            // Modifier keys type nothing; the Windows keys are reserved.
            if (0x10..=0x18).contains(&vk) || (0x5B..=0x5D).contains(&vk) {
                continue;
            }
            // SAFETY: pure layout query; the key-state array is 256 bytes, the buffer is a
            // live array, and the HKL came from GetKeyboardLayout.
            let produced = unsafe {
                let scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(hkl));
                let mut buf = [0u16; 8];
                let len = ToUnicodeEx(vk as u32, scan, &state, &mut buf, 0, Some(hkl));
                if len == -1 {
                    // Dead key: ToUnicodeEx leaves the layout composing. Flush it with a
                    // space so the next key is not composed with this accent.
                    let mut flush = [0u16; 8];
                    ToUnicodeEx(0x20, 0, &state, &mut flush, 0, Some(hkl));
                }
                (len == 2).then(|| String::from_utf16_lossy(&buf[..2]))
            };
            if let Some(text) = produced {
                // Virtual keys are scanned in ascending order, so the lowest key wins.
                let table = if shift {
                    &mut table.shifted
                } else {
                    &mut table.plain
                };
                table.entry(text).or_insert(vk as u32);
            }
        }
    }
    table
}

fn with_modifiers(key: &str, ctrl: bool, shift: bool, alt: bool) -> String {
    let mut combo = String::new();
    if ctrl {
        combo.push_str("Ctrl+");
    }
    if alt {
        combo.push_str("Alt+");
    }
    if shift {
        combo.push_str("Shift+");
    }
    combo.push_str(key);
    combo
}

/// Apply a new combo, reporting why it was rejected.
pub fn assign(config: &mut HotkeyConfig, action: Action, combo: &str) -> Result<(), String> {
    let key = normalize_combo(combo);
    if key.is_empty() {
        return Err("empty".into());
    }
    if vfm_core::hotkeys::apply_binding(&mut config.bindings, action, &key) {
        Ok(())
    } else {
        Err("conflict".into())
    }
}

/// Human-readable status for the dialog.
pub fn status_text(language: Language, error: &str, combo: &str) -> SharedString {
    match error {
        "conflict" => format!(
            "{} — {}",
            translate(language, "settings.conflict"),
            translate(language, "settings.conflict-hint")
        ),
        "empty" => translate(language, "settings.shortcuts-empty").to_string(),
        _ => combo.to_string(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfm_core::hotkeys::Binding;

    #[test]
    fn rows_are_grouped_and_each_group_isheaded_once() {
        let rows = rows(&HotkeyConfig::default(), en());
        // Every action appears exactly once.
        assert_eq!(rows.len(), Action::all().len());
        // The first row of each group carries a heading; nothing else does.
        let headings: Vec<&str> = rows
            .iter()
            .filter(|r| !r.header.is_empty())
            .map(|r| r.header.as_str())
            .collect();
        assert_eq!(
            headings.len(),
            Category::all().len(),
            "one heading per group"
        );
        assert_eq!(headings[0], "Playback");
        // Rows of the same group are contiguous.
        let mut seen: Vec<String> = Vec::new();
        for row in &rows {
            let cat = action_at(row.action).unwrap().category();
            let name = format!("{cat:?}");
            if !seen.contains(&name) {
                assert!(
                    seen.iter().all(|s| s != &name),
                    "{name} must not reappear after another group"
                );
                seen.push(name);
            }
        }
    }

    #[test]
    fn the_search_matches_labels_and_combos() {
        let config = HotkeyConfig::default();
        let by_label = rows_filtered(&config, en(), "bookmark");
        assert!(!by_label.is_empty());
        assert!(by_label
            .iter()
            .all(|r| r.label.to_lowercase().contains("bookmark")));

        // Searching a combo finds the action bound to it, and its group still gets a heading.
        let by_combo = rows_filtered(&config, en(), "ctrl+o");
        assert_eq!(by_combo.len(), 1);
        assert_eq!(by_combo[0].action, action_index(Action::OpenFile));
        assert!(!by_combo[0].header.is_empty());

        // Case and surrounding spaces do not matter.
        assert_eq!(
            rows_filtered(&config, en(), "  FULLSCREEN ").len(),
            rows_filtered(&config, en(), "fullscreen").len()
        );
        assert!(rows_filtered(&config, en(), "nothing-matches-this").is_empty());
        assert_eq!(rows_filtered(&config, en(), "").len(), Action::all().len());
    }

    #[test]
    fn the_canonical_english_name_matches_in_any_ui_language() {
        let config = HotkeyConfig::default();
        // MAINE's semantic: the canonical (English) action name stays
        // searchable regardless of the UI language. In the Arabic UI an
        // English query must still find the bookmark action.
        let ar = rows_filtered(&config, Language::Ar, "bookmark");
        assert!(ar
            .iter()
            .any(|r| r.action == action_index(Action::Bookmark)));
        // And the Arabic label still matches in the Arabic UI (D-17b: Arabic
        // searches in Arabic) — the full translated label finds its action.
        let ar_label = translate(Language::Ar, label_key(Action::Bookmark)).to_lowercase();
        assert!(!ar_label.is_empty());
        assert!(rows_filtered(&config, Language::Ar, &ar_label)
            .iter()
            .any(|r| r.action == action_index(Action::Bookmark)));
    }

    fn en() -> Language {
        Language::En
    }

    #[test]
    fn rows_cover_every_action() {
        let config = HotkeyConfig::default();
        let rows = rows(&config, en());
        assert_eq!(rows.len(), Action::all().len());
        assert!(rows.iter().all(|r| !r.label.is_empty()));
        // Only the Play/Pause aliases ship unbound; everything else has a combo.
        let unbound: Vec<&str> = rows
            .iter()
            .filter(|r| r.combo.is_empty())
            .map(|r| r.label.as_str())
            .collect();
        assert_eq!(unbound, vec!["Play", "Pause"]);
        assert!(rows.iter().all(|r| !r.conflict));
    }

    #[test]
    fn conflicts_are_flagged_on_both_rows() {
        let mut config = HotkeyConfig::default();
        config.bindings.push(Binding::new(Action::Play, "Space")); // Space is TogglePlay
        let rows = rows(&config, en());
        let flagged: Vec<i32> = rows
            .iter()
            .filter(|r| r.conflict)
            .map(|r| r.action)
            .collect();
        assert!(flagged.contains(&action_index(Action::Play)));
        assert!(flagged.contains(&action_index(Action::TogglePlay)));
    }

    #[test]
    fn action_index_round_trips() {
        for action in Action::all() {
            assert_eq!(action_at(action_index(*action)), Some(*action));
        }
        assert_eq!(action_at(-5), Some(Action::TogglePlay));
        assert_eq!(action_at(999), None);
    }

    #[test]
    fn capture_builds_canonical_combos() {
        assert_eq!(combo_from("b", true, false, false).unwrap(), "Ctrl+B");
        // Ctrl+B arrives as STX on Windows.
        assert_eq!(combo_from("\u{2}", true, false, false).unwrap(), "Ctrl+B");
        assert_eq!(combo_from("F11", false, false, false).unwrap(), "F11");
        assert_eq!(
            combo_from("ArrowLeft", false, false, true).unwrap(),
            "Alt+ArrowLeft"
        );
        assert_eq!(combo_from(" ", false, false, false).unwrap(), "Space");
        assert_eq!(combo_from("x", false, true, false).unwrap(), "Shift+X");
        assert_eq!(combo_from("\u{7f}", false, false, false).unwrap(), "Delete");
    }

    #[test]
    fn ligature_output_is_never_a_shortcut_key() {
        // D-17b ligature guard: one physical press producing two characters (Arabic
        // lam-alef and friends) must never capture that string as the binding — with or
        // without modifiers. Two outcomes are legal: discarded when no key of the active
        // layout types it, or resolved to the single physical key that did.
        const LIGATURE: &str = "لا";
        for (ctrl, shift, alt) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
        ] {
            if let Some(combo) = combo_from(LIGATURE, ctrl, shift, alt) {
                assert!(
                    combo.ends_with('B'),
                    "lam-alef resolved to {combo:?}; the Arabic layout types it with B"
                );
            }
        }
        // The canonical named keys still travel the multi-char path.
        assert_eq!(combo_from("F11", false, false, false).unwrap(), "F11");
        assert_eq!(
            combo_from("ArrowLeft", false, false, true).unwrap(),
            "Alt+ArrowLeft"
        );
    }

    #[test]
    fn shift_comes_from_the_event_never_from_inference() {
        // The event reports Shift and the produced character is lowercase:
        // the combo carries Shift (the event decides).
        assert_eq!(combo_from("b", false, true, false).unwrap(), "Shift+B");
        // The produced character is uppercase but the event says Shift is
        // released (CapsLock, an IME): NO Shift is inferred from the casing.
        assert_eq!(combo_from("B", false, false, false).unwrap(), "B");
        // Pressed then released: a pure function keeps no cached modifier
        // state between calls, so the same text maps strictly by the flags.
        assert_eq!(combo_from("b", false, false, false).unwrap(), "B");
        assert_eq!(combo_from("b", false, true, false).unwrap(), "Shift+B");
        assert_eq!(combo_from("b", false, false, false).unwrap(), "B");
        // Shortcuts that intentionally require Shift keep working: the event
        // Shift lands in the combo with a non-letter key too.
        assert_eq!(combo_from(";", false, true, false).unwrap(), "Shift+;");
    }

    #[test]
    fn win32_special_keys_map_to_binding_names() {
        // Slint's Win32 backend reports special keys as private-use codepoints and
        // control codes; combo_from has to canonicalise them to the binding names.
        assert_eq!(
            combo_from("\u{f700}", false, false, false).unwrap(),
            "ArrowUp"
        );
        assert_eq!(
            combo_from("\u{f701}", false, false, false).unwrap(),
            "ArrowDown"
        );
        assert_eq!(
            combo_from("\u{f702}", false, false, false).unwrap(),
            "ArrowLeft"
        );
        assert_eq!(
            combo_from("\u{f703}", false, false, false).unwrap(),
            "ArrowRight"
        );
        assert_eq!(combo_from("\u{f708}", false, false, false).unwrap(), "F5");
        assert_eq!(
            combo_from("\u{f727}", false, false, false).unwrap(),
            "Insert"
        );
        assert_eq!(combo_from("\u{f729}", false, false, false).unwrap(), "Home");
        assert_eq!(combo_from("\u{f72b}", false, false, false).unwrap(), "End");
        assert_eq!(
            combo_from("\u{f72c}", false, false, false).unwrap(),
            "PageUp"
        );
        assert_eq!(
            combo_from("\u{f72d}", false, false, false).unwrap(),
            "PageDown"
        );
    }

    #[test]
    fn modifier_keys_are_not_shortcuts() {
        for code in 0x10..=0x18 {
            let text = char::from_u32(code).unwrap().to_string();
            assert_eq!(combo_from(&text, true, true, true), None);
        }
    }

    #[test]
    fn control_codes_beat_the_ctrl_letter_range() {
        // Tab/Enter/Backspace/Escape collide with Ctrl+I/J/H/[ in the 1..=26 range;
        // the plain key must win, matching what a user pressing those keys meant.
        assert_eq!(combo_from("\t", false, false, false).unwrap(), "Tab");
        assert_eq!(combo_from("\n", false, false, false).unwrap(), "Enter");
        assert_eq!(combo_from("\r", false, false, false).unwrap(), "Enter");
        assert_eq!(
            combo_from("\u{8}", false, false, false).unwrap(),
            "Backspace"
        );
        assert_eq!(combo_from("\u{1b}", false, false, false).unwrap(), "Escape");
        // Ctrl+B still resolves through its control code (with Ctrl reported held).
        assert_eq!(combo_from("\u{2}", true, false, false).unwrap(), "Ctrl+B");
        // Ctrl+letter code that no other meaning claims keeps working.
        assert_eq!(combo_from("\u{1}", true, false, false).unwrap(), "Ctrl+A");
    }

    #[test]
    fn assign_reports_conflicts_and_empty() {
        let mut config = HotkeyConfig::default();
        assert!(assign(&mut config, Action::Play, "Space").is_err());
        assert!(assign(&mut config, Action::Play, "   ").is_err());
        assert!(assign(&mut config, Action::Play, "Ctrl+Alt+P").is_ok());
        let stored = config
            .bindings
            .iter()
            .find(|b| b.action == Action::Play)
            .unwrap();
        assert_eq!(stored.key, "Ctrl+Alt+P");
    }

    #[test]
    fn save_load_and_exchange_round_trip() {
        let dir = std::env::temp_dir().join(format!("vfm-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut config = HotkeyConfig::default();
        assign(&mut config, Action::Play, "Ctrl+Alt+P").unwrap();
        save(&dir, &config).unwrap();

        let back = load(&dir);
        assert_eq!(back, config);

        let path = export(&dir, &config).unwrap();
        assert!(path.is_file());
        let imported = import(&dir).unwrap();
        assert_eq!(imported, config);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_file_yields_defaults() {
        let dir = std::env::temp_dir().join(format!("vfm-keys-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir), HotkeyConfig::default());
        assert!(import(&dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// F4: every character binding must survive a non-Latin keyboard layout.
    ///
    /// The test does not hand-pick characters. For each default binding whose key is a single
    /// character, it asks the US layout for that character's virtual key, asks the Arabic
    /// layout what that same physical key really types (`ToUnicodeEx`, the call winit uses to
    /// fill `event.text`), and requires `combo_from` to map the result back to the binding.
    ///
    /// Measured on this host: `VkKeyScanW` reverses the Arabic letters correctly while the
    /// layout is activated, so only the one key that types a ligature (`B` -> lam-alef) used
    /// to be lost. The test pins both facts: 37 character bindings, zero dead.
    #[cfg(windows)]
    #[test]
    #[allow(unsafe_code)]
    fn every_character_binding_survives_the_arabic_layout() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            ActivateKeyboardLayout, LoadKeyboardLayoutW, MapVirtualKeyExW, ToUnicodeEx,
            VkKeyScanExW, ACTIVATE_KEYBOARD_LAYOUT_FLAGS, KLF_ACTIVATE, MAPVK_VK_TO_VSC,
        };

        // SAFETY: registering/activating a keyboard layout is a pure process-local call.
        let Ok(arabic) =
            (unsafe { LoadKeyboardLayoutW(windows::core::w!("00000401"), KLF_ACTIVATE) })
        else {
            eprintln!("skipped: the Arabic (Saudi) layout is not installed");
            return;
        };
        // SAFETY: same, for the reference layout used to find each key's virtual key.
        let Ok(us) = (unsafe { LoadKeyboardLayoutW(windows::core::w!("00000409"), KLF_ACTIVATE) })
        else {
            eprintln!("skipped: the US layout is not installed");
            return;
        };
        // SAFETY: switches the input layout of this test thread only; restored below.
        let previous =
            match unsafe { ActivateKeyboardLayout(arabic, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) } {
                Ok(previous) => previous,
                Err(error) => {
                    eprintln!("skipped: could not activate the Arabic layout: {error}");
                    return;
                }
            };

        let mut checked = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for binding in vfm_core::hotkeys::default_bindings() {
            let mut parts: Vec<&str> = binding.key.split('+').collect();
            let base = parts.pop().unwrap_or_default();
            let (ctrl, shift, alt) = (
                parts.contains(&"Ctrl"),
                parts.contains(&"Shift"),
                parts.contains(&"Alt"),
            );
            let text = if base == "Space" {
                " ".to_string()
            } else {
                let mut chars = base.chars();
                let Some(ch) = chars.next() else { continue };
                if chars.next().is_some() {
                    // A named key (ArrowUp, F11, Enter, ...): not a character binding.
                    continue;
                }
                // SAFETY: pure layout queries with a live buffer and valid HKLs.
                let scanned = unsafe { VkKeyScanExW(ch as u16, us) };
                assert_ne!(scanned, -1, "the US layout has no key for {ch:?}");
                let vk = (scanned & 0xff) as u16;
                // SAFETY: pure layout queries; the key-state array is 256 zero bytes, the
                // output buffer is live, and both HKLs came from LoadKeyboardLayoutW.
                let produced = unsafe {
                    let scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(arabic));
                    let state = [0u8; 256];
                    let mut buf = [0u16; 4];
                    let len = ToUnicodeEx(vk as u32, scan, &state, &mut buf, 0, Some(arabic));
                    // One press may type a ligature: Arabic B is lam-alef, two characters.
                    assert!(
                        (1..=2).contains(&len),
                        "the Arabic layout typed {len} chars for VK {vk:#04x}"
                    );
                    String::from_utf16(&buf[..len as usize]).expect("valid UTF-16")
                };
                produced
            };

            let expected = normalize_combo(&binding.key);
            let got = combo_from(&text, ctrl, shift, alt);
            if got.as_deref() != Some(expected.as_str()) {
                failures.push(format!(
                    "{:?} is typed as {text:?} and resolved to {got:?}, expected {expected:?}",
                    binding.key
                ));
            }
            checked += 1;
        }

        // SAFETY: pure layout query with a live buffer and a valid HKL.
        let ligature = unsafe {
            let scan = MapVirtualKeyExW(0x42, MAPVK_VK_TO_VSC, Some(arabic));
            let state = [0u8; 256];
            let mut buf = [0u16; 8];
            let len = ToUnicodeEx(0x42, scan, &state, &mut buf, 0, Some(arabic));
            (len == 2).then(|| String::from_utf16_lossy(&buf[..2]))
        };
        // Only assert what this host's layout actually does: when B is a ligature, the binding
        // must still be B and never the two characters.
        if let Some(text) = ligature {
            assert_eq!(
                combo_from(&text, false, false, false).as_deref(),
                Some("B"),
                "the Arabic layout types B as {text:?}"
            );
        }

        // SAFETY: restores the layout this test thread had before it started.
        if let Err(error) =
            unsafe { ActivateKeyboardLayout(previous, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) }
        {
            eprintln!("could not restore the previous keyboard layout: {error}");
        }

        // 37 of the 44 default bindings are single characters (20 unmodified, 17 with
        // modifiers); the other 7 are named keys. The floor fails if bindings disappear.
        assert!(
            checked >= 37,
            "only {checked} character bindings were exercised"
        );
        assert!(
            failures.is_empty(),
            "{} character binding(s) dead under an Arabic layout:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
