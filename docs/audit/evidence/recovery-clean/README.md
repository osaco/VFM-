# Recovered clean-checkout artifacts (read-only harvest)

These files were recovered from `D:\tmp\vfm-verify` and copied without modification. They are from the separate `VLC MAINE` project at detached HEAD `7e8ce839da31b3763a405443086204bdc0916445`, not VFM 2 HY. They do **not** satisfy VFM's clean-checkout/release-integrity gate and are not evidence for the current VFM 2 HY tree or its Phase 2B-1 acceptance.

## Checkout identity and state

- Checkout: `D:\tmp\vfm-clean`
- Observed `git status --short --branch`: `## HEAD (no branch)` with no changed/untracked paths (clean detached checkout).
- HEAD: `7e8ce839da31b3763a405443086204bdc0916445`
- Commit date: `2026-12-03T15:19:04+02:00`
- Subject: `chore(brand): drop the last VLC names and stale version copies`
- `origin` fetch/push URL: `D:/تجاربي/VLC MAINE/.` — a different checkout/project from `D:/تجاربي/VLC MAINE 2 HY`.
- Filesystem metadata observed (UTC): checkout directory created `2026-12-04T10:16:08.6392716Z`, modified `2026-12-04T10:17:00.3779671Z`; `clean-gate.log` created `2026-12-04T10:30:02.8721924Z`, modified `2026-12-04T10:37:55.2369763Z`; `clean-release.log` created `2026-12-04T10:38:08.4841564Z`, modified `2026-12-04T11:38:01.5733689Z`. These are filesystem metadata as reported by the host, not independently verified run timestamps; they fall on 2026-12-04 UTC, one calendar day after this session's system date (2026-12-03), so treat them as a host-clock/timestamp discrepancy rather than authoritative run chronology.

## Recovered logs

| Archived file | Source | SHA-256 | Result visible in log |
|---|---|---|---|
| `vfm-clean-7e8ce83-clean-gate.log` | `D:\tmp\vfm-verify\clean-gate.log` | `a8b181215aea79479de79bd87d4250044eee1245961c840e9fb8520324a6e104` | 165 passing tests: 13 GPU + 35 subclass teardown + 105 app + 12 wrapper; zero failures. The log contains `player-app` / `player-core` v0.1.0 output. |
| `vfm-clean-7e8ce83-clean-release.log` | `D:\tmp\vfm-verify\clean-release.log` | `3e7b884e886bd559dd2082505ffc45540dc291c966bbac47215d646078e8efa4` | Successful release-profile build, reported as 59m54s. |

The recovered files contain cargo output but do not record a complete command line. The build output and remote identify the separate `VLC MAINE` project; the logs are preserved for recovery only. VFM's clean-checkout/release-integrity gate remains **OPEN**, with no qualifying evidence in any tree.

## VFM-001 cross-track disposition

Read-only searches of the VFM 2 HY repository, the recovered `D:\tmp\vfm-clean` checkout, and the recovered logs found no explicit `VFM-001` cross-track linkage. In this VFM 2 HY tree, `crates/core/src/color.rs` is absent, untracked/unhistoried, and has no references; therefore this work records `VFM-001` as **N/A in this tree**, not as closed by the recovered artifacts. No evidence here authorizes changing another track's registry.

## Cleanup disposition — WITHDRAWN

A former proposal to delete `D:\tmp\vfm-clean` and `D:\tmp\vfm-verify` is withdrawn because ownership is unconfirmed and either directory may contain active work. Do not delete either directory; Osama will decide later. The copied evidence above is retained in this repository. Preserve the current VFM debug tree `D:\vfm-build\vfm-2hy` and do not touch `D:\vfm-build\target` (an active other-project build location explicitly excluded from cleanup).
