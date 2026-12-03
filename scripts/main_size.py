#!/usr/bin/env python3
"""Measure the size of `main()` and of `main.rs` at any git revision.

Hand-counting line spans is how a report ends up saying "4,676 to 5,828" for two different
things. This scans the file with a minimal Rust lexer state machine (line comments, block
comments, string/char/raw-string literals) so braces inside literals and comments never
throw the match off, then reports:

  total   lines in the file
  start   line of `fn main(`
  end     line of its closing brace
  body    end - start + 1

Usage:
    python scripts/main_size.py                 # working tree
    python scripts/main_size.py --rev 4a78f1e   # any revision
    python scripts/main_size.py --all           # every revision in HISTORY, newest first
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "crates/app/src/main.rs"

# Revisions that bracket this body of work; report them together so before/after is explicit.
HISTORY = [
    ("4a78f1e", "before this work"),
    ("f8fb625", "checkpoint of pending WIP"),
    ("48ccf49", "after logging + invoke checks"),
    ("8cde199", "after dropping the startup preparse wait"),
    ("0b95e50", "after extracting seek-preview"),
]


def strip_lexed(text: str) -> str:
    """Blank out comments and literals, keeping newlines so offsets stay meaningful."""
    out: list[str] = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        # line comment
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j == -1 else j
            out.append(" " * (j - i))
            i = j
            continue
        # block comment (nesting supported, as Rust allows)
        if text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
            continue
        # raw string r"..." / r#"..."#
        if c == "r" and i + 1 < n and text[i + 1] in '#"':
            k = i + 1
            hashes = 0
            while k < n and text[k] == "#":
                hashes, k = hashes + 1, k + 1
            if k < n and text[k] == '"':
                close = '"' + "#" * hashes
                j = text.find(close, k + 1)
                j = n if j == -1 else j + len(close)
                out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
                i = j
                continue
        # normal string
        if c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
            continue
        # char literal or lifetime; only treat as a literal when it closes as one
        if c == "'":
            j = i + 1
            if j < n and text[j] == "\\":
                j += 2
                while j < n and text[j] != "'":
                    j += 1
                j += 1
            elif j + 1 < n and text[j + 1] == "'":
                j += 2
            else:
                out.append(c)
                i += 1
                continue
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
            continue
        out.append(c)
        i += 1
    return "".join(out)


def measure(text: str) -> dict[str, int] | None:
    lines = text.splitlines()
    lexed = strip_lexed(text)
    lex_lines = lexed.splitlines()
    start = None
    for idx, line in enumerate(lines):
        if line.startswith("fn main(") or line.startswith("pub fn main("):
            start = idx
            break
    if start is None:
        return None
    depth = 0
    opened = False
    for idx in range(start, len(lex_lines)):
        for ch in lex_lines[idx]:
            if ch == "{":
                depth += 1
                opened = True
            elif ch == "}":
                depth -= 1
                if opened and depth == 0:
                    return {
                        "total": len(lines),
                        "start": start + 1,
                        "end": idx + 1,
                        "body": idx - start + 1,
                    }
    return None


def read_rev(rev: str | None) -> str:
    if rev is None:
        return (ROOT / TARGET).read_text(encoding="utf-8")
    return subprocess.run(
        ["git", "show", f"{rev}:{TARGET}"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
        encoding="utf-8",
    ).stdout


def report(label: str, rev: str | None) -> None:
    text = read_rev(rev)
    m = measure(text)
    if m is None:
        print(f"{label:34} no fn main() found")
        return
    print(
        f"{label:34} total={m['total']:5}  main={m['start']:5}-{m['end']:<5} "
        f"body={m['body']:5}"
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--rev")
    ap.add_argument("--all", action="store_true")
    args = ap.parse_args()
    if args.all:
        for rev, label in HISTORY:
            try:
                report(f"{rev} ({label})", rev)
            except subprocess.CalledProcessError as exc:
                print(f"{rev}: {exc}")
        report("HEAD (committed)", "HEAD")
        report("working tree", None)
    else:
        report(args.rev or "working tree", args.rev)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
