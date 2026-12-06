# Phase 2B-1 baseline captures

These are the pre-edit EN/AR LibraryWindow captures used for the Phase 2B-1 comparison. They were captured from the VFM 2 HY checkout at baseline `a77e80ab98fdfcb37802f36a0018e8a6323e1e08`, before any Phase 2B source edits, using the debug binary `D:/vfm-build/vfm-2hy/debug/VFM.exe`.

| File | SHA-256 | Dimensions |
|---|---|---|
| `baseline-en.png` | `d2f7ae5cfb560ae4e4a5391d100ba5a6544eac59cafdc5d2373abfc84a290433` | 1600×900 |
| `baseline-ar.png` | `6f99b6f8f5668974b3d296356d5cf1b241ec2f8ffde102a54920cc5db0f69bef` | 1600×900 |

Capture provenance:

- The frozen fixture is `/d/vfm-tmp/p2b/fixture`; its `library.sqlite` SHA-256 is `89a2318c76452be80e1d743f163f3dd96623b2b05604aa06985c6b5501238362`.
- Harness: `/d/vfm-tmp/p2b/cap.py`, derived from `/d/vfm-tmp/libcap.py`. It launches with `--no-single-instance --data-dir <capture-dir> --library`, sets the requested language, waits for `event-loop-start`, pins the window to 1600×900 at (40,40), moves the cursor to (1918,1078), then captures via `PrintWindow(PW_RENDERFULLCONTENT)` with `PrintWindow(0)` fallback and top-down 32-bit `GetDIBits`.
- Baseline EN process PID was 26312; AR PID was 24656. A repeated EN capture was byte-identical to the recorded EN baseline.
- The original files were copied from `/d/vfm-tmp/p2b/`; the hashes above were rechecked after copying.

## Current-tree comparison and runtime evidence

The current captures use the same 1600×900 position, frozen fixture, debug executable path, cursor placement, and capture method as the baseline. The production debug binary was rebuilt from the Phase 2B-1 working tree after the Rust/Slint edits: `D:/vfm-build/vfm-2hy/debug/VFM.exe`, 57,979,904 bytes, SHA-256 `0bc1e116f6e0f9adbaa486725132743e756fe59dcbc578db5a154a8117578155`. These screenshots are from the standalone `LibraryWindow`, not a T6-embedded player layout.

| Language | Current capture | SHA-256 | Pixel comparison to baseline |
|---|---|---|---|
| EN | `current-en.png` | `d2f7ae5cfb560ae4e4a5391d100ba5a6544eac59cafdc5d2373abfc84a290433` | Exact byte match; 0/1,440,000 pixels differ |
| AR | `current-ar.png` | `6f99b6f8f5668974b3d296356d5cf1b241ec2f8ffde102a54920cc5db0f69bef` | Exact byte match; 0/1,440,000 pixels differ |

`diff-en.png` and `diff-ar.png` are absolute RGB pixel-difference images; each is fully black (0 changed pixels, max channel delta 0, mean absolute channel delta 0). Their SHA-256 is `bddccb691c387e4415f181d7c4f427ab241e956bd669fc8b256dcafd01822c00`.

Interactive navigation and stream-submission captures:

- `network-en.png` and `network-ar.png`: real sidebar clicks select Network, update the breadcrumb, and expose the translated stream URL form.
- For the submission run, each language used a fresh profile (`D:/vfm-tmp/p2b/stream-add-en-20261205a` and `.../stream-add-ar-20261205a`) with `--no-single-instance --data-dir <profile> --library`, dark theme, onboarding complete, and the corresponding language. The tested input was `https://example.test/live.m3u8`; no playback/network fetch was attempted.
- Process IDs: EN 28832; AR 28308. `stream-form-{en,ar}.png` shows the typed URL before submission. `stream-added-{en,ar}.png` shows the `live` row under Network, Network highlighted with the localized breadcrumb, and the form hidden. A read-only SQLite query after each process exited found exactly one row in `streams`: `('https://example.test/live.m3u8', 'live')`. The two app logs were 824 bytes each with zero WARN/ERROR lines.
- `stream-back-{en,ar}.png` shows Back returning to Home; `stream-forward-{en,ar}.png` shows Forward returning to Network. Re-entering Network via history intentionally shows the Network form again.
- The first automation attempt selected an 18×18 helper window and produced black captures; those were not used. The successful repeat waited for the 1600×900 LibraryWindow and its captures are the files listed above.

This verifies standalone LibraryWindow parity for the captured states and the stream-add navigation path. It does not claim that the Figma rail/library has been embedded in PlayerWindow or that T6 is complete.
