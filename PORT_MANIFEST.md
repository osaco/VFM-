# PORT_MANIFEST — what came from MAINE, and its proof

MAINE is frozen (`asset-freeze-2026-12-09`) and is read-only. Nothing enters this tree except
through a row here: one file, its source blob, what changed, and the test that proves it.

Rules:
- No `git merge`, no `cherry-pick`. Copy the file in, adapt it by hand, run `scripts/gate.ps1`.
- A row is only `PORTED` after the gate is green on the exact tree that contains it.
- If the unified tree already has an equivalent implementation, the row is `REJECTED (duplicate)`
  with the unified commit that covers it.

## Candidates from the WP-02/02a/03 rounds in MAINE (not yet ported)

| # | Source (MAINE) | What it is | Decision | Proof |
|---|---|---|---|---|
| 1 | `crates/core/src/library.rs` (`title_matches_query` + 2 tests) | Case-insensitive, whitespace-insensitive title match | CANDIDATE — compare with the panel filter already in `crates/app/src/main.rs` first; keep whichever is tested | needs a named test in the unified crate |
| 2 | `crates/app/src/main.rs` (`PanelRowCache`, `panel_rows_matching`) | Search filters a cached row snapshot instead of rescanning the folder per keystroke (G-06) | CANDIDATE — the unified dirty work has its own panel wiring; keep one | `--panel-search` capture run + no folder scan on keystroke |
| 3 | `scripts/capture-app.ps1` (`-PanelSection`, `-PanelSearch`) | Screenshot aid that pre-fills the panel so a filtered state can be captured | CANDIDATE — useful for the parity registry regardless | produces `docs/capture/*.png` with a filtered panel |
| 4 | `crates/app/ui/theme.slint` accent family (`#D37918`) | The Juxtopposed accent family | REJECTED (duplicate) — already in this tree via `design/tokens.md` + `tools/generate_theme.py` (commit `7452a1e`) | `generate_theme.py --check` |
| 5 | `crates/app/ui/main_window.slint` rail 50→230 | The rail width/inset tokens | REJECTED (duplicate) — already implemented in this tree's `player.slint`/`library.slint` | pixel probe on a fixed-size window |

## Already ported earlier (the historical rows)

The WP-01b round ported `video_gpu.rs` (staged under `tools/staging/gpu-wp01b/`), the scale layer,
and the Windows SDK bootstrap manifest. Those rows are recorded in the commit messages
`c8cd7ae`, `88d8cec`, `2229296`.
