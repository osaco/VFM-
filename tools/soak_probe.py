#!/usr/bin/env python3
"""Long-run proof: VFM keeps playing, stays responsive, and shuts down cleanly.

The acceptance item is "8 hours without exiting". A claim like that cannot be argued from
reading the code, so this harness measures it on the real binary: it starts the app on a
throw-away profile, plays one clip with Repeat One so the queue keeps running, and samples
the process for the whole run.

What each sample records:

* **Is the process alive** and does it still own a visible window.
* **Can the UI thread answer** - `SendMessageTimeoutW(WM_NULL)` round-trip. A window that
  painted its last frame hours ago answers with the same timeout it would give at second 0,
  which is exactly the difference between "running" and "hung".
* **Are frames still arriving** - a PrintWindow capture of the video stage every
  `--frame-every` seconds, compared with the previous one. `PrintWindow` asks the window to
  render itself, so the measurement survives another app being in front. A 30 s clip that is
  still changing frames after minute 20 is proof that the replay path really ran 40 times.
* **Did memory grow** - RSS from `psutil`, reported as first/min/max/last plus the last
  quarter's slope. No threshold is hidden: the checks print the numbers they used.

At the end it sends the title-bar close (`WM_CLOSE`), asserts the process exits on its own,
and reads the app's lifecycle log for `shutdown-complete`.

Usage:
    # a 10 minute smoke run of the harness itself
    python tools/soak_probe.py --minutes 10 --media D:\\vfm-tmp\\f5\\media\\alpha.mp4 `
        --profile D:\\vfm-tmp\\soak\\profile --out D:\\vfm-bank\\2026-12-11\\soak-10m

    # the acceptance run (leave the machine alone for 8 h)
    python tools/soak_probe.py --hours 8 ... --out D:\\vfm-bank\\2026-12-11\\soak-8h
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import subprocess
import sys
import time
from ctypes import wintypes

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import print_window as pw  # noqa: E402
import ui_probe as up  # noqa: E402

EXE = os.environ.get("VFM_EXE", os.path.join(ROOT, "target", "release", "VFM.exe"))
LIBVLC = os.environ.get("LIBVLC_PATH", os.path.join(ROOT, "vendor", "libvlc"))

WM_NULL = 0x0000
WM_CLOSE = 0x0010
SMTO_ABORTIFHUNG = 0x0002
user32 = pw.user32
user32.SendMessageTimeoutW.restype = ctypes.c_void_p
user32.SendMessageTimeoutW.argtypes = [
    wintypes.HWND,
    wintypes.UINT,
    ctypes.c_size_t,
    ctypes.c_size_t,
    wintypes.UINT,
    wintypes.UINT,
    ctypes.POINTER(ctypes.c_size_t),
]


def ping(hwnd: int, timeout_ms: int = 2000) -> tuple[bool, float]:
    """Round-trip a no-op message through the window's UI thread."""
    result = ctypes.c_size_t(0)
    started = time.perf_counter()
    answered = user32.SendMessageTimeoutW(
        hwnd, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, timeout_ms, ctypes.byref(result)
    )
    return bool(answered), (time.perf_counter() - started) * 1000.0


def stage_diff(first, second) -> float:
    """Mean absolute luma difference over the video stage (chrome excluded)."""
    import numpy as np

    w, h = first.size
    box = (int(w * 0.18), int(h * 0.16), int(w * 0.82), int(h * 0.78))
    a = np.asarray(first.convert("L").crop(box), dtype=np.int16)
    b = np.asarray(second.convert("L").crop(box), dtype=np.int16)
    return float(np.abs(a - b).mean())


