# Clean-checkout validation — 7 Dec 2026 (stranger's-clone test: CONDITIONAL PASS)

> **DELETION NOTICE (7 Dec ~01:5x):** this file, `clean-checkout-test.log`,
> `clean-checkout-clippy.log`, `clean-launch4.stderr.txt` and the built
> `target/release/VFM.exe` (29.6 MB, SHA256 AD0D7B40…) were DELETED from this
> working tree by an external process ~30 minutes after creation. This file is
> RECONSTRUCTED from the session transcript; `clean-checkout-test.log` is
> reconstructed from the captured named output (core-suite names + all result
> lines survived; per-test names of the app/wrapper/platform suites were result
> lines only and are reproduced as captured). **Commit immediately** so the
> evidence survives the deletions.

Clone: `git clone "D:\تجاربي\VLC MAINE 2 HY" D:\vfm-build\vfm-2hy-clean` →
HEAD `bf207b222258a3707fd4c54f6c1fb43dc8f34e36` (branch main), **0 dirty lines**,
526 files materialized. Own target: `D:\vfm-build\vfm-2hy-clean\target` (env
override; the repo's carried `.cargo/config.toml` target-dir NOT reused). No
junction. CARGO_INCREMENTAL=0. TMP/TEMP=D:\tmp. LIBVLC_PATH=vendor\libvlc.

## Gates (all -j 1, fresh target, full scope)

| Step | Exit |
|---|---|
| generate_strings / generate_theme / generate_icons `--check` | 0 / 0 / 0 |
| `cargo fmt --all -- --check` | 0 |
| `cargo clippy --release --workspace --all-targets -j 1 -- -D warnings` (fresh: 10m 52s) | 0 |
| `cargo test --release --workspace -j 1` | **0 — 340 passed / 0 failed / 0 ignored** |

## Test totals (reconstructed named output)

| Suite | Result |
|---|---|
| vfm-app | 108 passed / 0 failed / 0 ignored |
| vfm-core | 213 passed / 0 failed / 0 ignored — named survivors: `machine::tests::error_event_reports_message`, `opensubtitles::tests::malformed_search_payload_is_a_protocol_error`, `opensubtitles::tests::status_codes_map_to_actionable_errors`, `state::tests::status_line_reports_error`, `snapshot::tests::missing_scratch_file_is_reported_not_panicked`, `subtitle_sync::tests::corrupt_json_is_an_empty_memory_not_an_error`, `store::tests::a_failed_queue_save_keeps_the_previous_queue` |
| platform | 9 passed / 0 failed — named: `a_platform_error_names_the_call_and_its_code`, `missing_clipboard_is_not_an_error` |
| vlc-wrapper | 10 passed / 0 failed |
| **Total** | **340 passed / 0 failed / 0 ignored** |

## External deps placed into the clone (runtime is gitignored — same as CI's fetch step)

1. `vendor/sqlite/lib/sqlite3.dll` → `target/debug/deps` + `target/release/deps`
   (SHA256 4B59D3CD…; also beside the exe for runtime loading).
2. libVLC runtime: the clone's `vendor/libvlc` was **incomplete** (libvlc.dll
   WITHOUT libvlccore.dll — the local fetch was partial), so the complete
   **3.0.24** runtime was copied from MAINE `third_party/vlc-3.0.24/`
   (libvlc.dll 192,448 B + libvlccore.dll 3,019,712 B + plugins, 698 files).

## Build + launch (with the two fixes above)

- `cargo build --release -p vfm-app` → `target/release/VFM.exe` (29.6 MB,
  SHA256 AD0D7B40A7A5DF246342B96B070EBA849FC6FB8355B8583D4D478EC6D55C056E)
  — **this exe was subsequently deleted by the same external process.**
- Launch 1 (before the runtime fixes): exit 2 — CLI differs from MAINE
  (`--size` does not exist; usage `VFM.exe --sidebar <SIDEBAR> [MEDIA]...`).
- Launch 2-3 (runtime incomplete): exit 1 — "libVLC runtime not found"; the
  loader's `last_reason` reports the LAST candidate (Program Files), masking
  the real reason (libvlccore.dll missing in LIBVLC_PATH) — diagnosability
  note for 2HY (same class as MAINE's D-22).
- Launch 4 (complete 3.0.24 runtime + sqlite3.dll beside the exe):
  **ALIVE=True (PID 3348, ~59 MB WS) after 10 s; stderr clean.**
- **Shutdown triage (launch 5, dedicated):** the app creates MULTIPLE
  top-level windows with ARABIC titles — visible: `المكتبة` (library) +
  winit event target; hidden: `فيديو من أجلي` (player), `الإعدادات`,
  `مرحباً بك في VFM` (onboarding), `صورة داخل صورة` (PiP),
  `تخصيص عناصر التحكم` (customize), `فتح وسائط` (open media), and a
  **`MediaPlayer SMTC window` (SMTC live at runtime)**. .NET
  `Process.CloseMainWindow()` did NOT close it in 10 s (its MainWindowHandle
  resolution is ambiguous in a multi-window app). **PostMessage WM_CLOSE to
  the VISIBLE `المكتبة` window → clean exit, EXITCODE=0.** Classification:
  instrument/wrong-HWND — NOT an app defect.

## Resources

COMMIT_FREE before 4.67 / 28.5 GB → after 5.60 GB · D: free before 9.24 GB →
after 6.95 GB. No abort thresholds hit.

## Verdict

**CONDITIONAL PASS — a stranger's clone builds, tests (340/340) and launches**
CONDITION: the two gitignored externals (sqlite3.dll + complete libVLC
runtime) must be provisioned first, and the CLI is 2HY's own (`--sidebar`,
no `--size`). **RELEASE-BLOCKING gap registered as D-23**: the repo's
`vendor/libvlc` is incomplete (libvlc.dll without libvlccore.dll/plugins —
loose-files LGPL layout cannot be produced from it). See DEFECT_REGISTER.
