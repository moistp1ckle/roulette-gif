#!/usr/bin/env python3
"""Decoded-frame golden test for revision 11 GIF optimisation.

The reference build is the last binary before the hand-tuned LZW encoder.
GIF bytes are allowed to differ (LZW streams need not be byte-identical);
decoded RGBA frames, frame delays, loop count and the still PNG must match
exactly.

Usage:
    python tools/golden_frames.py record [EXE]
    python tools/golden_frames.py check [EXE]
    python tools/golden_frames.py compare [REF_EXE] [NEW_EXE]
"""
from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageSequence

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "debug" / "golden-gif.json"
EXE = ROOT / "target" / "release" / ("roulette-gif.exe" if os.name == "nt" else "roulette-gif")
REF = ROOT / "target" / "release" / ("roulette-gif-flat.exe" if os.name == "nt" else "roulette-gif-flat")
EU = [
    "0", "32", "15", "19", "4", "21", "2", "25", "17", "34", "6", "27", "13", "36",
    "11", "30", "8", "23", "10", "5", "24", "16", "33", "1", "20", "14", "31", "9",
    "22", "18", "29", "7", "28", "12", "35", "3", "26",
]


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def decode_gif(path: Path) -> dict:
    im = Image.open(path)
    frames = []
    delays = []
    for frame in ImageSequence.Iterator(im):
        frames.append(sha(frame.convert("RGBA").tobytes()))
        delays.append(int(frame.info.get("duration", 0)))
    return {"frames": frames, "delays": delays, "loop": im.info.get("loop")}


def run_case(exe: Path, number: str, seed: int, spin: str, tmp: Path) -> dict:
    gif = tmp / f"{number}-{seed}-{spin}.gif"
    png = tmp / f"{number}-{seed}-{spin}.png"
    for p in (gif, png):
        p.unlink(missing_ok=True)
    r = subprocess.run(
        [str(exe), number, "--format", "gif", "--seed", str(seed), "--spin-ms", spin,
         "--no-cache", "--out", str(gif), "--still-out", str(png)],
        capture_output=True, cwd=ROOT,
    )
    if r.returncode != 0:
        return {"error": r.stderr.decode("utf-8", "replace")[-300:]}
    meta = json.loads(r.stdout.decode().strip().splitlines()[-1])
    decoded = decode_gif(gif)
    still = Image.open(png).convert("RGBA")
    out = {
        **decoded,
        "still": sha(still.tobytes()),
        "bytes": meta["size_bytes"],
        "duration_ms": meta["duration_ms"],
    }
    gif.unlink(missing_ok=True)
    png.unlink(missing_ok=True)
    return out


def main() -> int:
    mode = sys.argv[1] if len(sys.argv) > 1 else "compare"
    if mode == "record":
        exe = Path(sys.argv[2]) if len(sys.argv) > 2 else EXE
        baseline = {}
    elif mode == "check":
        exe = Path(sys.argv[2]) if len(sys.argv) > 2 else EXE
        baseline = json.loads(BASELINE.read_text(encoding="utf-8"))
    elif mode == "compare":
        ref = Path(sys.argv[2]) if len(sys.argv) > 2 else REF
        new = Path(sys.argv[3]) if len(sys.argv) > 3 else EXE
        if not ref.exists():
            print(f"reference binary missing: {ref}")
            return 2
        if not new.exists():
            print(f"new binary missing: {new}")
            return 2
        baseline = {}
    else:
        print("usage: golden_frames.py record [EXE] | check [EXE] | compare [REF] [NEW]")
        return 2

    tmp = Path(tempfile.gettempdir()) / "roulette-golden-frames"
    tmp.mkdir(parents=True, exist_ok=True)
    total = 0
    bad = []
    size_delta = 0
    max_growth = 0
    min_growth = 0
    for spin in ("4000", "9500"):
        for seed in (1, 2, 3, 4, 5):
            for number in EU:
                key = f"{spin}/{seed}/{number}"
                if mode == "record":
                    now = run_case(exe, number, seed, spin, tmp)
                    baseline[key] = now
                    if "error" in now:
                        print(f"ERROR {key}: {now['error']}")
                elif mode == "check":
                    actual = run_case(exe, number, seed, spin, tmp)
                    expect = baseline.get(key)
                    if expect is None:
                        bad.append((key, "missing baseline", None))
                    elif "error" in actual:
                        bad.append((key, actual["error"], None))
                    else:
                        same = (
                            expect["frames"] == actual["frames"]
                            and expect["delays"] == actual["delays"]
                            and expect["loop"] == actual["loop"]
                            and expect["still"] == actual["still"]
                            and expect["duration_ms"] == actual["duration_ms"]
                        )
                        if not same:
                            bad.append((key, "decoded mismatch", actual))
                        if actual["bytes"] > expect["bytes"]:
                            bad.append((key, "size grew", (expect["bytes"], actual["bytes"])))
                        delta = actual["bytes"] - expect["bytes"]
                        size_delta += delta
                        max_growth = max(max_growth, delta)
                        min_growth = min(min_growth, delta)
                else:
                    expect = run_case(ref, number, seed, spin, tmp)
                    actual = run_case(new, number, seed, spin, tmp)
                    if "error" in expect or "error" in actual:
                        bad.append((key, expect.get("error"), actual.get("error")))
                    else:
                        same = (
                            expect["frames"] == actual["frames"]
                            and expect["delays"] == actual["delays"]
                            and expect["loop"] == actual["loop"]
                            and expect["still"] == actual["still"]
                            and expect["duration_ms"] == actual["duration_ms"]
                        )
                        if not same:
                            bad.append((key, expect, actual))
                        delta = actual["bytes"] - expect["bytes"]
                        size_delta += delta
                        max_growth = max(max_growth, delta)
                        min_growth = min(min_growth, delta)
                total += 1
                if total % 25 == 0:
                    print(f"  {total}/370 ...", flush=True)

    if mode == "record":
        BASELINE.write_text(json.dumps(baseline), encoding="utf-8")
        print(f"recorded {total} decoded cases -> {BASELINE}")
        return 0

    print(f"checked {total} cases, {len(bad)} mismatches")
    for b in bad[:5]:
        print(b)
    label = "vs baseline" if mode == "check" else "new-vs-reference"
    print(
        f"size delta {label}: total {size_delta:+,} bytes, "
        f"range {min_growth:+,} .. {max_growth:+,} bytes"
    )
    return 0 if not bad else 1


if __name__ == "__main__":
    raise SystemExit(main())
