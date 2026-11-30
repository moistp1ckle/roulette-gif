#!/usr/bin/env python3
"""Revision 11 phase report: one-shot cold vs serve warm."""
from __future__ import annotations

import json
import os
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXE = Path(os.environ.get(
    "ROULETTE_EXE",
    ROOT / "target" / "release" / ("roulette-gif.exe" if os.name == "nt" else "roulette-gif"),
))
OUT = Path(os.environ.get("ROULETTE_PHASE_OUT", ROOT / "debug" / "rev11-phases.txt"))
ONLY = os.environ.get("ROULETTE_PHASE_ONLY", "all")
EU = [
    "0", "32", "15", "19", "4", "21", "2", "25", "17", "34", "6", "27", "13", "36",
    "11", "30", "8", "23", "10", "5", "24", "16", "33", "1", "20", "14", "31", "9",
    "22", "18", "29", "7", "28", "12", "35", "3", "26",
]
PHASES = ["startup_ms", "sim_ms", "render_ms", "quantize_ms", "diff_ms",
          "lzw_ms", "container_ms", "write_ms", "still_ms"]
REPS = 3


def seed_for(idx: int, rep: int) -> int:
    return 0x5EED_0000 + rep * 7919 + idx


def p95(values: list[float]) -> float:
    if not values:
        return 0.0
    s = sorted(values)
    k = min(len(s) - 1, int(round(0.95 * (len(s) - 1))))
    return s[k]


def one_shot(tmp: Path, spin: str) -> list[dict]:
    rows = []
    for idx, number in enumerate(EU):
        best = None
        for rep in range(REPS):
            gif = tmp / f"one-{spin}-{idx}-{rep}.gif"
            started = time.perf_counter()
            r = subprocess.run(
                [str(EXE), number, "--format", "gif", "--seed", str(seed_for(idx, rep)),
                 "--spin-ms", spin, "--no-cache", "--timings", "--out", str(gif)],
                capture_output=True, cwd=ROOT,
            )
            wall = (time.perf_counter() - started) * 1000.0
            if r.returncode != 0:
                raise SystemExit(r.stderr.decode("utf-8", "replace")[-500:])
            j = json.loads(r.stdout.decode().strip().splitlines()[-1])
            j["wall_ms"] = wall
            if best is None or j["gen_ms"] < best["gen_ms"]:
                best = j
            for p in (gif, gif.with_suffix(".png")):
                p.unlink(missing_ok=True)
        rows.append(best)
    return rows


def serve_warm(tmp: Path, spin: str) -> list[dict]:
    srv = subprocess.Popen(
        [str(EXE), "serve", "--tmp-ttl", "0"], cwd=ROOT,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        text=True, bufsize=1,
    )
    assert srv.stdin and srv.stdout
    # Warm the pool and asset pages.
    for k in range(6):
        req = {"number": 17, "format": "gif", "seed": k, "spin_ms": 4000,
               "no_cache": True, "out": str(tmp / f"warm-{k}.gif")}
        srv.stdin.write(json.dumps(req) + "\n")
        srv.stdin.flush()
        srv.stdout.readline()
    rows = []
    for idx, number in enumerate(EU):
        best = None
        for rep in range(REPS):
            gif = tmp / f"serve-{spin}-{idx}-{rep}.gif"
            req = {
                "number": number, "format": "gif", "seed": seed_for(idx, rep),
                "spin_ms": int(spin), "no_cache": True, "out": str(gif),
                "timings": True,
            }
            t0 = time.perf_counter()
            srv.stdin.write(json.dumps(req) + "\n")
            srv.stdin.flush()
            line = srv.stdout.readline()
            wall = (time.perf_counter() - t0) * 1000.0
            j = json.loads(line)
            if not j.get("ok"):
                raise SystemExit(j)
            j["wall_ms"] = wall
            if best is None or j["gen_ms"] < best["gen_ms"]:
                best = j
            for p in (gif, gif.with_suffix(".png")):
                p.unlink(missing_ok=True)
        rows.append(best)
    srv.stdin.close()
    srv.wait(timeout=30)
    return rows


def summarize(label: str, rows: list[dict]) -> None:
    totals = [float(r["gen_ms"]) for r in rows]
    walls = [float(r["wall_ms"]) for r in rows]
    sizes = [int(r["size_bytes"]) for r in rows]
    print(f"\n### {label}")
    print(f"cases={len(rows)} total_p95={p95(totals):.1f}ms "
          f"median={statistics.median(totals):.1f}ms "
          f"wall_p95={p95(walls):.1f}ms "
          f"mean_size={statistics.mean(sizes):,.0f}B")
    print("| phase | median ms | p95 ms | share of total |")
    print("|---|---:|---:|---:|")
    for phase in PHASES + ["total_ms"]:
        vals = [float((r.get("timings") or {}).get(phase, r.get("gen_ms", 0))) for r in rows]
        med = statistics.median(vals)
        share = 100.0 * med / statistics.median(totals) if totals else 0.0
        print(f"| {phase} | {med:.2f} | {p95(vals):.2f} | {share:.0f}% |")


def main() -> None:
    tmp = Path(tempfile.gettempdir()) / "roulette-phase-report"
    if tmp.exists():
        shutil.rmtree(tmp)
    tmp.mkdir(parents=True)
    out = []
    for spin in ("4000", "9500"):
        for label, fn in (("one-shot cold", one_shot), ("serve warm", serve_warm)):
            if ONLY == "one-shot" and label != "one-shot cold":
                continue
            if ONLY == "serve" and label != "serve warm":
                continue
            rows = fn(tmp, spin)
            # tee the tables into the report file
            import io
            import contextlib
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                summarize(f"{spin} ms, {label}", rows)
            text = buf.getvalue()
            print(text)
            out.append(text)
    OUT.write_text("".join(out), encoding="utf-8")
    shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