class Soak:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.proc: subprocess.Popen | None = None
        self.hwnd: int | None = None
        self.checks: list[dict] = []
        self.samples: list[dict] = []
        self.report: dict = {"started": time.strftime("%Y-%m-%d %H:%M:%S")}

    # ---- plumbing ------------------------------------------------------------------
    def check(self, name: str, ok: bool, detail: str) -> bool:
        self.checks.append({"check": name, "ok": bool(ok), "detail": detail})
        print(("PASS " if ok else "FAIL ") + name + " - " + detail)
        return ok

    def write_settings(self) -> None:
        """Seed a returning user whose single clip repeats, so the queue keeps running."""
        os.makedirs(self.args.profile, exist_ok=True)
        lines = [
            "onboarding_done = true",
            "remember_position = false",
            "remember_window = false",
            "start_paused = false",
            f'repeat = "{self.args.repeat}"',
            "shuffle = false",
            "auto_advance = true",
        ]
        with open(os.path.join(self.args.profile, "settings.toml"), "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")

    def launch(self) -> None:
        env = dict(
            os.environ,
            LIBVLC_PATH=LIBVLC,
            PATH=LIBVLC + os.pathsep + os.environ.get("PATH", ""),
            APPDATA=self.args.profile,
            LOCALAPPDATA=self.args.profile,
        )
        os.makedirs(self.args.out, exist_ok=True)
        log = open(os.path.join(self.args.out, "app.log"), "wb")
        self.proc = subprocess.Popen(
            [self.args.exe, "--data-dir", self.args.profile, "--no-single-instance", self.args.media],
            env=env,
            cwd=ROOT,
            stdout=log,
            stderr=log,
        )
        log.close()
        deadline = time.time() + 60
        while time.time() < deadline and self.hwnd is None:
            for hwnd, text, _l, _t, w, h in up.visible_windows(self.proc.pid):
                if w >= 400 and h >= 300 and "welcome" not in text.lower():
                    self.hwnd = hwnd
                    break
            if self.hwnd is None:
                time.sleep(0.3)
        if self.hwnd is None:
            raise SystemExit("FAIL: no player window within 60 s")

    def stop(self) -> tuple[bool, int | None, float]:
        """Ask the window to close and report whether the process left on its own."""
        assert self.proc is not None
        started = time.perf_counter()
        if self.hwnd is not None:
            user32.PostMessageW(self.hwnd, WM_CLOSE, 0, 0)
        killed = False
        try:
            code = self.proc.wait(timeout=20)
        except subprocess.TimeoutExpired:
            killed = True
            self.proc.kill()
            code = self.proc.wait(timeout=10)
        elapsed = time.perf_counter() - started
        if killed:
            print(f"  (the app did not exit on WM_CLOSE; killed after {elapsed:.1f} s)")
        return killed, code, elapsed

    # ---- run ------------------------------------------------------------------------
    def run(self) -> int:
        import psutil

        os.makedirs(self.args.out, exist_ok=True)
        self.write_settings()
        self.launch()
        process = psutil.Process(self.proc.pid)
        process.cpu_percent(None)
        started = time.perf_counter()
        duration = self.args.duration_s

        # ---- the clip really paints before anything is measured ----
        time.sleep(1.0)
        first = up.grab_image(self.hwnd)
        time.sleep(1.5)
        second = up.grab_image(self.hwnd)
        opening = stage_diff(first, second) if first and second else -1.0
        self.check(
            "the clip is playing before the run starts",
            opening > 0.5,
            f"stage diff {opening:.2f} over 1.5 s",
        )
        if first is not None:
            first.convert("RGB").save(os.path.join(self.args.out, "soak-start.png"))

        # ---- sampling loop ----
        frame_every = self.args.frame_every
        last_frame = second
        last_frame_at = time.perf_counter()
        frames_changed = 0
        frame_samples = 0
        frame_blocks: list[bool] = []
        next_sample = time.perf_counter()
        exit_code = None
        killed = False
        ended_early = False
        stray: list[str] = []
        elapsed = 0.0
        while True:
            elapsed = time.perf_counter() - started
            if elapsed >= duration:
                break
            alive = self.proc.poll() is None
            if not alive:
                exit_code = self.proc.returncode
                ended_early = True
                break
            answered, took = ping(self.hwnd)
            rss = process.memory_info().rss / (1024 * 1024)
            cpu = process.cpu_percent(None)
            visible = bool(user32.IsWindowVisible(self.hwnd))
            # A second window of this process (the Library, Settings, an auxiliary
            # window) can only appear if something outside this probe drove the app -
            # and a PrintWindow of an occluded player then grades the wrong surface.
            others = sorted(
                text
                for hwnd, text, _l, _t, w, h in up.visible_windows(self.proc.pid)
                if hwnd != self.hwnd and w >= 200 and h >= 150
            )
            if others:
                stray = others
            sample = {
                "s": round(elapsed, 1),
                "alive": True,
                "window": visible,
                "stray_windows": others,
                "answered": answered,
                "ping_ms": round(took, 1),
                "rss_mb": round(rss, 1),
                "cpu_pct": round(cpu, 1),
            }
            # Frame liveness on its own slower cadence: a PrintWindow of the stage is much
            # more expensive than the WM_NULL ping, and the question ("is the picture still
            # moving") only needs an answer once a minute. Two captures 1.5 s apart, not the
            # previous minute's frame: comparing across 60 s aliases against a looping clip
            # (a 30 s loop captured 60 s later is the same frame, diff 0).
            if time.perf_counter() - last_frame_at >= frame_every:
                shot_a = up.grab_image(self.hwnd)
                time.sleep(1.5)
                shot_b = up.grab_image(self.hwnd)
                if shot_a is not None and shot_b is not None:
                    moved = stage_diff(shot_a, shot_b)
                    sample["frame_diff"] = round(moved, 2)
                    frame_samples += 1
                    frame_blocks.append(moved > 0.5)
                    if moved > 0.5:
                        frames_changed += 1
                    last_frame = shot_b
                    if frame_samples == 1 or moved <= 0.5:
                        shot_b.convert("RGB").save(
                            os.path.join(self.args.out, f"frame-{int(elapsed)}s.png")
                        )
                last_frame_at = time.perf_counter()
            self.samples.append(sample)
            if not answered:
                print(f"  ! no answer at {elapsed:.0f} s after {took:.0f} ms")
            next_sample += self.args.sample
            time.sleep(max(0.0, next_sample - time.perf_counter()))

        # ---- close and verify the shutdown ----
        killed, exit_code, close_s = self.stop()
        total = time.perf_counter() - started

        answered = [s for s in self.samples if s["answered"]]
        pings = [s["ping_ms"] for s in self.samples]
        missed = len(self.samples) - len(answered)
        p95 = sorted(pings)[int(len(pings) * 0.95)] if pings else 0.0
        rss = [s["rss_mb"] for s in self.samples]
        warm = rss[len(rss) // 4 :] if len(rss) >= 8 else rss
        rss_first, rss_min, rss_max, rss_last = rss[0], min(warm), max(warm), rss[-1]
        third = max(1, len(warm) // 3)
        early = sum(warm[:third]) / third
        late = sum(warm[-third:]) / third

        log_text = ""
        log_path = os.path.join(self.args.out, "app.log")
        if os.path.exists(log_path):
            with open(log_path, "r", encoding="utf-8", errors="replace") as handle:
                log_text = handle.read()
        clean_shutdown = "shutdown-complete" in log_text

        # Which media did libVLC actually open? The clip's byte size is a fingerprint: any
        # other length in the log means a different file reached the player, i.e. the window
        # was used by something other than this probe.
        clip_bytes = os.path.getsize(self.args.media)
        opened = {int(n) for n in re.findall(r"stream is seekable with len=(\d+) bytes", log_text)}
        foreign = sorted(opened - {clip_bytes})
        restarts = len(re.findall(r"repeat: item ended, restarting", log_text))
        fallbacks = len(re.findall(r"repeat: the ended input did not restart", log_text))

        self.report.update(
            {
                "profile": self.args.profile,
                "media": self.args.media,
                "repeat": self.args.repeat,
                "planned_s": duration,
                "ran_s": round(total, 1),
                "samples": len(self.samples),
                "missed_pings": missed,
                "ping_p95_ms": round(p95, 1),
                "ping_max_ms": round(max(pings), 1) if pings else 0.0,
                "rss_first_mb": rss_first,
                "rss_min_mb": rss_min,
                "rss_max_mb": rss_max,
                "rss_last_mb": rss_last,
                "rss_early_mb": round(early, 1),
                "rss_late_mb": round(late, 1),
                "frame_samples": frame_samples,
                "frames_changed": frames_changed,
                "exit_code": exit_code,
                "ended_early": ended_early,
                "clip_bytes": clip_bytes,
                "foreign_media_sizes": foreign,
                "repeat_restarts": restarts,
                "repeat_fallbacks": fallbacks,
                "stray_windows": sorted(set(stray)),
                "close_s": round(close_s, 1),
                "shutdown_logged": clean_shutdown,
            }
        )

        # An early death is a finding, never a pass: the run has to reach its planned length
        # on its own, and the only exit allowed is the WM_CLOSE this probe sends.
        self.check(
            "the process stayed up for the whole run",
            not ended_early and total >= duration - 15.0,
            f"ran {total / 60:.1f} of {duration / 60:.1f} min, exit_code={exit_code}"
            + (" (the app exited on its own)" if ended_early else ""),
        )
        self.check(
            "nothing else used the player window",
            not foreign,
            "only the soak clip was opened"
            if not foreign
            else f"other media reached the player: {foreign} bytes (clip is {clip_bytes})",
        )
        self.check(
            "no second VFM window was opened",
            not stray,
            "the player stayed the only surface"
            if not stray
            else f"windows appeared: {sorted(set(stray))}",
        )
        if self.args.clip_seconds:
            expected = max(1, int(total // self.args.clip_seconds) - 1)
            self.check(
                "the repeat loop actually ran",
                restarts >= expected and fallbacks == 0,
                f"{restarts} restarts logged for a {self.args.clip_seconds:.0f} s clip "
                f"({expected} expected), {fallbacks} re-open fallbacks",
            )
        self.check(
            "the UI thread answered every probe",
            missed == 0,
            f"{len(self.samples)} pings, {missed} missed, max {max(pings) if pings else 0:.0f} ms",
        )
        self.check(
            "the UI thread stayed responsive",
            p95 < 500.0 and (max(pings) if pings else 0.0) < 2000.0,
            f"p95 {p95:.0f} ms, max {max(pings) if pings else 0:.0f} ms",
        )
        if frame_samples:
            # Two PrintWindow captures plus the 1.5 s gap make a block cost roughly
            # 1.6x the nominal interval; require only that many, so a slow host cannot
            # fail a run that was in fact sampling motion.
            expected = max(1, int(duration / (self.args.frame_every * 1.6)) - 1)
            frozen_run = any(
                not frame_blocks[i] and not frame_blocks[i + 1]
                for i in range(len(frame_blocks) - 1)
            )
            self.check(
                "frames kept arriving for the whole run",
                not frozen_run and frames_changed * 10 >= frame_samples * 8
                and frame_samples >= expected,
                f"{frames_changed}/{frame_samples} stage blocks changed "
                f"({expected} expected over {duration / 60:.0f} min); a single still block "
                f"is a restart boundary, two in a row is a frozen picture",
            )
        self.check(
            "memory stayed flat",
            (late - early) < 150.0,
            f"RSS {rss_first:.0f} first, {rss_min:.0f} min, {rss_max:.0f} max, "
            f"{rss_last:.0f} last MB; early {early:.0f} vs late {late:.0f} MB",
        )
        self.check(
            "closing the player ends the process",
            not killed and exit_code == 0,
            f"exited in {close_s:.1f} s with code {exit_code}" if not killed else "still running",
        )
        self.check(
            "the shutdown path ran to completion",
            clean_shutdown,
            "lifecycle log ends with shutdown-complete" if clean_shutdown else "no lifecycle end",
        )

        with open(os.path.join(self.args.out, "report.json"), "w", encoding="utf-8") as handle:
            json.dump({"report": self.report, "checks": self.checks, "samples": self.samples},
                      handle, indent=2)
        failed = [c for c in self.checks if not c["ok"]]
        print(f"\n{len(self.checks) - len(failed)}/{len(self.checks)} checks passed")
        return 0 if not failed else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", required=True, help="throw-away data dir (writable)")
    parser.add_argument("--media", required=True, help="a clip to play")
    parser.add_argument("--out", required=True, help="where report.json, app.log and PNGs go")
    parser.add_argument("--minutes", type=float, default=None, help="run length (default 10)")
    parser.add_argument("--hours", type=float, default=None, help="run length in hours")
    parser.add_argument("--sample", type=float, default=5.0, help="seconds between samples")
    parser.add_argument(
        "--frame-every", type=float, default=60.0, help="seconds between frame-liveness captures"
    )
    parser.add_argument(
        "--repeat",
        default="one",
        choices=["off", "all", "one"],
        help="repeat mode seeded into the profile (one keeps a single clip running)",
    )
    parser.add_argument("--exe", default=EXE)
    parser.add_argument(
        "--clip-seconds",
        type=float,
        default=None,
        help="length of the media file, so the probe can require N restarts over the run",
    )
    args = parser.parse_args()
    args.duration_s = (args.hours * 3600.0) if args.hours else (args.minutes or 10.0) * 60.0
    if not os.path.exists(args.exe):
        print(f"FAIL: player not built: {args.exe}")
        return 2
    if not os.path.exists(args.media):
        print(f"FAIL: media not found: {args.media}")
        return 2
    return Soak(args).run()


if __name__ == "__main__":
    raise SystemExit(main())
