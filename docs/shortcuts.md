# Keyboard shortcuts — VFM

Runtime source of truth: `crates/core/src/hotkeys.rs` (`default_bindings()`), surfaced in the
app by the Hotkeys dialog (Settings → Controls, or `--hotkeys`). The `Action` enum declares 42
variants; 40 ship with a default binding, and `Play` / `Pause` ship unbound because `Space`
already covers both. Users can rebind every action; the table below is only the shipped
default. Rebinding detects conflicts against `find_conflicts()` before accepting a combo.

Key names here use glyphs (`→`, `Ctrl+\`); the source spells them `ArrowRight` and `Ctrl+\\`
because those strings are canonicalised by `normalize_combo()`.

Notes that differ from other players (deliberate, to avoid double-binding a key):

- `G` / `H` are subtitle sync, not seek. Seeks are the arrow keys.
- `Ctrl+P` is picture-in-picture, not playlist. The queue is `Q`.
- `Ctrl+I` is Settings, not media information.
- `Ctrl+D` is Open folder, not duplicate.
- `B` is A-B loop, not subtitle cycle.
- `K` is shuffle (because `S` is already Stop).
- `E` steps a frame; `F` is fullscreen.
- Fullscreen is `F`, not `F11` (F11 is unbound).

## Playback

| Action | Default |
|---|---|
| Play / Pause | `Space` |
| Stop | `S` |
| Previous item | `P` |
| Next item | `N` |
| Play | *(unbound)* |
| Pause | *(unbound)* |

## Seek and rate

| Action | Default |
|---|---|
| Seek forward | `→` |
| Seek back | `←` |
| Faster playback | `]` |
| Slower playback | `[` |
| Normal playback speed | `=` |
| Next frame | `E` |
| A-B loop | `B` |
| Cycle zoom | `Z` |

## Volume

| Action | Default |
|---|---|
| Volume up | `↑` |
| Volume down | `↓` |
| Mute | `M` |

## Video and window

| Action | Default |
|---|---|
| Fullscreen | `F` |
| Picture in picture | `Ctrl+P` |
| Hide interface | `Ctrl+\` |
| Show sidebar | `Ctrl+E` |
| Quit | `Ctrl+Q` |

## Tracks

| Action | Default |
|---|---|
| Subtitles | `V` |
| Audio tracks | `A` |
| Video tracks | `W` |
| Subtitle earlier | `G` |
| Subtitle later | `H` |

## Queue, library, navigation

| Action | Default |
|---|---|
| Show queue | `Q` |
| Show library | `Ctrl+L` |
| Settings | `Ctrl+I` |
| Search library | `Ctrl+F` |
| Go back | `Alt+←` |
| Go forward | `Alt+→` |
| Cycle repeat | `Ctrl+R` |
| Toggle shuffle | `K` |

## Bookmarks

| Action | Default |
|---|---|
| Add bookmark | `Ctrl+B` |
| Previous bookmark | `Ctrl+,` |
| Next bookmark | `Ctrl+.` |

## Files

| Action | Default |
|---|---|
| Open file | `Ctrl+O` |
| Open folder | `Ctrl+D` |
| Open network stream | `Ctrl+N` |
| Take snapshot | `R` |

## Verification

`cargo test -p vfm-core hotkeys::` covers combo normalisation and conflict detection. To confirm
every action is dispatched, the router in `crates/app/src/main.rs` matches on `vfm_core::Action`;
all 42 declared variants appear there, several inside `A | B =>` or-patterns.
