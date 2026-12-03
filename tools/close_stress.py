#!/usr/bin/env python3
"""Close-safety campaign: close the VFM window in every playback state, many times.

Records, per run, *why* the process ended, so a non-zero code can be classified instead of
guessed:

  exited       the app left on its own (the only case where the exit code is the app's)
  harness-kill the harness killed it: startup timeout, missing window, or close timeout
  (none)       still running when the harness gave up

For every run it also keeps the app's `lifecycle.log` tail (the last stage it reached),
any `dumps/fatal.log` line and any `.dmp`, so an in-process crash is distinguishable from
external termination.

Usage:
    python tools/close_stress.py --runs 200 --workers 3 --json out.json
    python tools/close_stress.py --runs 5 --scenario playing --keep-logs
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wintypes
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from ui_probe import force_foreground, send_key, vk_for, visible_windows  # noqa: E402

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

WM_CLOSE = 0x0010
WM_DROPFILES = 0x0233
GMEM_MOVEABLE, GMEM_ZEROINIT = 0x0002, 0x0040
STARTUP_TIMEOUT = 40
CLOSE_TIMEOUT = 40

SCENARIOS = {
    "playing": "media playing",
    "paused": "media paused",
    "ended": "clip reached its end",
    "mid-drop": "WM_DROPFILES posted, window closed immediately",
}


class DROPFILES(ctypes.Structure):
    _fields_ = [
        ("pFiles", wintypes.DWORD),
        ("pt", wintypes.POINT),
        ("fNC", wintypes.BOOL),
        ("fWide", wintypes.BOOL),
    ]


def post_drop(hwnd: int, path: Path) -> bool:
    data = (str(path) + "\0\0").encode("utf-16-le")
    header = DROPFILES()
    header.pFiles = ctypes.sizeof(DROPFILES)
    header.fWide = True
    total = ctypes.sizeof(DROPFILES) + len(data)
    handle = kernel32.GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total)
    if not handle:
        return False
    ptr = kernel32.GlobalLock(handle)
    if not ptr:
        kernel32.GlobalFree(handle)
        return False
    ctypes.memmove(ptr, ctypes.byref(header), ctypes.sizeof(DROPFILES))
    ctypes.memmove(ptr + ctypes.sizeof(DROPFILES), data, len(data))
    kernel32.GlobalUnlock(handle)
    return bool(user32.PostMessageW(hwnd, WM_DROPFILES, handle, 0))


def process_cpu_seconds(pid: int) -> float | None:
    """Total CPU (user+kernel) consumed so far, in seconds."""
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        return None
    try:
        creation, exit_, kernel, user = (wintypes.FILETIME() for _ in range(4))
        if not kernel32.GetProcessTimes(
            handle,
            ctypes.byref(creation),
            ctypes.byref(exit_),
            ctypes.byref(kernel),
            ctypes.byref(user),
        ):
            return None
        def to_s(ft):
            return (ft.dwHighDateTime << 32 | ft.dwLowDateTime) / 1e7
        return round(to_s(kernel) + to_s(user), 3)
    finally:
        kernel32.CloseHandle(handle)


def hang_diagnostics(hwnd: int, pid: int) -> dict:
    """Evidence about a process that did not close: is the window answering, is it busy?"""
    diag: dict = {}
    try:
        diag["is_hung_window"] = bool(user32.IsHungAppWindow(hwnd))
    except Exception:
        pass
    first = process_cpu_seconds(pid)
    time.sleep(1.0)
    second = process_cpu_seconds(pid)
    if first is not None and second is not None:
        diag["cpu_seconds"] = second
        diag["cpu_delta_1s"] = round(second - first, 3)
    diag["windows_at_hang"] = [
        (w[1], w[4], w[5]) for w in visible_windows(pid)
    ]
    return diag


def main_window(pid: int) -> int | None:
    """Largest real window of the process.

    `visible_windows` yields (hwnd, title, x, y, width, height); Slint also opens tiny
    untitled helper windows during startup, so require a real size.
    """
    big = [w for w in visible_windows(pid) if w[4] > 200 and w[5] > 200]
    return max(big, key=lambda w: w[4] * w[5])[0] if big else None


def make_short_wav(path: Path, seconds: float = 0.6, rate: int = 8000) -> None:
    frames = int(rate * seconds)
    data = bytes(128 + int(40 * math.sin(i / 8.0)) for i in range(frames))
    header = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt "
    header += struct.pack("<IHHIIHH", 16, 1, 1, rate, rate, 1, 8)
    header += b"data" + struct.pack("<I", len(data))
    path.write_bytes(header + data)


def tail(path: Path, limit: int = 3) -> list[str]:
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return []
    return lines[-limit:]


def run_once(
    exe: Path, scenario: str, media: Path, drop_path: Path, dump_dir: Path, keep: bool
) -> dict:
    started = time.time()
    data_dir = Path(tempfile.mkdtemp(prefix=f"vfm-close-{scenario}-"))
    (data_dir / "settings.toml").write_text("onboarding_done = true\n", encoding="utf-8")
    env = dict(os.environ)
    env["LIBVLC_PATH"] = str(ROOT / "vendor" / "libvlc")
    env["VFM_DUMP_DIR"] = str(dump_dir)
    log_dir = data_dir / "logs"
    record: dict = {"scenario": scenario, "outcome": "exited", "exit_code": None, "killed_by": None}

    proc = subprocess.Popen(
        [str(exe), "--no-single-instance", "--data-dir", str(data_dir), str(media)],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        hwnd, deadline = None, time.time() + STARTUP_TIMEOUT
        while time.time() < deadline and hwnd is None:
            time.sleep(0.2)
            if proc.poll() is not None:
                break
            hwnd = main_window(proc.pid)
        if proc.poll() is not None:
            record.update(outcome="exited", exit_code=proc.returncode)
            return record
        if hwnd is None:
            proc.kill()
            proc.wait(timeout=10)
            record.update(outcome="harness-kill", killed_by="startup-timeout", exit_code=proc.returncode)
            return record

        time.sleep(1.5)
        if scenario == "paused":
            force_foreground(hwnd)
            send_key(vk_for("space"))
            time.sleep(0.5)
        elif scenario == "ended":
            time.sleep(3.0)
        elif scenario == "mid-drop":
            post_drop(hwnd, drop_path)
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
            time.sleep(0.05)

        # Re-resolve before closing: ending a clip can swap which window is on screen
        # (player -> library), and closing the now-hidden one leaves the app running.
        resolved = main_window(proc.pid)
        if resolved is not None:
            record["window_changed"] = resolved != hwnd
            record["window_title_at_close"] = next(
                (w[1] for w in visible_windows(proc.pid) if w[0] == resolved), ""
            )
            hwnd = resolved
        if scenario != "mid-drop":
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)

        try:
            record.update(outcome="exited", exit_code=proc.wait(timeout=CLOSE_TIMEOUT))
        except subprocess.TimeoutExpired:
            record["hang"] = hang_diagnostics(hwnd, proc.pid)
            proc.kill()
            proc.wait(timeout=10)
            record.update(outcome="harness-kill", killed_by="close-timeout", exit_code=proc.returncode)
        return record
    finally:
        record["elapsed_s"] = round(time.time() - started, 1)
        record["lifecycle_tail"] = tail(log_dir / "lifecycle.log")
        record["vfm_log_tail"] = tail(log_dir / "vfm.log", 2)
        fatal = dump_dir / "dumps" / "fatal.log"
        if fatal.exists():
            lines = tail(fatal, 2)
            if lines:
                record["fatal_log"] = lines
        dumps = sorted((dump_dir / "dumps").glob("*.dmp")) if (dump_dir / "dumps").exists() else []
        if dumps:
            record["dump"] = str(dumps[-1])
        if not keep and record["outcome"] == "exited" and record["exit_code"] == 0:
            shutil.rmtree(data_dir, ignore_errors=True)
        else:
            record["data_dir"] = str(data_dir)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--exe")
    ap.add_argument("--runs", type=int, default=200)
    ap.add_argument("--workers", type=int, default=3)
    ap.add_argument("--scenario", action="append")
    ap.add_argument("--json")
    ap.add_argument("--keep-logs", action="store_true")
    args = ap.parse_args()

    if args.exe:
        exe = Path(args.exe)
    else:
        meta = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps"],
            cwd=ROOT, capture_output=True, text=True, timeout=60, check=True,
        )
        exe = Path(json.loads(meta.stdout)["target_directory"]) / "debug" / "VFM.exe"
    if not exe.exists():
        raise SystemExit(f"missing executable: {exe}")

    media = ROOT / "testdata" / "1080p60.mp4"
    second = ROOT / "testdata" / "sample1080p-b.mp4"
    scratch = Path(tempfile.mkdtemp(prefix="vfm-campaign-"))
    short = scratch / "short.wav"
    make_short_wav(short)
    drop_path = second if second.exists() else media
    dump_dir = Path(r"D:\vfm-dumps")
    dump_dir.mkdir(parents=True, exist_ok=True)

    scenarios = args.scenario or list(SCENARIOS)
    jobs = [(s, i) for s in scenarios for i in range(args.runs)]
    results: list[dict] = []
    lock = threading.Lock()
    index = {"next": 0}

    def worker() -> None:
        while True:
            with lock:
                if index["next"] >= len(jobs):
                    return
                scenario, run = jobs[index["next"]]
                index["next"] += 1
            source = short if scenario == "ended" else media
            try:
                rec = run_once(exe, scenario, source, drop_path, dump_dir, args.keep_logs)
            except Exception as exc:  # keep the campaign alive; record it
                rec = {"scenario": scenario, "outcome": "harness-error", "error": repr(exc)}
            rec["run"] = run
            with lock:
                results.append(rec)
                done = len(results)
            if done % 20 == 0 or rec["outcome"] != "exited" or rec.get("exit_code"):
                print(
                    f"[{done}/{len(jobs)}] {scenario} #{run} "
                    f"{rec['outcome']} exit={rec.get('exit_code')} killed_by={rec.get('killed_by')}",
                    flush=True,
                )

    threads = [threading.Thread(target=worker, daemon=True) for _ in range(max(1, args.workers))]
    started = time.time()
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    elapsed = time.time() - started

    print("\n=== per state ===")
    summary: dict[str, dict] = {}
    for scenario in scenarios:
        rows = [r for r in results if r["scenario"] == scenario]
        ok = [r for r in rows if r["outcome"] == "exited" and r.get("exit_code") == 0]
        bad = [r for r in rows if r not in ok]
        codes = defaultdict(int)
        for r in bad:
            codes[f"{r['outcome']}:{r.get('killed_by') or r.get('exit_code')}"] += 1
        summary[scenario] = {
            "runs": len(rows),
            "ok": len(ok),
            "failed": len(bad),
            "failure_rate": round(len(bad) / len(rows), 4) if rows else 0.0,
            "failures": dict(codes),
        }
        print(
            f"{scenario:9} runs={len(rows):3} ok={len(ok):3} failed={len(bad):3} "
            f"rate={len(bad) / len(rows) * 100 if rows else 0:5.1f}%  {dict(codes)}"
        )

    failures = [r for r in results if not (r["outcome"] == "exited" and r.get("exit_code") == 0)]
    if failures:
        print("\n=== failures (full record) ===")
        for r in failures[:40]:
            print(json.dumps(r, ensure_ascii=False))
    print(f"\ntotal {len(results)} runs in {elapsed / 60:.1f} min; scratch {scratch}")
    if args.json:
        Path(args.json).write_text(
            json.dumps({"summary": summary, "results": results}, indent=2), encoding="utf-8"
        )
        print(f"wrote {args.json}")
    return 0 if not failures else 1


if __name__ == "__main__":
    raise SystemExit(main())
