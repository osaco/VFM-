# banking-2026-12-06 — single-copy asset preservation

Archived 6-7 Dec 2026 from D:/tmp/vfm-verify (0.10 GB / 72 files) — the ONLY
copies of: baseline-2026-12-06.patch (MAINE working-tree snapshot vs HEAD
7e8ce83), the rt-* interactive harnesses, the green banking gate log
(test-workspace-debug0.log, 188/0/1), the five OOM logs, and the five
D:/tmp patch scripts. MANIFEST.sha256 lists every file (sha256, path, bytes);
every hash verified after copy (COPY_BAD=0).

## What freed ~7.6 GB on D: and what removed vfm-clean — UNKNOWN

This session performed ZERO deletions (all operations additive; verified).
During the 2026-12-06 15:27->20:31 host gap, D: free jumped ~2.4 -> ~10 GB,
D:/tmp/vfm-clean disappeared entirely, and D:/tmp/vfm-verify shrank
0.57 -> 0.10 GB. Some external actor deletes/moves trees under D:/tmp.
Risk recorded: single-copy assets under D:/tmp are exposed to that actor —
which is exactly why this directory exists. Nothing under D:/tmp was deleted
by this session; the originals remain in place.

## clipA.mp4

A byte-duplicate of MAINE media/h264_1080p60.mp4 (SHA256 EFDA2595...,
verified) used as the probe fixture. Preserved on disk here but EXCLUDED from
the git commit (94 MB duplicate blob); one `git add` adds it if ever wanted.
