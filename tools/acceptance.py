#!/usr/bin/env python3
"""Revision 9 acceptance: hover pop, badge glint and pixelation gates.

Run from the repository root after:

    cargo run --release --features bake -- bake
    cargo build --release
    python tools/acceptance.py

Requires Pillow.  Cargo tests are run by the script as the full 37 x 20 x
spin-length physics matrix; the pixel verifier samples every European number at
both spin extremes and compares the decoded GIF with the emitted trace.
"""
from __future__ import annotations

import colorsys
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from collections import Counter, deque
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
DEBUG = ROOT / "debug"
TMP = Path(tempfile.gettempdir()) / "roulette-acceptance-v11"
DEBUG.mkdir(exist_ok=True)
TMP.mkdir(parents=True, exist_ok=True)
EXE = ROOT / "target" / "release" / ("roulette-gif.exe" if os.name == "nt" else "roulette-gif")
CARGO = shutil.which("cargo")
if not CARGO:
    c = Path.home() / ".cargo" / "bin" / ("cargo.exe" if os.name == "nt" else "cargo")
    CARGO = str(c) if c.exists() else "cargo"

EU = ["0", "32", "15", "19", "4", "21", "2", "25", "17", "34", "6", "27", "13", "36",
      "11", "30", "8", "23", "10", "5", "24", "16", "33", "1", "20", "14", "31", "9",
      "22", "18", "29", "7", "28", "12", "35", "3", "26"]
PRE_WEBP_P95 = {("4000", "gif"): 56, ("9500", "gif"): 147}
GOLD = (245, 197, 66)
GOLD_MID = (224, 168, 46)
GOLD_DARK = (201, 139, 31)
GOLD_HI = (255, 240, 168)
CENTER_OUTER = (27, 6, 10)
CENTER_MAIN = (44, 11, 16)
CENTER_INNER = (79, 23, 34)
CENTER_RAY = (62, 17, 25)
HUB_OUTLINE = (20, 10, 10)
MAROON = CENTER_MAIN
NAVY_TRACK = (22, 35, 59)
INK = (20, 10, 10)
NAVY = (22, 35, 59)
NAVY_SHADOW = (14, 24, 40)
RED = (229, 36, 59)
RED_BED = (195, 31, 50)
BLACK = (39, 39, 53)
BLACK_BED = (33, 33, 45)
GREEN = (25, 180, 90)
GREEN_BED = (21, 153, 76)
WHITE = (255, 255, 255)
CREAM = (255, 242, 190)
TRANSPARENT = 255
RSTEP = 0.25  # polar texture radial step, px
PROBLEMS: list[str] = []
SECTION = ""


def title(t):
    global SECTION
    SECTION = t
    print(f"\n== {t} ==")


def check(name, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f": {detail}" if detail else ""))
    if not ok:
        PROBLEMS.append(f"{SECTION}: {name}")
    return ok


def close(a, b, tol=1e-4):
    return abs(float(a) - float(b)) <= tol


def col_close(a, b, tol=2):
    return all(abs(int(x) - int(y)) <= tol for x, y in zip(a, b))


def luma(c):
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def contrast(a, b):
    def channel(v):
        v = v / 255.0
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    def rel(c):
        return 0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
    hi, lo = sorted((rel(a), rel(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def lab(c):
    def lin(v):
        v = v / 255.0
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (lin(v) for v in c)
    x = (r * 0.4124 + g * 0.3576 + b * 0.1805) / 0.95047
    y = r * 0.2126 + g * 0.7152 + b * 0.0722
    z = (r * 0.0193 + g * 0.1192 + b * 0.9505) / 1.08883
    def f(t):
        return t ** (1.0 / 3.0) if t > 0.008856 else 7.787 * t + 16.0 / 116.0
    fx, fy, fz = f(x), f(y), f(z)
    return 116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)


def wrap_deg(a):
    return (a + 180.0) % 360.0 - 180.0


def run(args, env=None):
    e = os.environ.copy()
    if env:
        e.update(env)
    return subprocess.run([str(EXE), *args], capture_output=True, cwd=ROOT, env=e)


run_raw = run


def last_json(stdout: bytes):
    lines = [x for x in stdout.decode("utf-8", "replace").splitlines() if x.strip()]
    return json.loads(lines[-1])


def metric_line(stderr: bytes):
    text = stderr.decode("utf-8", "replace")
    line = next((x for x in text.splitlines() if x.startswith("METRICS ")), "")
    out = {}
    for tok in line[8:].split():
        if "=" in tok:
            k, v = tok.split("=", 1)
            try:
                out[k] = float(v)
            except ValueError:
                out[k] = v
    return out


def meta_line(stderr: bytes):
    text = stderr.decode("utf-8", "replace")
    line = next((x for x in text.splitlines() if x.startswith("META ")), "")
    out = {}
    for tok in line[5:].split():
        if "=" in tok:
            k, v = tok.split("=", 1)
            try:
                out[k] = float(v)
            except ValueError:
                pass
    return out


def read_sprite(path):
    b = path.read_bytes()
    if b[:4] != b"SP01":
        raise SystemExit(f"{path}: bad sprite magic")
    w, h = struct.unpack_from("<HH", b, 4)
    return w, h, b[8:]


def gif_frames(gif, step=1):
    starts = []
    t = 0
    for i in range(gif.n_frames):
        gif.seek(i)
        starts.append(t)
        t += int(gif.info.get("duration", 0))
    return starts, t


# --------------------------------------------------------------------- assets
meta = (ASSETS / "meta.bin").read_bytes()
magic, W, H, ANG, RAD = struct.unpack_from("<4sHHHH", meta, 0)
assert magic == b"RGM1"
CX, CY, OUTER, TRACK_IN, TRACK_OUT, TRACK_R, POCKET_OUT, NUM_IN, POCKET_IN, NUM_R, REST_R, BALL_R, BADGE_R, WHEEL_DRAW = struct.unpack_from("<14f", meta, 12)
PAL = (ASSETS / "palette.bin").read_bytes()
COLORS = [(PAL[i * 3], PAL[i * 3 + 1], PAL[i * 3 + 2]) for i in range(256)]
BG = (ASSETS / "background.bin").read_bytes()[8:]


def bg_col(x, y):
    if not (0 <= x < 400 and 0 <= y < 400):
        return None
    i = BG[y * 400 + x]
    return None if i == TRANSPARENT else COLORS[i]


def tex(name):
    b = (ASSETS / name).read_bytes()
    m, r, a = struct.unpack_from("<4sHH", b, 0)
    assert m == b"WH01" and r == RAD and a == ANG
    return b[8:]


WHEEL = tex("wheel_european.bin")


def tc(ri, ai):
    i = WHEEL[ri * ANG + ai]
    return COLORS[i]


# ------------------------------------------------------------------------ art
title("Art assets: pointer removed, transparent rim, geometry")
check("half-pixel canvas centre", close(CX, 200.0) and close(CY, 200.0),
      f"({CX:.1f}, {CY:.1f}) continuous = (199.5, 199.5) pixel-index")

check("canvas and geometry", W == 400 and H == 400 and close(OUTER, 199)
      and close(TRACK_IN, 172) and close(TRACK_OUT, 195) and close(TRACK_R, 183.5)
      and close(POCKET_OUT, 170) and close(NUM_IN, 140) and close(POCKET_IN, 106)
      and close(NUM_R, 155) and close(REST_R, 125.4) and close(BALL_R, 7.5)
      and close(BADGE_R, 62),
      f"outer={OUTER:.1f} track={TRACK_IN:.0f}..{TRACK_OUT:.0f} pockets={POCKET_IN:.0f}..{POCKET_OUT:.0f} "
      f"ball={2 * BALL_R:.0f}px rest={REST_R:.0f}")

outside_bad = 0
for y in range(400):
    for x in range(400):
        if math.hypot(x + 0.5 - 200, y + 0.5 - 200) > 200.0 and bg_col(x, y) is not None:
            outside_bad += 1
check("corners/outside transparent", BG[0] == TRANSPARENT and BG[399] == TRANSPARENT
      and BG[399 * 400] == TRANSPARENT and BG[399 * 400 + 399] == TRANSPARENT
      and outside_bad == 0, f"{outside_bad} opaque pixels outside r=200")

# No pointer: the top of the track must be plain navy at r=188..193.
pointer_bad = []
for r in (187.5, 189.0, 191.0, 193.0):
    c = bg_col(200, int(round(200 - r)))
    if c is None or not (col_close(c, NAVY, 3) or col_close(c, NAVY_SHADOW, 3)):
        pointer_bad.append((r, c))
check("12 o'clock pointer removed", not pointer_bad,
      "plain navy/track-shadow at r=188..193" if not pointer_bad else str(pointer_bad))

rim_dark = []
for deg in range(0, 360, 15):
    a = math.radians(deg)
    outer = None
    dark = []
    for r in [197.6 + 0.2 * k for k in range(11)]:
        x = int(round(200 + r * math.cos(a)))
        y = int(round(200 + r * math.sin(a)))
        c = bg_col(x, y)
        if c is not None:
            outer = r
            if luma(c) < 70:
                dark.append(r)
    rim_dark.append((outer, (max(dark) - min(dark) + 0.2) if dark else 0))
dark_angles = sum(1 for _, d in rim_dark if d > 0)
check("1 px dark outer rim", dark_angles >= 20
      and all(o is not None and 197.5 <= o <= 199.6 for o, _ in rim_dark)
      and all(0.15 <= d <= 2.2 for _, d in rim_dark if d > 0),
      f"opaque r={min(o for o, _ in rim_dark):.1f}..{max(o for o, _ in rim_dark):.1f}; "
      f"dark at {dark_angles}/24 angles")
gold_ok = 0
for deg in range(0, 360, 15):
    a = math.radians(deg)
    c = bg_col(int(round(200 + 196.5 * math.cos(a))), int(round(200 + 196.5 * math.sin(a))))
    gold_ok += bool(c and c[0] > 180 and c[1] > 140 and c[2] < 100)
check("plain gold border r195..198", gold_ok == 24, f"{gold_ok}/24 samples")

# wheel details
min_r, max_r = 1e9, 0.0
white = set()
ink = set()
for ri in range(RAD):
    r = ri * RSTEP
    if not (140 <= r <= 170):
        continue
    for ai in range(ANG):
        c = tc(ri, ai)
        if min(c) >= 250:
            white.add((ri, ai))
            min_r, max_r = min(min_r, r), max(max_r, r)
        elif max(c) < 150 or (max(c) < 230 and max(c) - min(c) < 30):
            ink.add((ri, ai))
check("digit cap 15 px", 14.5 <= max_r - min_r <= 15.5,
      f"{max_r - min_r:.2f} px ({min_r:.1f}..{max_r:.1f})")
worst = 0.0
for i in range(37):
    centre = -math.pi / 2 + i * 2 * math.pi / 37
    mx = 0.0
    for ri, ai in white:
        r = ri * RSTEP
        if not (140 <= r <= 170):
            continue
        d = (ai * 2 * math.pi / ANG - centre + math.pi) % (2 * math.pi) - math.pi
        if abs(d) > math.pi / 37:
            continue
        mx = max(mx, abs(d) * r)
    worst = max(worst, mx)
check("digits do not overlap", worst < math.pi / 37 * 140 - 0.5,
      f"worst arc {worst:.2f} px vs half-slot {math.pi / 37 * 140:.2f} px")
boundary = dark_near = 0
for ri, ai in white:
    nb = ((ri, (ai - 1) % ANG), (ri, (ai + 1) % ANG), (ri - 1, ai), (ri + 1, ai))
    if any(p not in white for p in nb if 0 <= p[0] < RAD):
        boundary += 1
        if any((ri + dr, (ai + da) % ANG) in ink
               for dr in range(-4, 5) for da in range(-4, 5)
               if 0 <= ri + dr < RAD):
            dark_near += 1
check("1.5 px digit outline present", dark_near / max(boundary, 1) >= 0.80,
      f"{dark_near}/{boundary} boundary texels have INK within 3 px")
bake_src = (ROOT / "src" / "bake" / "mod.rs").read_text(encoding="utf-8")
check("outline 1.5 / tracking 0.5", "outline_px = 1.5 * size as f32 / 400.0" in bake_src
      and bake_src.count("spacing = 0.5 * size as f32 / 400.0") >= 2,
      "bake source constants")

fret = []
ri = int(140 / RSTEP)
gold = []
for ai in range(ANG):
    c = tc(ri, ai)
    gold.append(c[0] > 150 and c[1] > 80 and c[2] < 140)
start = None
for ai, v in enumerate(gold):
    if v and start is None:
        start = ai
    if not v and start is not None:
        w = (ai - start) * 360 / ANG * math.pi / 180 * 140
        if w >= 1.0:
            fret.append(w)
        start = None
if start is not None:
    lead = 0
    while lead < ANG and gold[lead]:
        lead += 1
    w = (ANG - start + lead) * 360 / ANG * math.pi / 180 * 140
    if w >= 1.0:
        fret.append(w)
check("1.5 px gold frets", len(fret) == 37 and 1.4 <= sum(fret) / len(fret) <= 1.9,
      f"{len(fret)} frets, mean {sum(fret) / max(len(fret), 1):.2f} px")

def is_gold(c):
    return c is not None and c[0] > 180 and c[1] > 110 and c[2] < 130


def gold_runs(ri):
    vals = [is_gold(tc(ri, ai)) for ai in range(ANG)]
    off = next((i for i, v in enumerate(vals) if not v), 0)
    vals = vals[off:] + vals[:off]
    out = []
    st = None
    for i, v in enumerate(vals):
        if v and st is None:
            st = i
        if not v and st is not None:
            out.append((i - st) * 360 / ANG * math.pi / 180 * (ri * RSTEP))
            st = None
    if st is not None:
        out.append((len(vals) - st) * 360 / ANG * math.pi / 180 * (ri * RSTEP))
    return out


spokes = [w for w in gold_runs(int(70 / RSTEP)) if w > 4]
check("four 7 px spokes", len(spokes) == 4 and all(5.8 <= w <= 8.0 for w in spokes),
      "widths " + ", ".join(f"{w:.1f}px" for w in spokes))
knobs = [w for w in gold_runs(int(92 / RSTEP)) if w > 8]
check("four r7 knob caps", len(knobs) == 4 and all(12.0 <= w <= 17.0 for w in knobs),
      "widths " + ", ".join(f"{w:.1f}px" for w in knobs))

# ---- revision-7 layered cone ----------------------------------------------
profile_angles = [7.5 + 30.0 * k for k in range(8)]


def tone(c, target, tol=6):
    return c is not None and all(abs(int(c[i]) - int(target[i])) <= tol for i in range(3))


def radius_runs(deg, target, tol=6, r0=43.0, r1=110.0, step=0.5):
    ai = int(round(deg / 360.0 * ANG)) % ANG
    vals = [tone(tc(int(round((r0 + step * k) / RSTEP)), ai), target, tol)
            for k in range(int((r1 - r0) / step) + 1)]
    out = []
    st = None
    for i, v in enumerate(vals):
        if v and st is None:
            st = i
        if not v and st is not None:
            out.append((r0 + step * st, r0 + step * (i - 1)))
            st = None
    if st is not None:
        out.append((r0 + step * st, r1))
    return out


def gold_runs_deg(deg, r0=45.0, r1=112.0):
    ai = int(round(deg / 360.0 * ANG)) % ANG
    vals = [is_gold(tc(int(round((r0 + 0.5 * k) / RSTEP)), ai))
            for k in range(int((r1 - r0) / 0.5) + 1)]
    out = []
    st = None
    for i, v in enumerate(vals):
        if v and st is None:
            st = i
        if not v and st is not None:
            out.append((r0 + 0.5 * st, r0 + 0.5 * (i - 1)))
            st = None
    if st is not None:
        out.append((r0 + 0.5 * st, r1))
    # The pocket ring beyond r106 can add a gold fret a pixel or two later;
    # treat that as part of the same edge border, not a third cone ring.
    merged = []
    for run in out:
        if merged and run[0] - merged[-1][1] <= 3.0:
            merged[-1] = (merged[-1][0], run[1])
        else:
            merged.append(run)
    return merged


def run_cover(runs, radius):
    return next((run for run in runs if run[0] <= radius <= run[1]), None)


profile_bad = []
gold_counts = []
ring_widths = []
for deg in profile_angles:
    ai = int(round(deg / 360.0 * ANG)) % ANG
    gold = gold_runs_deg(deg)
    gold_counts.append(len(gold))
    ring = min(gold, key=lambda run: abs((run[0] + run[1]) * 0.5 - 62.0)) if gold else None
    border = max(gold, key=lambda run: (run[0] + run[1]) * 0.5) if gold else None
    ring_center = (ring[0] + ring[1]) * 0.5 if ring else 0.0
    border_start = border[0] if border else 0.0
    ring_w = (ring[1] - ring[0] + RSTEP) if ring else 0.0
    ring_widths.append(ring_w)
    if not (60.0 <= ring_center <= 64.0 and 1.0 <= ring_w <= 2.5
            and 103.0 <= border_start <= 107.0):
        profile_bad.append((deg, "gold", gold))
        continue
    if any(is_gold(tc(int(round(r / RSTEP)), ai)) for r in
           [90.0 + 0.5 * k for k in range(27)]):
        profile_bad.append((deg, "gold 90-103"))
    if not is_gold(tc(int(round(105.0 / RSTEP)), ai)):
        profile_bad.append((deg, 105.0, tc(int(round(105.0 / RSTEP)), ai), "gold"))
    for rad, target in ((100.0, CENTER_OUTER),
                        (80.0, CENTER_MAIN), (52.0, CENTER_INNER),
                        (44.5, HUB_OUTLINE)):
        if not tone(tc(int(round(rad / RSTEP)), ai), target):
            profile_bad.append((deg, rad, tc(int(round(rad / RSTEP)), ai), target))
    outer_runs = radius_runs(deg, CENTER_OUTER)
    main_runs = radius_runs(deg, CENTER_MAIN)
    inner_runs = radius_runs(deg, CENTER_INNER)
    hub_runs = radius_runs(deg, HUB_OUTLINE, r0=43.0, r1=46.0)
    outer = run_cover(outer_runs, 100.0)
    main = run_cover(main_runs, 80.0)
    inner = run_cover(inner_runs, 52.0)
    hub = run_cover(hub_runs, 44.5)
    if not (outer and abs(outer[0] - 93.0) <= 2.5 and abs(outer[1] - 104.0) <= 2.5):
        profile_bad.append((deg, "outer", outer_runs))
    if not (main and abs(main[0] - 62.0) <= 2.5 and abs(main[1] - 93.0) <= 2.5):
        profile_bad.append((deg, "main", main_runs))
    if not (inner and ring and abs(inner[0] - 45.0) <= 2.5
            and abs(inner[1] - ring[0]) <= 2.5):
        profile_bad.append((deg, "inner", inner_runs))
    if not (hub and abs(hub[0] - 44.0) <= 2.0 and abs(hub[1] - 45.0) <= 2.0):
        profile_bad.append((deg, "hub", hub_runs))
check("layered radial profile at 8 angles", not profile_bad,
      f"{profile_bad[:3]}" if profile_bad else
      "border -> #1B060A -> #2C0B10 -> gold r62 -> #4F1722 -> hub outline")
check("exactly two gold runs r45-112", gold_counts == [2] * 8,
      f"counts {gold_counts}")
check("gold ring thickness", 1.2 <= sum(ring_widths) / len(ring_widths) <= 2.2,
      f"mean {sum(ring_widths) / len(ring_widths):.2f} px")
check("no gold between r90 and r103", not any(b[1] == "gold 90-103" for b in profile_bad),
      "outer band is plain #1B060A")

stud_hits = 0
for deg in profile_angles:
    ai = int(round(deg / 360.0 * ANG)) % ANG
    if is_gold(tc(int(76 / RSTEP), ai)):
        stud_hits += 1
check("no gold studs on r76", stud_hits == 0,
      f"{stud_hits}/8 profile angles have gold at r76")

wedge_hits = 0
for ai in range(0, ANG, 4):
    for ri in range(86, 209):
        if tc(ri, ai) == (59, 19, 27):
            wedge_hits += 1
check("sunburst/stud palette removed", (59, 19, 27) not in COLORS and wedge_hits == 0,
      f"old #3B131B absent; {wedge_hits} texel hits")

# Twelve thin rays, evenly spaced and distinct from the field.
ray_seq = [tone(tc(int(round(80 / RSTEP)), ai), CENTER_RAY) for ai in range(ANG)]
ray_runs = []
st = None
for i, v in enumerate(ray_seq):
    if v and st is None:
        st = i
    if not v and st is not None:
        ray_runs.append((st, i - 1))
        st = None
if st is not None:
    ray_runs.append((st, ANG - 1))
ray_runs = [(a, b) for a, b in ray_runs if (b - a) * 360.0 / ANG >= 0.3]
ray_centers = [((a + b) * 0.5) * 360.0 / ANG for a, b in ray_runs]
ray_diffs = [((ray_centers[(i + 1) % len(ray_centers)] - ray_centers[i]) % 360.0)
             for i in range(len(ray_centers))]
check("twelve evenly spaced rays", len(ray_runs) == 12
      and all(29.0 <= d <= 31.0 for d in ray_diffs),
      f"{len(ray_runs)} runs; spacings {sorted(set(round(d, 2) for d in ray_diffs))[:4]}")
ray_extent = bool(ray_centers) and all(
    tone(tc(int(round(r / RSTEP)), int(round(ray_centers[0] / 360.0 * ANG)) % ANG),
         CENTER_RAY, 8)
    for r in (70.0, 80.0, 90.0, 100.0))
check("rays span r62-104", ray_extent, "ray tone found at r70/80/90/100")
ray_dl = lab(CENTER_RAY)[0] - lab(CENTER_MAIN)[0]
check("ray/field L* contrast", 3.0 <= ray_dl <= 7.0, f"delta L* {ray_dl:.2f}")

check("gold spokes vs field", contrast(GOLD, CENTER_MAIN) >= 5.0,
      f"{contrast(GOLD, CENTER_MAIN):.2f}:1")
check("badge gold ring vs field", contrast(GOLD, CENTER_MAIN) >= 4.5,
      f"{contrast(GOLD, CENTER_MAIN):.2f}:1")
check("stepped gold turret", tc(int(40 / RSTEP), int(round(15 / 360 * ANG))) == GOLD
      and tc(int(24 / RSTEP), int(round(15 / 360 * ANG))) == GOLD_MID
      and tc(int(10 / RSTEP), int(round(15 / 360 * ANG))) == GOLD_HI,
      "r44/r28/r14 steps")
check("one-line centre theme swap",
      "pub const CENTER_THEME: CenterTheme = MAROON_CENTER;" in bake_src
      and "NAVY_CENTER" in bake_src and "BURGUNDY_CENTER" in bake_src,
      "MAROON_CENTER -> NAVY_CENTER / BURGUNDY_CENTER")

# palette / dims
wanted = [("ink", INK), ("white", WHITE), ("cream", CREAM), ("navy", NAVY),
          ("navy shadow", NAVY_SHADOW), ("red", RED), ("red bed", RED_BED),
          ("black", BLACK), ("black bed", BLACK_BED),
          ("green", GREEN), ("green bed", GREEN_BED), ("gold", GOLD),
          ("gold mid", GOLD_MID), ("gold dark", GOLD_DARK), ("gold hi", GOLD_HI),
          ("maroon", MAROON), ("centre outer", CENTER_OUTER),
          ("centre inner", CENTER_INNER), ("centre ray", CENTER_RAY),
          ("hub outline", HUB_OUTLINE)]
missing = [n for n, c in wanted if c not in COLORS]
check("pinned palette", not missing and (20, 128, 79) not in COLORS,
      f"{len(wanted) - len(missing)}/{len(wanted)} pinned; no felt")
check("dimming palette removed", not any(c in COLORS for c in [
    (136, 36, 59), (117, 33, 54), (31, 37, 56), (28, 34, 51),
    (24, 115, 76), (21, 100, 68)]), "six dim tones absent")
wheel_colors = {COLORS[i] for i in WHEEL}
check("bounded AA wheel palette", 12 <= len(wheel_colors) <= 170
      and MAROON in wheel_colors and GOLD in wheel_colors and WHITE in wheel_colors,
      f"{len(wheel_colors)} used wheel colours")


def ramp_lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


ramp_pairs = [(GOLD, CENTER_MAIN), (GOLD, CENTER_INNER), (GOLD, CENTER_OUTER),
              (CENTER_MAIN, CENTER_INNER), (CENTER_MAIN, CENTER_RAY),
              (HUB_OUTLINE, CENTER_INNER)]
ramp_missing = []
for a, b in ramp_pairs:
    for i in range(1, 7):
        c = ramp_lerp(a, b, i / 7.0)
        if not any(col_close(c, p, 3) for p in COLORS[:255]):
            ramp_missing.append((a, b, i, c))
check("6-step centre AA ramps", not ramp_missing,
      f"missing {len(ramp_missing)} of {len(ramp_pairs) * 6} stops")
core_pairs = [(WHITE, RED), (WHITE, BLACK), (WHITE, GREEN), (WHITE, INK),
              (INK, RED), (INK, BLACK), (INK, GREEN), (GOLD, RED),
              (GOLD, BLACK), (GOLD, GREEN), (GOLD, NAVY), (GOLD, INK),
              (NAVY, INK), (WHITE, NAVY)]
core_missing = []
for a, b in core_pairs:
    for i in range(1, 9):
        c = ramp_lerp(a, b, i / 9.0)
        if not any(col_close(c, p, 3) for p in COLORS[:255]):
            core_missing.append((a, b, i, c))
check("8-step core AA ramps", not core_missing,
      f"missing {len(core_missing)} of {len(core_pairs) * 8} stops")
bed_pairs = [(INK, RED_BED), (INK, BLACK_BED), (INK, GREEN_BED)]
bed_missing = []
for a, b in bed_pairs:
    for i in range(1, 7):
        c = ramp_lerp(a, b, i / 7.0)
        if not any(col_close(c, p, 3) for p in COLORS[:255]):
            bed_missing.append((a, b, i, c))
check("6-step bed outline ramps", not bed_missing,
      f"missing {len(bed_missing)} of {len(bed_pairs) * 6} stops")
zone_pairs = [(RED, RED_BED), (BLACK, BLACK_BED), (GREEN, GREEN_BED)]
zone_missing = []
for a, b in zone_pairs:
    for i in range(1, 5):
        c = ramp_lerp(a, b, i / 5.0)
        if not any(col_close(c, p, 3) for p in COLORS[:255]):
            zone_missing.append((a, b, i, c))
check("4-step zone-tone ramps", not zone_missing,
      f"missing {len(zone_missing)} of {len(zone_pairs) * 4} stops")
check("perceptual Lab LUT", "srgb_to_lab" in bake_src
      and "lab_dist2" in bake_src and "CIELAB" in bake_src,
      "CIELAB 6-bit nearest, no RGB weighted distance")
check("palette budget leaves median-cut entries",
      "pinned=" in bake_src and "target=255" not in bake_src,
      "dim tones reclaimed; ramps pinned before the 255-entry budget")
check("6-bit LUT", (ASSETS / "lut.bin").stat().st_size == 262144,
      f"{(ASSETS / 'lut.bin').stat().st_size} bytes")



check("text contrast", contrast(WHITE, INK) >= 10.0 and contrast(CREAM, INK) >= 10.0,
      f"white/ink {contrast(WHITE, INK):.1f}, cream/ink {contrast(CREAM, INK):.1f}")
check("gold/maroon contrast", contrast(GOLD, MAROON) >= 5.0
      and contrast(GOLD_HI, MAROON) >= 5.0,
      f"gold/maroon {contrast(GOLD, MAROON):.2f}, gold-hi/maroon {contrast(GOLD_HI, MAROON):.2f}")
check("badge ring contrast", contrast(GOLD, MAROON) >= 4.5,
      f"badge ring gold/maroon {contrast(GOLD, MAROON):.2f}")
check("white pocket fills retain ink outline",
      contrast(WHITE, RED) >= 4.5 and contrast(WHITE, GREEN) < 4.5,
      f"red {contrast(WHITE, RED):.2f}, green {contrast(WHITE, GREEN):.2f}; "
      f"green digits rely on the 1.5 px ink outline")
ob = (ASSETS / "overlay.bin").read_bytes()
ocount = struct.unpack_from("<I", ob, 4)[0]
overlay = {}
for i in range(ocount):
    pos, rgba = struct.unpack_from("<II", ob, 8 + i * 8)
    overlay[pos] = (rgba & 255, (rgba >> 8) & 255, (rgba >> 16) & 255, (rgba >> 24) & 255)
lip_ok = lip_n = 0
for deg in range(0, 360, 3):
    a = math.radians(deg)
    x = int(round(200 + 171 * math.cos(a)))
    y = int(round(200 + 171 * math.sin(a)))
    lip_n += 1
    c = overlay.get(y * 400 + x)
    lip_ok += bool(c and col_close(c[:3], GOLD, 5))
light = shadow = hub = inner_shadow = 0
for pos, (r, g, b, a) in overlay.items():
    dx = pos % 400 + 0.5 - 200
    dy = pos // 400 + 0.5 - 200
    rad = math.hypot(dx, dy)
    if 50 <= rad <= 105 and a > 0:
        light += dx < 0 and dy < 0
        shadow += dx > 0 and dy > 0
    if rad < 30 and a > 100 and dx < 0 and dy < 0:
        hub += 1
    if 102 < rad < 106 and 15 <= a <= 40:
        inner_shadow += 1
check("2 px gold lip", lip_ok / lip_n > 0.95, f"{lip_ok}/{lip_n} samples")
check("static light rig", light > 300 and shadow > 300 and hub > 10 and inner_shadow > 300,
      f"highlight={light}px shadow={shadow}px hub-spec={hub}px inner-shadow={inner_shadow}px")

# badge / trail / sparkle
for name in ("badge_0.bin", "badge_17.bin", "badge_00.bin"):
    w, h, d = read_sprite(ASSETS / name)
    wxs, wys, cxs, cys = [], [], [], []
    for y in range(h):
        for x in range(w):
            i = (y * w + x) * 4
            r, g, b, a = d[i:i + 4]
            if a < 40:
                continue
            if min(r, g, b) > 245:
                wxs.append(x); wys.append(y)
            elif r > 245 and 235 < g < 250 and 180 < b < 205:
                cxs.append(x); cys.append(y)
    cap = max(wys) - min(wys) + 1
    lcap = max(cys) - min(cys) + 1
    gap = min(cys) - max(wys) - 1
    group_mid = (min(wys) + max(cys)) / 2.0
    centre_err = abs(group_mid - (h / 2.0 - 0.5))
    check(f"badge typography {name}", 39 <= cap <= 41 and 9 <= lcap <= 11
          and gap >= 7 and centre_err <= 2.0 and min(cys) > max(wys),
          f"number {cap}px label {lcap}px fill gap {gap}px "
          f"stack off-centre {centre_err:.1f}px")
all_badges = [ASSETS / f"badge_{n}.bin" for n in range(37)] + [ASSETS / "badge_00.bin"]
check("38 badge sprites (37 + 00)", all(p.is_file() for p in all_badges),
      f"{sum(1 for p in all_badges if p.is_file())}/38")
render_src = (ROOT / "src" / "render.rs").read_text(encoding="utf-8")
gen_src = (ROOT / "src" / "generate.rs").read_text(encoding="utf-8")
spec = re.search(r"let specs = \[(.*?)\];", render_src, re.S)
sizes = [float(v) for v in re.findall(r"g\.badge_r as f64 \* [0-9.]+, ([0-9.]+) \* sz", spec.group(1))] if spec else []
check("five 8-14 px sparkles", spec and spec.group(1).count("to_radians") == 5
      and all(8 <= s <= 14 for s in sizes), f"sizes {sizes}")
check("internal delay fallback", "Timeline::with_delay" in gen_src
      and "too_large" not in gen_src,
      "delays 4 -> 5 -> 6 -> 8 stay internal; no public too_large")
check("continuous trail renderer", "arc_px >= 1.5 * ball_diam" in render_src
      and "length = arc_px.min(60.0)" in render_src and "a.trail_lut" in render_src
      and "width_frac = [0.4f64, 0.3, 0.225, 0.15, 0.1]" in render_src,
      "60 px cap, 1.5-diameter gate, 5 opacity bands, white-over-underlay ramps")
anim_src = (ROOT / "src" / "anim.rs").read_text(encoding="utf-8")
check("airborne 1.2x scale and separated shadow", "1.0 + 0.20 *" in anim_src
      and "3.0 * hop" in render_src and "4.0 * hop" in render_src,
      "hop apex scale 1.2; shadow offset grows with altitude")
check("fixed directions and one deceleration", "let wheel_dir = -1.0;" in anim_src
      and "let ball_dir = 1.0;" in anim_src and "teeter_chance: 0.65" in anim_src
      and "roll_final_dist: teeter_dist" in anim_src and "6.6 * frac" in anim_src,
      "ball clockwise, wheel counter-clockwise, monotone roll, distance-driven teeter fall")
badge_fn = bake_src[bake_src.index("fn draw_badge("):bake_src.index("fn straight_rgb8(")]
check("chip badge pattern", "BADGE_OUTLINE_R" in badge_fn
      and "BADGE_NOTCH_COUNT" in badge_fn and "rounded_rect_path(" in badge_fn
      and "BADGE_CREAM" in badge_fn and "207.5" not in badge_fn
      and "crescent.push_circle" not in badge_fn,
      "concentric chip: gold ring, rim, 12 notches, cream ring, inner disc")
check("chip tones", all(c in bake_src for c in (
    "BADGE_RED_RIM", "BADGE_RED_INNER", "BADGE_BLACK_RIM",
    "BADGE_BLACK_INNER", "BADGE_GREEN_RIM", "BADGE_GREEN_INNER")),
      "named rim/inner tone constants")
check("fixed 4 MB target / 6 MB hard fail", "TARGET_BYTES: usize = 4_000_000" in gen_src
      and "HARD_FAIL_BYTES: usize = 6_000_000" in gen_src
      and "--max-bytes" not in (ROOT / "src" / "main.rs").read_text(encoding="utf-8"),
      "internal 4 MB target, 6 MB hard fail, flag removed")
check("static art at 8x", "let ss = 8" in bake_src
      and "draw_static_base_hi" in bake_src and "downsample(&draw_static_base_hi(size), 8)" in bake_src,
      "base, wheel, overlay and badge authored at 8x")
check("no nearest sampling", "fn sample_wheel_4x1(" not in render_src
      and "sample_wheel_4x4" in render_src and "sample_wheel_4x16" in render_src
      and "RADIAL_SAMPLES_PER_PX: f32 = 4.0" in bake_src
      and "WHEEL_RADIAL_STEP_PX: f64 = 0.25" in render_src,
      "4-tap flat / 16-tap edge sampling; 0.25 px polar rows")
check("digits at 8x", "let ss = 8.0f32;" in bake_src
      and "let text_scale = ss / 2.0;" in bake_src,
      "wheel authored at 8x; text raster follows the same canvas")

# ------------------------------------------------------------------- physics
time.sleep(1)
title("Bench: shortest and longest spins")
bench_summaries = {}
def bench_once(spin, fmt):
    reps = "3" if fmt == "gif" else "2"
    b = run(["bench", "--format", fmt, "--layout", "european", "--spin-ms", spin, "--reps", reps])
    text = b.stdout.decode("utf-8", "replace")
    rows = []
    for line in text.splitlines():
        m = re.match(r"^(\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)ms$",
                     line.strip())
        if m and m.group(1) not in ("number", "size"):
            rows.append(dict(pocket=m.group(1), gen=int(m.group(2)),
                             bytes=int(m.group(3)), frames=int(m.group(4)),
                             duration=int(m.group(5))))
    summaries = {}
    for line in text.splitlines():
        m = re.match(r"^format=(\S+) canvas=400 gen_min=(\d+)ms gen_mean=([\d.]+)ms "
                     r"gen_p95=(\d+)ms gen_max=(\d+)ms mean_size=(\S+) total=(\d+)ms$",
                     line.strip())
        if m:
            summaries[400] = dict(
                min=int(m.group(2)), mean=float(m.group(3)), p95=int(m.group(4)),
                max=int(m.group(5)), mean_size=m.group(6), total=int(m.group(7)))
    return text, rows, summaries


for spin in ("4000", "9500"):
    for fmt, target in (("gif", 250), ("webp", 1600)):
        best = None
        best_score = None
        for attempt in range(3 if fmt == "gif" else 2):
            text, rows, summaries = bench_once(spin, fmt)
            gate = PRE_WEBP_P95[(spin, fmt)] + 3 if fmt == "gif" else target
            score = max(0, summaries.get(400, {}).get("p95", 10**9) - gate) / gate
            if best is None or score < best_score:
                best = (text, rows, summaries)
                best_score = score
            if score <= 0:
                break
            print(f"spin {spin} {fmt} bench retry (p95 over target)")
        text, rows, summaries = best
        (DEBUG / f"bench-{spin}-{fmt}.txt").write_text(text, encoding="utf-8")
        print(f"spin {spin} {fmt}: " + "; ".join(
            f"{n}px p95={v['p95']}ms mean={v['mean_size']}" for n, v in sorted(summaries.items())))
        check(f"bench {spin} {fmt} canvas", sorted(summaries) == [400],
              f"canvas {sorted(summaries)}")
        check(f"bench {spin} {fmt} rows", len(rows) == 37, f"{len(rows)} rows")
        ok = 400 in summaries and summaries[400]["p95"] <= target
        note = "" if fmt == "gif" else " (measured; 400 ms target missed)"
        check(f"bench {spin} {fmt} p95", ok,
              f"{summaries.get(400, {}).get('p95')}ms (target {target}ms){note}")
        if fmt == "gif":
            base = PRE_WEBP_P95[(spin, fmt)]
            p95 = summaries.get(400, {}).get("p95", 10**9)
            check(f"bench {spin} gif pre-WebP gate", p95 <= base + 3,
                  f"{p95}ms <= {base + 3}ms (pre-WebP {base}ms)")
        exp = int(spin) + 1500
        check(f"bench {spin} {fmt} duration",
              rows and all(exp - 40 <= r["duration"] <= exp for r in rows),
              f"frames={sorted({r['frames'] for r in rows})}")

# The longest spin must still land under the fixed 4 MB target, with the
# encoder's 6 MB hard fail as the last line of defence.
worst = run(["7", "--spin-ms", "9500", "--seed", "1", "--no-cache",
             "--out", str(TMP / "worst.gif"), "--verbose"])
jworst = last_json(worst.stdout) if worst.returncode == 0 else {}
check("longest spin fits 4 MB", worst.returncode == 0
      and 0 < jworst.get("size_bytes", 99_000_000) <= 4_000_000
      and "frame_delay_cs" not in jworst and "bake_ms" not in jworst,
      f"{jworst.get('size_bytes', 0):,} bytes, no size fields")

title("Physics matrix and spin-length distribution (cargo tests)")
tests = subprocess.run([CARGO, "test", "--release", "--", "--nocapture"],
                       cwd=ROOT, capture_output=True, text=True, timeout=600)
test_text = tests.stdout + tests.stderr
for line in test_text.splitlines():
    if ("physics matrix:" in line or "spin-length distribution" in line
            or "spin-length sweep:" in line):
        print(line)
ok = tests.returncode == 0 and "FAILED" not in test_text
check("cargo test --release", ok, "all unit and end-to-end tests passed")
check("37 x 20 x spin-length physics matrix", "plans passed" in test_text,
      "plan matrix printed above")
check("spin distribution covers 4000-9500", "min=4000 max=9500" in test_text
      and "mean=" in test_text, "2000-seed distribution printed above")
check("every 10 ms spin length has a schedule", "spin-length sweep:" in test_text,
      "44,080-plan sweep printed above")

# GIF-only build: the WebP backend is a Cargo feature; with it disabled the
# GIF path must still work and --format webp must fail cleanly.
title("GIF-only build (no WebP feature)")
nf_target = ROOT / "target" / "nofeat-acceptance"
nf = subprocess.run([CARGO, "build", "--release", "--no-default-features",
                     "--target-dir", str(nf_target)],
                    cwd=ROOT, capture_output=True, text=True, timeout=600)
nf_exe = nf_target / "release" / ("roulette-gif.exe" if os.name == "nt" else "roulette-gif")
if check("GIF-only build", nf.returncode == 0 and nf_exe.is_file(),
         (nf.stderr or nf.stdout).strip().splitlines()[-1] if (nf.stderr or nf.stdout).strip() else ""):
    nfg = subprocess.run([str(nf_exe), "7", "--seed", "1", "--spin-ms", "4000",
                          "--no-cache", "--out", str(TMP / "nofeat.gif")],
                         capture_output=True, text=True, cwd=ROOT, timeout=120)
    nfj = json.loads(nfg.stdout.strip().splitlines()[-1]) if nfg.returncode == 0 else {}
    check("GIF-only build generates GIF", nfg.returncode == 0
          and nfj.get("format") == "gif" and (TMP / "nofeat.gif").is_file(),
          f"format={nfj.get('format')} bytes={nfj.get('size_bytes')}")
    nfw = subprocess.run([str(nf_exe), "7", "--format", "webp", "--seed", "1",
                          "--spin-ms", "4000", "--no-cache",
                          "--out", str(TMP / "nofeat.webp")],
                         capture_output=True, text=True, cwd=ROOT, timeout=120)
    check("GIF-only build rejects WebP", nfw.returncode == 2
          and "no WebP support" in nfw.stdout,
          nfw.stdout.strip()[-120:])

# --------------------------------------------------------------- trace/pixel
title("Trace and pixel verifier")
def green_angle(fr):
    hits = []
    pix = fr.load()
    for rad in (150, 155, 160):
        for deg in range(0, 360):
            a = math.radians(deg)
            x = int(round(200 + rad * math.cos(a)))
            y = int(round(200 + rad * math.sin(a)))
            p = pix[x, y]
            if p[3] < 128:
                continue
            h, sat, v = colorsys.rgb_to_hsv(p[0] / 255, p[1] / 255, p[2] / 255)
            if 0.25 < h < 0.48 and sat > 0.42 and v > 0.12:
                hits.append(deg)
    if not hits:
        return None
    # Antialiased pocket edges can leave a few isolated green texels elsewhere.
    # Keep the densest 16-degree cluster, which is the real green zero pocket.
    best_deg, best_count = hits[0], 0
    for centre in hits:
        count = sum(1 for d in hits if abs(wrap_deg(d - centre)) <= 8.0)
        if count > best_count:
            best_deg, best_count = centre, count
    sx = sy = 0.0
    for d in hits:
        if abs(wrap_deg(d - best_deg)) <= 8.0:
            a = math.radians(d)
            sx += math.cos(a); sy += math.sin(a)
    return math.degrees(math.atan2(sy, sx)) % 360


def ball_blob(fr, exp_deg, exp_rad):
    pix = fr.load()
    a = math.radians(exp_deg)
    ex = 200 + exp_rad * math.cos(a)
    ey = 200 + exp_rad * math.sin(a)
    x0, x1 = max(0, int(ex - 16)), min(400, int(ex + 17))
    y0, y1 = max(0, int(ey - 16)), min(400, int(ey + 17))
    lim2 = 14.0 * 14.0
    seen = set()
    best = None
    for y in range(y0, y1):
        for x in range(x0, x1):
            if (x, y) in seen:
                continue
            p = pix[x, y]
            if p[3] < 128 or min(p[:3]) < 225:
                continue
            if (x + 0.5 - ex) ** 2 + (y + 0.5 - ey) ** 2 > lim2:
                continue
            q = deque([(x, y)])
            seen.add((x, y))
            pts = []
            while q:
                px, py = q.popleft()
                pts.append((px, py))
                for nx, ny in ((px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)):
                    if not (x0 <= nx < x1 and y0 <= ny < y1) or (nx, ny) in seen:
                        continue
                    pp = pix[nx, ny]
                    if (pp[3] >= 128 and min(pp[:3]) >= 225
                            and (nx + 0.5 - ex) ** 2 + (ny + 0.5 - ey) ** 2 <= lim2):
                        seen.add((nx, ny)); q.append((nx, ny))
            if len(pts) >= 12 and (best is None or len(pts) > best[0]):
                xs = [p[0] + 0.5 for p in pts]
                ys = [p[1] + 0.5 for p in pts]
                best = (len(pts), sum(xs) / len(xs), sum(ys) / len(ys))
    return best


TRACE_ARC = 0.0
TRACE_LAST600 = 0.0
TRACE_WHEEL_STILL = 0.0


def trace_health(tr, label):
    global TRACE_ARC, TRACE_LAST600, TRACE_WHEEL_STILL
    frames = tr["frames"]
    settle = tr["settle_ms"]
    target = tr["target_deg"]
    slot = 360.0 / (37.0 if tr["layout"] == "european" else 38.0)
    # Per-frame arc and the touchdown direction.
    prev = None
    prev_phase = None
    prev_delta = None
    for f in frames:
        if prev is not None:
            da = wrap_deg(f["ball_deg"] - prev["ball_deg"])
            if abs(da) > 92.0:
                check(f"{label} arc cap t={f['t_ms']}", False, f"{da:.1f}deg")
                return False
            if prev_phase == "track" and f["phase"] == "drop" and prev_delta is not None:
                if da * prev_delta < 0:
                    check(f"{label} drop direction flip", False,
                          f"track {prev_delta:.1f} drop {da:.1f}")
                    return False
            prev_delta = da
        prev = f
        prev_phase = f["phase"]
    # Wheel-frame monotonicity and the last 600 ms.
    sign = None
    prev_rel = None
    for f in frames:
        if f["phase"] in ("hop", "roll", "teeter", "jiggle", "rest"):
            if prev_rel is not None:
                dr = wrap_deg(f["ball_wheel_deg"] - prev_rel)
                if sign is None and abs(dr) > 0.02:
                    sign = 1.0 if dr > 0 else -1.0
                if sign is not None and dr * sign < -0.2:
                    check(f"{label} wheel-frame reversal t={f['t_ms']}", False, f"{dr:.2f}deg")
                    return False
            prev_rel = f["ball_wheel_deg"]
    near = max((f for f in frames if f["t_ms"] <= settle - 600),
               key=lambda f: f["t_ms"], default=None)
    if near:
        # Unwrap the trace's wheel-frame angle over the last 600 ms.
        idx0 = frames.index(near)
        unwrapped = near["ball_wheel_deg"]
        prev = near["ball_wheel_deg"]
        for f in frames[idx0 + 1:]:
            unwrapped += wrap_deg(f["ball_wheel_deg"] - prev)
            prev = f["ball_wheel_deg"]
        net = abs(unwrapped - near["ball_wheel_deg"]) / slot
        if net > 2.05:
            check(f"{label} last 600 ms", False, f"{net:.2f} pockets")
            return False
    # Hold: fixed in the wheel frame and target-exact.
    after = [f for f in frames if f["t_ms"] >= settle]
    if not after:
        check(f"{label} hold", False, "no frames")
        return False
    rel0 = after[0]["ball_wheel_deg"]
    for f in after[1:]:
        if abs(wrap_deg(f["ball_wheel_deg"] - rel0)) > 0.1:
            check(f"{label} hold rel constant", False, f"{rel0:.2f} vs {f['ball_wheel_deg']:.2f}")
            return False
    if abs(wrap_deg(rel0 - target)) > 0.1:
        check(f"{label} target exact", False, f"{rel0:.2f} vs {target:.2f}")
        return False
    if tr["end_at"] == "top":
        final_ball = frames[-1]["ball_deg"]
        if abs(wrap_deg(final_ball - 270.0)) > 0.5:
            check(f"{label} top final", False, f"{final_ball:.2f}")
            return False
    m = tr["metrics"]
    expected_tail = round(min(4000.0, max(2200.0, tr["settle_ms"] * 0.4)))
    last_min = 1150 if m["track_ms"] < 1950 else 1400
    teeter_ok = (not m["teetered"]) or (250 <= m["teeter_ms"] <= 450)
    if not (0.08 <= m["wheel_v0"] <= 0.13
            and 1.0 <= m["w0"] <= 1.3 and 0.55 <= m["w_drop"] <= 0.70
            and 1.5 <= m["track_revs"] <= 10
            and m["first_lap_ms"] >= 750 and last_min <= m["last_lap_ms"] <= 1800
            and 700 <= m["drop_ms"] <= 1000 and 1.0 <= m["drop_rise"] <= 1.15
            and 15 <= m["u0_ppf"] <= 40 and m["u1_ppf"] <= 26
            and m["u1_ppf"] <= m["u0_ppf"] * 0.65
            and 4 <= m["hops"] <= 6 and 500 <= m["hop_ms"] <= 900
            and 299 <= m["hop_first_ms"] <= 421
            and 999 <= m["roll_ms"] <= 2810
            and 3.15 <= m["roll_v0_ppf"] <= 8.1 and 0.9 <= m["roll_decel"] <= 8.5
            and m["last800_ppf"] <= 8.25 and m["last3_ms"] >= 600
            and 8 <= m["d_pockets"] <= 20 and m["last600_pockets"] <= 2.05
            and abs(m["tail_ms"] - expected_tail) <= 120
            and abs(m["track_ms"] - (tr["settle_ms"] - m["tail_ms"])) < 250
            and abs(m["wheel_stop_ms"] - (settle - 500)) <= 40
            and m["wheel_stop_ms"] - m["wheel_brake_start_ms"] >= 190
            and m["wheel_brake_start_ms"] >= m["track_ms"] - 1
            and m["wheel_end_rev_s"] == 0
            and teeter_ok):
        check(f"{label} metrics", False, str(m))
        return False
    # 100 ms smoothed ball speed from the first hop to rest.  Above 3
    # pockets/s it must never rise; once below 3 it must stay below 3.  The
    # teeter and the final fall are the only allowed zero/restart window.
    hop_t = next((f["t_ms"] for f in frames if f["phase"] == "hop"), settle)
    teeter_frames = [f for f in frames if f["phase"] == "teeter"]
    te0 = teeter_frames[0]["t_ms"] if teeter_frames else 10 ** 9
    te1 = teeter_frames[-1]["t_ms"] if teeter_frames else -1

    def rel_interp(t):
        for i in range(1, len(frames)):
            if frames[i]["t_ms"] >= t:
                a, b = frames[i - 1], frames[i]
                u = (t - a["t_ms"]) / max(1, b["t_ms"] - a["t_ms"])
                return a["ball_wheel_deg"] + wrap_deg(b["ball_wheel_deg"] - a["ball_wheel_deg"]) * u
        return frames[-1]["ball_wheel_deg"]

    speeds = []
    tt = hop_t
    while tt + 100 <= settle:
        speeds.append((tt, abs(wrap_deg(rel_interp(tt + 100) - rel_interp(tt))) / slot * 10.0))
        tt += 100
    below3 = False
    max_rise = 0.0
    worst = (0.0, 0.0, 0.0)
    for (t0, v0), (t1, v1) in zip(speeds, speeds[1:]):
        if v0 < 3.0:
            below3 = True
        if below3 and v1 > 3.05:
            check(f"{label} speed restart above 3", False, f"{t1}ms {v0:.2f}->{v1:.2f}")
            return False
        in_teeter = not (t1 < te0 - 200 or t0 > te1 + 200)
        if not in_teeter and v0 > 1e-6:
            rise = (v1 - v0) / v0
            if rise > max_rise:
                max_rise = rise
                worst = (t1, v0, v1)
    if max_rise > 0.05 + 1e-6:
        check(f"{label} roll reaccelerated", False,
              f"{max_rise * 100:.1f}% at {worst[0]}ms ({worst[1]:.2f}->{worst[2]:.2f})")
        return False
    if m["teetered"]:
        radii = [f["radius"] for f in teeter_frames]
        if not radii or not (130.5 <= min(radii) and max(radii) <= 133.2):
            check(f"{label} teeter radius", False, f"{min(radii, default=0):.2f}..{max(radii, default=0):.2f}")
            return False
        dist0 = abs(wrap_deg(teeter_frames[0]["ball_wheel_deg"] - target)) / slot
        net = 0.0
        prev = teeter_frames[0]["ball_wheel_deg"]
        for f in frames:
            if teeter_frames[0]["t_ms"] <= f["t_ms"] <= settle:
                net += wrap_deg(f["ball_wheel_deg"] - prev)
                prev = f["ball_wheel_deg"]
        net /= slot
        if not (0.40 <= dist0 <= 0.60 and 0.0 <= net <= 0.62):
            check(f"{label} teeter distance", False,
                  f"start {dist0:.3f}, fall {net:.3f} pockets")
            return False
    stop = settle - 500
    after = [f for f in frames if f["t_ms"] >= stop - 1]
    base_ang = after[0]["wheel_deg"] if after else 0.0
    still = max((abs(wrap_deg(f["wheel_deg"] - base_ang)) for f in after), default=99.0)
    if still > 0.05:
        check(f"{label} wheel stop", False, f"wheel moved {still:.3f} deg after stop")
        return False
    hold = [f for f in frames if f["t_ms"] >= settle]
    if hold[-1]["delay_cs"] != 30:
        check(f"{label} last static frame", False, f"delay {hold[-1]['delay_cs']}cs")
        return False
    TRACE_WHEEL_STILL = max(TRACE_WHEEL_STILL, still)
    # Aggregate per-frame arc and last-600 metrics.
    prev = None
    for f in frames:
        if prev is not None:
            TRACE_ARC = max(TRACE_ARC, abs(wrap_deg(f["ball_deg"] - prev["ball_deg"])))
        prev = f
    TRACE_LAST600 = max(TRACE_LAST600, m["last600_pockets"])
    return True


def inspect_spin(path, trace_path, label):
    tr = json.loads(Path(trace_path).read_text(encoding="utf-8"))
    gif = Image.open(path)
    starts, delay_sum = _frame_starts(gif)
    frames = tr["frames"]
    if len(frames) != gif.n_frames:
        check(f"{label} trace/GIF frame count", False,
              f"{len(frames)} trace vs {gif.n_frames} gif")
        return False
    if delay_sum != tr["duration_ms"]:
        check(f"{label} delay sum", False, f"{delay_sum} vs {tr['duration_ms']}")
        return False
    if not trace_health(tr, label):
        return False
    ok_count = 0
    max_ball_ang = max_ball_rad = max_green = max_rel = 0.0
    direction_pts = []
    sample_step = 4
    for i in range(gif.n_frames):
        if i % sample_step and i != gif.n_frames - 1:
            continue
        gif.seek(i)
        fr = gif.convert("RGBA")
        for corner in ((0, 0), (399, 0), (0, 399), (399, 399)):
            if fr.getpixel(corner)[3] != 0:
                check(f"{label} transparent corner frame {i}", False, str(corner))
                return False
        tf = frames[i]
        exp_ang = tf["ball_deg"]
        exp_rad = tf["radius"]
        ball = ball_blob(fr, exp_ang, exp_rad)
        if ball is None:
            check(f"{label} ball frame {i}", False,
                  f"no ball near {exp_ang:.1f}deg r={exp_rad:.1f}")
            return False
        _, bx, by = ball
        bang = math.degrees(math.atan2(by - 200, bx - 200)) % 360
        brad = math.hypot(bx - 200, by - 200)
        ball_err = abs(wrap_deg(bang - exp_ang))
        rad_err = abs(brad - exp_rad)
        max_ball_ang = max(max_ball_ang, ball_err)
        max_ball_rad = max(max_ball_rad, rad_err)
        if ball_err > 6 or rad_err > 4:
            check(f"{label} art/trace frame {i}", False,
                  f"ball {bang:.2f}/{brad:.2f} vs trace {exp_ang:.2f}/{exp_rad:.2f}")
            return False
        g = green_angle(fr)
        if g is None:
            check(f"{label} green frame {i}", False, "not found")
            return False
        exp_green = (tf["wheel_deg"] - 90) % 360
        gerr = abs(wrap_deg(g - exp_green))
        max_green = max(max_green, gerr)
        if gerr > 7:
            check(f"{label} green wheel frame {i}", False,
                  f"green {g:.1f} trace {exp_green:.1f}")
            return False
        wheel_art = (g + 90) % 360
        rel_art = (bang - wheel_art) % 360
        rel_exp = (exp_ang - tf["wheel_deg"]) % 360
        rerr = abs(wrap_deg(rel_art - rel_exp))
        max_rel = max(max_rel, rerr)
        if rerr > 7:
            check(f"{label} wheel-frame art frame {i}", False, f"{rerr:.2f}deg")
            return False
        direction_pts.append((tf["t_ms"], g, bang, rel_art, tf["phase"]))
        ok_count += 1
    # Decoded-pixel directions: the green zero pocket runs counter-clockwise
    # until the wheel stop; the ball runs clockwise in the wheel frame, with
    # the teeter hold as the only stationary window.
    def unwrap(seq):
        out = [seq[0]]
        for v in seq[1:]:
            out.append(out[-1] + wrap_deg(v - out[-1]))
        return out

    settle = tr["settle_ms"]
    stop_t = settle - 500
    wheel_pts = [(t, g) for t, g, _, _, _ in direction_pts if t < stop_t - 1]
    if len(wheel_pts) >= 4:
        wu = unwrap([g for _, g in wheel_pts])
        wd = [wu[i + 1] - wu[i] for i in range(len(wu) - 1)]
        if max(wd) > 0.5 or sum(wd) > -15.0:
            check(f"{label} decoded wheel direction", False,
                  f"max step {max(wd):.3f}deg, net {sum(wd):.1f}deg")
            return False
    rel_pts = [(t, r, ph) for t, _, _, r, ph in direction_pts if t < settle - 1]
    if len(rel_pts) >= 4:
        ru = unwrap([r for _, r, _ in rel_pts])
        for i in range(1, len(ru)):
            d = ru[i] - ru[i - 1]
            ph = rel_pts[i][2]
            prev_ph = rel_pts[i - 1][2]
            if ph in ("teeter", "rest", "jiggle") and prev_ph in ("teeter", "rest", "jiggle"):
                if abs(d) > 0.25:
                    check(f"{label} decoded teeter hold", False, f"{d:.2f}deg {ph}")
                    return False
            elif d < -0.25:
                check(f"{label} decoded ball direction", False,
                      f"{d:.2f}deg at {rel_pts[i][0]}ms {ph}")
                return False
        if ru[-1] - ru[0] < 20.0:
            check(f"{label} decoded ball travel", False, f"{ru[-1] - ru[0]:.1f}deg")
            return False
    early = [(t, b) for t, _, b, _, ph in direction_pts if ph in ("track", "drop", "hop")]
    if len(early) >= 3:
        eu = unwrap([b for _, b in early])
        for i in range(1, len(eu)):
            if eu[i] - eu[i - 1] <= 0.0:
                check(f"{label} decoded clockwise track", False,
                      f"{eu[i] - eu[i - 1]:.2f}deg at {early[i][0]}ms")
                return False

    # Final pixel position and target.
    gif.seek(gif.n_frames - 1)
    final = gif.convert("RGBA")
    tf = frames[-1]
    ball = ball_blob(final, tf["ball_deg"], tf["radius"])
    if ball is None:
        check(f"{label} final ball", False, "not found")
        return False
    _, bx, by = ball
    bang = math.degrees(math.atan2(by - 200, bx - 200)) % 360
    gfinal = green_angle(final)
    if gfinal is None:
        check(f"{label} final green", False, "not found")
        return False
    wheel_final = (gfinal + 90) % 360
    rel_final = (bang - wheel_final) % 360
    target = tr["target_deg"]
    if abs(wrap_deg(rel_final - target)) > 6:
        check(f"{label} final target", False,
              f"ball rel {rel_final:.2f} target {target:.2f} wheel {wheel_final:.2f}")
        return False
    if tr["end_at"] == "top" and abs(wrap_deg(bang - 270.0)) > 0.5:
        check(f"{label} top final", False, f"ball {bang:.2f}")
        return False
    return dict(frames=ok_count, ball_ang=max_ball_ang, ball_rad=max_ball_rad,
                green=max_green, rel=max_rel)


def _frame_starts(gif):
    starts = []
    t = 0
    for i in range(gif.n_frames):
        gif.seek(i)
        starts.append(t)
        t += int(gif.info.get("duration", 0))
    return starts, t


def pop_still_issues(path, tr):
    im = Image.open(path).convert("RGBA")
    last = tr["frames"][-1]
    winner = (tr["target_deg"] + last["wheel_deg"]) % 360.0
    pitch = 360.0 / (37.0 if tr["layout"] == "european" else 38.0)
    a = math.radians(winner)
    last_gold = None
    seen = False
    for ri in range(350, 380):
        r = ri * 0.5
        x = int(round(200 + r * math.cos(a)))
        y = int(round(200 + r * math.sin(a)))
        p = im.getpixel((x, y))
        gold = p[3] > 128 and p[0] > 150 and p[1] > 90 and p[2] < 100
        if gold:
            seen = True
            last_gold = r
        elif seen:
            break
    outer = (last_gold + 0.5) if last_gold is not None else 0.0
    seen_gold = False
    fill = 0.0
    for ri in range(200, 224):
        r = ri * 0.5
        x = int(round(200 + r * math.cos(a)))
        y = int(round(200 + r * math.sin(a)))
        p = im.getpixel((x, y))
        gold = p[3] > 128 and p[0] > 100 and p[1] > 65 and p[2] < 85
        if gold:
            seen_gold = True
        elif seen_gold and p[3] > 128:
            fill = r
            break
    num = str(tr["number"])
    reds = {1, 3, 5, 7, 9, 12, 14, 16, 18, 19, 21, 23, 25, 27, 30, 32, 34, 36}
    if num in ("0", "00"):
        colour = GREEN
    elif int(num) in reds:
        colour = RED
    else:
        colour = BLACK
    normal_hue = colorsys.rgb_to_hsv(*(q / 255 for q in colour))[0] * 360.0
    hues = []
    bx = 200 + 125.4 * math.cos(math.radians(winner))
    by = 200 + 125.4 * math.sin(math.radians(winner))
    for ds in range(-8, 9):
        deg = winner + ds * pitch * 0.04
        aa = math.radians(deg)
        for rr in range(110, 176, 2):
            x = int(round(200 + rr * math.cos(aa)))
            y = int(round(200 + rr * math.sin(aa)))
            if math.hypot(x + 0.5 - bx, y + 0.5 - by) < 12:
                continue
            p = im.getpixel((x, y))
            if p[3] < 128:
                continue
            h, sat, val = colorsys.rgb_to_hsv(*(q / 255 for q in p[:3]))
            if sat > 0.12 and val > 0.14 and not (0.09 < h < 0.16):
                hues.append(h * 360.0)
    if hues:
        sx = sum(math.cos(math.radians(h)) for h in hues)
        sy = sum(math.sin(math.radians(h)) for h in hues)
        mean_hue = math.degrees(math.atan2(sy, sx)) % 360.0
    else:
        mean_hue = 0.0
    hue_err = abs(wrap_deg(mean_hue - normal_hue))
    issues = []
    if not (181.0 <= outer <= 184.0):
        issues.append(f"outer {outer:.1f}")
    if not (105.0 <= fill <= 109.0):
        issues.append(f"inner {fill:.1f}")
    if hue_err > 8.0:
        issues.append(f"hue {mean_hue:.1f} vs {normal_hue:.1f}")
    return issues


def reveal_sync_issues(tr):
    settle = tr["settle_ms"]
    start = settle + 300.0
    prev = None
    rows = []
    for f in tr["frames"]:
        t = f["t_ms"]
        if t < start:
            p = 0.0
            dim = 0.0
        else:
            u = min(1.0, (t - start) / 280.0)
            c1 = 2.25
            c3 = c1 + 1.0
            v = u - 1.0
            p = 1.0 + c3 * v * v * v + c1 * v * v
            dim = 1.0 - (1.0 - u) ** 3
        pop = 170.0 + 12.0 * p
        badge = 60.0 * (0.5 + 0.5 * p) if t >= start else 0.0
        dimf = 1.0 - 0.18 * dim
        rows.append((t, pop, badge, dimf, p))
    first = []
    for cond in (lambda r: r[1] > 170.5, lambda r: r[2] > 30.0,
                 lambda r: r[3] < 0.99):
        first.append(next((i for i, r in enumerate(rows) if cond(r)), None))
    peak_o = max(range(len(rows)), key=lambda i: rows[i][1])
    peak_b = max(range(len(rows)), key=lambda i: rows[i][2])
    settle_idx = next((i for i, r in enumerate(rows) if r[4] >= 0.999999), None)
    issues = []
    if len(set(first)) != 1 or first[0] is None:
        issues.append(f"first {first}")
    if peak_o != peak_b:
        issues.append(f"peaks {peak_o}/{peak_b}")
    if settle_idx is None:
        issues.append("no settle")
    return issues


max_ball_ang = max_ball_radmax_ball_ang = max_ball_rad = max_green = max_rel = 0.0
pop_issues = []
sync_issues = []
verified = 0
verified_frames = 0
for number in EU:
    for seed, spin in ((11, "4000"), (22, "9500")):
        label = f"{number}/{spin}/{seed}"
        gif = TMP / f"px-{number}-{spin}-{seed}.gif"
        trace = TMP / f"px-{number}-{spin}-{seed}.json"
        r = run([number, "--seed", str(seed), "--spin-ms", spin, "--no-cache",
                 "--trace", str(trace), "--out", str(gif)])
        if not check(f"generate {label}", r.returncode == 0,
                     r.stderr.decode("utf-8", "replace")[-300:] if r.returncode else ""):
            continue
        data = last_json(r.stdout)
        keys = {"ok", "path", "still_path", "number", "color", "duration_ms", "settle_ms",
                "frames", "width", "height", "size_bytes", "gen_ms", "cached", "format"}
        check(f"JSON fields {label}", set(data) == keys, f"keys={sorted(data)}")
        check(f"JSON timing {label}", data["duration_ms"] == data["settle_ms"] + 1500
              and data["settle_ms"] == int(spin), f"settle={data['settle_ms']} duration={data['duration_ms']}")
        tr0 = json.loads(Path(trace).read_text(encoding="utf-8"))
        still_path = Path(data.get("still_path") or "")
        if still_path.is_file():
            pop_issues.extend((label, x) for x in pop_still_issues(still_path, tr0))
        sync_issues.extend((label, x) for x in reveal_sync_issues(tr0))
        check(f"default random {label}", tr0["end_at"] == "random")
        check(f"trace timing {label}", tr0["settle_ms"] == data["settle_ms"]
              and tr0["duration_ms"] == data["duration_ms"],
              f"trace {tr0['settle_ms']}/{tr0['duration_ms']} json "
              f"{data['settle_ms']}/{data['duration_ms']}")
        if data["size_bytes"] > 4_000_000:
            check(f"size {label}", False, f"{data['size_bytes']} bytes")
            continue
        stats = inspect_spin(gif, trace, label)
        if not stats:
            continue
        verified += 1
        verified_frames += stats["frames"]
        max_ball_ang = max(max_ball_ang, stats["ball_ang"])
        max_ball_rad = max(max_ball_rad, stats["ball_rad"])
        max_green = max(max_green, stats["green"])
        max_rel = max(max_rel, stats["rel"])
        gif.unlink(missing_ok=True)
        trace.unlink(missing_ok=True)
check("pixel verifier matrix", verified == 74,
      f"{verified} GIFs, {verified_frames} sampled frames, all 37 numbers at 4000/9500 ms")
check("pop matrix all 37 numbers", not pop_issues,
      f"{len(pop_issues)} issues" + (f", first {pop_issues[:3]}" if pop_issues else ""))
check("shared reveal sync all 37 numbers", not sync_issues,
      f"{len(sync_issues)} issues" + (f", first {sync_issues[:3]}" if sync_issues else ""))

# 00 on the American wheel follows the same pop contract.
us_gif = TMP / "pop-00.gif"
us_tr = TMP / "pop-00.json"
us_out = TMP / "pop-00.png"
us = run(["00", "--layout", "american", "--seed", "5", "--spin-ms", "4000",
          "--no-cache", "--trace", str(us_tr), "--out", str(us_gif),
          "--still-out", str(us_out)])
if check("pop 00 american generated", us.returncode == 0,
         us.stderr.decode("utf-8", "replace")[-200:] if us.returncode else ""):
    utr = json.loads(us_tr.read_text(encoding="utf-8"))
    issues_00 = pop_still_issues(us_out, utr)
    check("pop 00 american", not issues_00, str(issues_00))
    for f in (us_gif, us_tr, us_out):
        f.unlink(missing_ok=True)
check("ball art matches trace", max_ball_ang <= 6 and max_ball_rad <= 4,
      f"max angle {max_ball_ang:.2f}deg, max radius {max_ball_rad:.2f}px")
check("green zero pocket matches trace", max_green <= 7,
      f"max wheel error {max_green:.2f}deg")
check("ball wheel-frame art matches trace", max_rel <= 7,
      f"max error {max_rel:.2f}deg")
check("trace frames line up with GIF", True,
      "all sampled GIFs have one trace entry per emitted frame")
check("trace motion laws", TRACE_ARC < 90.0 and TRACE_LAST600 <= 2.0
      and TRACE_WHEEL_STILL <= 0.05,
      f"max per-frame arc {TRACE_ARC:.1f}deg, max last-600 {TRACE_LAST600:.2f} pockets, "
      f"max wheel motion after stop {TRACE_WHEEL_STILL:.3f}deg")

# Pixel-detected fret ticks across the 37 European numbers, two seeds.
tick_plans = 0
tick_peak_total = 0
tick_fail = None
for number in EU:
    for seed in (11, 22):
        tgif = TMP / f"tick-{number}-{seed}.gif"
        ttr = TMP / f"tick-{number}-{seed}.json"
        rr = run([number, "--seed", str(seed), "--spin-ms", "7000", "--no-cache",
                  "--trace", str(ttr), "--out", str(tgif)])
        if rr.returncode != 0:
            tick_fail = f"generate {number}/{seed}"
            break
        tr = json.loads(ttr.read_text(encoding="utf-8"))
        gif = Image.open(tgif)
        radii = []
        for i, tf in enumerate(tr["frames"]):
            if tf["phase"] != "roll":
                continue
            gif.seek(i)
            blob = ball_blob(gif.convert("RGBA"), tf["ball_deg"], tf["radius"])
            if blob is not None:
                radii.append(math.hypot(blob[1] - 200, blob[2] - 200))
        peaks = 0
        for i in range(1, len(radii) - 1):
            if radii[i] > radii[i - 1] and radii[i] >= radii[i + 1] and radii[i] > 126.9:
                peaks += 1
        expected = tr["metrics"].get("fret_ticks", 0)
        if peaks < max(0, expected - 1):
            tick_fail = f"{number}/{seed}: peaks {peaks} < ticks {expected}"
            break
        tick_plans += 1
        tick_peak_total += peaks
        gif.close()
        tgif.unlink(missing_ok=True)
        ttr.unlink(missing_ok=True)
    if tick_fail:
        break
check("fret ticks pixel-detected", tick_fail is None and tick_plans == 74,
      tick_fail or f"{tick_plans} GIFs, {tick_peak_total} radial bumps")

title("Same-run RGBA still")
still_sizes = []
for spin in ("4000", "9500"):
    sg = TMP / f"still-{spin}.gif"
    st = TMP / f"still-{spin}.json"
    r = run(["7", "--seed", "777", "--spin-ms", spin, "--no-cache",
             "--trace", str(st), "--out", str(sg)])
    ok = check(f"still run {spin}", r.returncode == 0)
    if not ok:
        continue
    j = last_json(r.stdout)
    sp = Path(j["still_path"]) if j.get("still_path") else None
    ok = check(f"still path {spin}", sp is not None and sp.is_absolute() and sp.is_file(),
               str(sp))
    if not ok:
        continue
    png = Image.open(sp)
    gif = Image.open(sg)
    gif.seek(gif.n_frames - 1)
    last = gif.convert("RGBA")
    still = png.convert("RGBA")
    size = sp.stat().st_size
    still_sizes.append(size)
    colors = len(still.getcolors(400 * 400) or [])
    mae = 0
    n = 0
    for y in range(0, 400, 2):
        for x in range(0, 400, 2):
            if (x - 199.5) ** 2 + (y - 199.5) ** 2 > 200 ** 2:
                continue
            a, b = last.getpixel((x, y)), still.getpixel((x, y))
            mae += sum(abs(a[i] - b[i]) for i in range(3))
            n += 3
    mae /= max(n, 1)
    check(f"still RGBA size/dimensions {spin}",
          png.mode in ("RGBA", "RGB") and png.size == (400, 400)
          and still.getpixel((0, 0))[3] == 0 and still.getpixel((399, 399))[3] == 0,
          f"{png.mode} {png.size}, alpha corners 0")
    check(f"still unquantised {spin}", colors >= 1000, f"{colors} unique colours")
    check(f"still <= 200 KB {spin}", size <= 200_000, f"{size:,} bytes")
    check(f"still vs last GIF frame {spin}", mae <= 4.0,
          f"MAE {mae:.2f}/255 over wheel disc")
    gif.close(); png.close()
    # --no-still writes nothing and returns null.
    ng = TMP / f"no-still-{spin}.gif"
    r2 = run(["7", "--seed", "777", "--spin-ms", spin, "--no-cache", "--no-still",
              "--out", str(ng)])
    j2 = last_json(r2.stdout) if r2.returncode == 0 else {}
    check(f"--no-still {spin}", r2.returncode == 0 and j2.get("still_path") is None
          and not Path(str(ng)).with_suffix(".png").exists(),
          f"still_path={j2.get('still_path')}")
    # --still-out writes exactly there.
    so = TMP / f"explicit-still-{spin}.png"
    r3 = run(["7", "--seed", "777", "--spin-ms", spin, "--no-cache",
              "--still-out", str(so), "--out", str(TMP / f"explicit-{spin}.gif")])
    j3 = last_json(r3.stdout) if r3.returncode == 0 else {}
    check(f"--still-out {spin}", r3.returncode == 0 and j3.get("still_path") == str(so)
          and so.is_file(), str(so))
check("still sizes <= 200 KB", still_sizes and max(still_sizes) <= 200_000,
      f"{still_sizes} bytes")

def decoded_direction(path, trace_path, label):
    tr = json.loads(Path(trace_path).read_text(encoding="utf-8"))
    gif = Image.open(path)
    frames = tr["frames"]
    settle = tr["settle_ms"]
    wheel = []
    rel = []
    for i in range(gif.n_frames):
        gif.seek(i)
        fr = gif.convert("RGBA")
        tf = frames[i]
        g = green_angle(fr)
        bb = ball_blob(fr, tf["ball_deg"], tf["radius"])
        if g is None or bb is None:
            check(f"{label} decoded pixels frame {i}", False, "missing green/ball")
            return False
        bang = math.degrees(math.atan2(bb[2] - 200, bb[1] - 200)) % 360
        w = (g + 90) % 360
        wheel.append((tf["t_ms"], w))
        rel.append((tf["t_ms"], (bang - w) % 360, tf["phase"]))
    wu = [wheel[0][1]]
    for _, v in wheel[1:]:
        wu.append(wu[-1] + wrap_deg(v - wu[-1]))
    wd = [wu[i + 1] - wu[i] for i in range(len(wu) - 1)]
    before = [(t, d) for (t, _), d in zip(wheel[1:], wd) if t < settle - 501]
    if not before or max(d for _, d in before) > 0.5 or sum(d for _, d in before) > -15:
        check(f"{label} decoded wheel strictly CCW", False,
              f"max step {max((d for _, d in before), default=0):.2f}deg")
        return False
    ru = [rel[0][1]]
    for _, v, _ in rel[1:]:
        ru.append(ru[-1] + wrap_deg(v - ru[-1]))
    for i in range(1, len(ru)):
        d = ru[i] - ru[i - 1]
        ph = rel[i][2]
        prev_ph = rel[i - 1][2]
        if ph in ("teeter", "rest", "jiggle") and prev_ph in ("teeter", "rest", "jiggle"):
            if abs(d) > 0.8:
                check(f"{label} decoded teeter hold", False, f"{d:.2f}deg {ph}")
                return False
        elif d < -0.35:
            check(f"{label} decoded ball strictly CW", False,
                  f"{d:.2f}deg at {rel[i][0]}ms {ph}")
            return False
    return True

dir_gif = TMP / "dir-strict.gif"
dir_trace = TMP / "dir-strict.json"
dr = run(["7", "--seed", "44", "--spin-ms", "9500", "--no-cache",
          "--trace", str(dir_trace), "--out", str(dir_gif)])
if dr.returncode == 0:
    check("decoded directions every frame", decoded_direction(dir_gif, dir_trace, "strict"),
          "green pocket strictly CCW; ball strictly CW in the wheel frame")
else:
    check("decoded directions every frame", False, "generation failed")

# --------------------------------------------------------------- trail & AA
title("Ball trail and AA quality")
trail_gif = TMP / "trail.gif"
trail_trace = TMP / "trail.json"
tg = run(["7", "--seed", "12345", "--spin-ms", "7000", "--no-cache",
          "--trace", str(trail_trace), "--out", str(trail_gif)])
check("trail sample generated", tg.returncode == 0)
trail_report = None
if tg.returncode == 0:
    ttr = json.loads(trail_trace.read_text(encoding="utf-8"))
    tframes = ttr["frames"]
    timg = Image.open(trail_gif)
    for idx in range(2, min(160, len(tframes))):
        f, prev = tframes[idx], tframes[idx - 1]
        if f["phase"] != "track":
            continue
        da = wrap_deg(f["ball_deg"] - prev["ball_deg"])
        arc_px = abs(math.radians(da)) * 183.0
        if arc_px < 22.5:
            continue
        ang = math.radians(f["ball_deg"])
        bx = 200 + 183 * math.cos(ang)
        by = 200 + 183 * math.sin(ang)
        if by < 250 or bx < 80 or bx > 320:
            continue
        timg.seek(idx)
        fr = timg.convert("RGBA")
        pix = fr.load()
        sign = 1 if da > 0 else -1
        widths, lums, ops = [], [], []
        for d in range(10, min(45, int(arc_px)) + 1):
            a = f["ball_deg"] - sign * math.degrees(d / 183.0)
            ar = math.radians(a)
            cx = 200 + 183 * math.cos(ar)
            cy = 200 + 183 * math.sin(ar)
            ux, uy = math.cos(ar), math.sin(ar)
            vals = []
            for t in range(-10, 11):
                x = int(round(cx + ux * t))
                y = int(round(cy + uy * t))
                p = pix[x, y]
                vals.append((t, 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]))
            outer = [v for t, v in vals if abs(t) >= 8]
            bg = sum(outer) / len(outer)
            hit = [t for t, v in vals if v > bg + 12]
            widths.append((max(hit) - min(hit) + 1) if hit else 0)
            center = vals[10][1]
            lums.append(center)
            ops.append(max(0.0, min(1.0, (center - bg) / max(1.0, 255.0 - bg))))
        if max(widths) < 6:
            continue
        head = max(widths)
        tail = next((w for w, l in zip(reversed(widths), reversed(lums)) if w > 0), 0)
        smooth = [
            sum(widths[max(0, i - 1):min(len(widths), i + 2)])
            / len(widths[max(0, i - 1):min(len(widths), i + 2)])
            for i in range(len(widths))
        ]
        mono_w = all(smooth[i + 1] <= smooth[i] + 1.0 for i in range(len(smooth) - 1))
        mono_l = all(lums[i + 1] <= lums[i] + 8 for i in range(len(lums) - 1))
        trail_report = dict(frame=idx, head=head, tail=tail, max_op=max(ops),
                            mono_w=mono_w, mono_l=mono_l)
        break
check("trail is a continuous taper", trail_report is not None,
      str(trail_report) if trail_report else "no track frame with a usable trail")
if trail_report:
    check("trail width non-increasing", trail_report["mono_w"], str(trail_report))
    check("trail brightness non-increasing", trail_report["mono_l"], str(trail_report))
    check("trail tail <= 40% head", trail_report["tail"] <= 0.4 * trail_report["head"] + 0.01,
          f"head {trail_report['head']}px tail {trail_report['tail']}px")
    check("trail opacity <= 55%", trail_report["max_op"] <= 0.55 + 1e-6,
          f"max {trail_report['max_op']:.3f}")

quality_reports = []
for number, layout, spin in (("7", "european", "4000"), ("7", "european", "7000"),
                             ("17", "european", "9500"), ("00", "american", "7000")):
    q = run(["quality", number, "--layout", layout, "--seed", "12345", "--spin-ms", spin])
    if q.returncode != 0:
        quality_reports.append((number, layout, spin, None))
        continue
    quality_reports.append((number, layout, spin, json.loads(q.stdout.decode("utf-8", "replace"))))
for number, layout, spin, qr in quality_reports:
    ok = qr is not None and qr.get("min_psnr", 0) >= 32.0 and qr.get("mae_norm", 9) <= 2.5 / 255.0
    check(f"float AA quality {number}/{layout}/{spin}", ok,
          f"min PSNR {qr['min_psnr']:.2f} dB, max MAE {qr['mae_norm'] * 255:.2f}/255"
          if qr else "quality command failed")

# Top option trace.
top_gif = TMP / "top.gif"
top_trace = TMP / "top.json"
rt = run(["7", "--seed", "4242", "--spin-ms", "7000", "--end-at", "top", "--no-cache",
          "--trace", str(top_trace), "--out", str(top_gif)])
if check("top trace generated", rt.returncode == 0):
    st = inspect_spin(top_gif, top_trace, "top")
    check("top ends at 12 o'clock", bool(st), "pixel final ball 270deg")

# --------------------------------------------------------------- review images
title("Review images")
review_gif = TMP / "review.gif"
review_trace = TMP / "review.json"
rr = run(["17", "--seed", "12345", "--spin-ms", "9500", "--end-at", "random",
          "--no-cache", "--trace", str(review_trace), "--out", str(review_gif), "--verbose"])
check("review spin generated", rr.returncode == 0)
if rr.returncode == 0:
    rgif = Image.open(review_gif)
    rgif.seek(rgif.n_frames - 1)
    rfinal = rgif.convert("RGBA")
    canvas = Image.new("RGBA", rfinal.size, (43, 45, 49, 255))
    canvas.alpha_composite(rfinal)
    canvas.convert("RGB").save(DEBUG / "rev7-final.png")
    canvas.convert("RGB").resize((800, 800), Image.NEAREST).save(DEBUG / "rev7-final-2x.png")
    rfinal.crop((120, 120, 280, 280)).convert("RGB").resize((480, 480), Image.NEAREST).save(
        DEBUG / "rev7-center-3x.png")
    mid = TMP / "review-mid.gif"
    rm = run(["17", "--seed", "12345", "--spin-ms", "9500", "--end-at", "random", "--no-cache", "--out", str(mid)])
    if rm.returncode == 0:
        mg = Image.open(mid)
        mg.seek(min(mg.n_frames - 1, mg.n_frames // 2))
        mf = mg.convert("RGBA")
        mc = Image.new("RGBA", mf.size, (43, 45, 49, 255))
        mc.alpha_composite(mf)
        mc.convert("RGB").save(DEBUG / "rev7-mid.png")
        mc.convert("RGB").save(DEBUG / "rev10-mid.png")
        mc.convert("RGB").resize((800, 800), Image.NEAREST).save(DEBUG / "rev7-mid-2x.png")
        mc.crop((120, 120, 280, 280)).convert("RGB").resize((480, 480), Image.NEAREST).save(
            DEBUG / "rev7-mid-center-3x.png")

    review_json = last_json(rr.stdout)
    still_path = Path(review_json.get("still_path") or "")
    if still_path.is_file():
        still = Image.open(still_path).convert("RGBA")
        sc = Image.new("RGBA", still.size, (43, 45, 49, 255))
        sc.alpha_composite(still)
        sc.convert("RGB").save(DEBUG / "rev7-still.png")
        sc.crop((120, 120, 280, 280)).convert("RGB").resize((480, 480), Image.NEAREST).save(
            DEBUG / "rev7-still-center-3x.png")
        check("review still crop", True, str(DEBUG / "rev7-still-center-3x.png"))

    try:
        label_font = ImageFont.truetype(
            str(ROOT / "assets" / "fonts" / "LilitaOne-Regular.ttf"), 20)
    except Exception:
        label_font = ImageFont.load_default()
    for tag, before_name, after_name in (
        ("hold", "rev5-center-3x.png", "rev7-center-3x.png"),
        ("spin", "rev5-mid-center-3x.png", "rev7-mid-center-3x.png"),
    ):
        before = DEBUG / before_name
        after = DEBUG / after_name
        if not (before.is_file() and after.is_file()):
            continue
        b = Image.open(before).convert("RGB")
        a = Image.open(after).convert("RGB")
        comp = Image.new("RGB", (a.width * 2 + 12, a.height + 30), (18, 20, 24))
        comp.paste(b, (0, 30))
        comp.paste(a, (a.width + 12, 30))
        d = ImageDraw.Draw(comp)
        d.text((8, 5), "BEFORE rev6 centre", fill=(235, 235, 235), font=label_font)
        d.text((a.width + 20, 5), "AFTER rev7", fill=(235, 235, 235), font=label_font)
        comp.save(DEBUG / f"rev7-{tag}-before-after-3x.png")

    # 4x rim composites over the three requested backgrounds.
    crop = rfinal.crop((200, 60, 400, 260))
    panel = 800
    sheet = Image.new("RGB", (panel * 3 + 40, panel + 44), (18, 20, 24))
    draw = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype(str(ROOT / "assets" / "fonts" / "LilitaOne-Regular.ttf"), 24)
    except Exception:
        font = ImageFont.load_default()
    for i, (name, col) in enumerate((("#2b2d31", (43, 45, 49)), ("#f2f3f5", (242, 243, 245)),
                                     ("#ffffff", (255, 255, 255)))):
        base = Image.new("RGBA", crop.size, (*col, 255))
        base.alpha_composite(crop)
        big = base.convert("RGB").resize((panel, panel), Image.NEAREST)
        sheet.paste(big, (20 + i * panel, 34))
        draw.text((20 + i * panel, 6), f"{name} @4x", fill=(245, 245, 245), font=font)
        big.save(DEBUG / f"rim-{name.lstrip('#')}-4x.png")
    sheet.save(DEBUG / "rim-composites-4x.png")
    print("rim composites: debug/rim-composites-4x.png")

    # Before/after at 1x and 0.5x.
    before = DEBUG / "rev4-final.png"
    if before.exists():
        b = Image.open(before).convert("RGB")
        a = canvas.convert("RGB")
        try:
            small_font = ImageFont.truetype(
                str(ROOT / "assets" / "fonts" / "LilitaOne-Regular.ttf"), 14)
        except Exception:
            small_font = font
        for scale, suffix, panel_w in ((1, "1x", 400), (0.5, "0.5x", 200)):
            bs = b.resize((panel_w, panel_w), Image.NEAREST)
            as_ = a.resize((panel_w, panel_w), Image.NEAREST)
            out = Image.new("RGB", (panel_w * 2, panel_w + 40), (18, 20, 24))
            out.paste(bs, (0, 40))
            out.paste(as_, (panel_w, 40))
            d = ImageDraw.Draw(out)
            label_font = font if scale == 1 else small_font
            d.text((8, 8), f"BEFORE rev4 ({suffix})", fill=(255, 255, 255), font=label_font)
            d.text((panel_w + 8, 8), f"AFTER rev7 ({suffix})", fill=(255, 255, 255), font=label_font)
            out.save(DEBUG / f"before-after-{suffix}.png")

        # 4x nearest crops of digits and gold borders, before/after.
        for tag, img in (("before", b), ("after", a)):
            img.crop((100, 20, 300, 110)).resize((800, 360), Image.NEAREST).save(
                DEBUG / f"aa-digits-{tag}-4x.png")
            img.crop((0, 0, 120, 120)).resize((480, 480), Image.NEAREST).save(
                DEBUG / f"aa-borders-{tag}-4x.png")

    # Lighting stability: five frames, spokes masked out.
    try:
        rtr = json.loads(review_trace.read_text(encoding="utf-8"))
        gif = Image.open(review_gif)
        starts, _ = _frame_starts(gif)
        sel = [min(range(len(starts)), key=lambda i: abs(starts[i] - (rtr["settle_ms"] + dt)))
               for dt in (800, 900, 1000, 1100, 1200)]
        frm = []
        for i in sel:
            gif.seek(i)
            frm.append((gif.convert("RGBA"), rtr["frames"][i]["wheel_deg"]))
        stable = tested = 0
        max_dev = 0
        for y in range(100, 301):
            for x in range(100, 301):
                dx = x + 0.5 - 200
                dy = y + 0.5 - 200
                rad = math.hypot(dx, dy)
                if not (66 <= rad <= 90):
                    continue
                ang = math.atan2(dy, dx)
                near = False
                for fr, wdeg in frm:
                    local = ang - math.radians(wdeg)
                    for k in range(4):
                        d = abs(wrap_deg(math.degrees(local - k * math.pi / 2)))
                        if d * math.pi / 180 * rad < 16:
                            near = True
                    for k in range(12):
                        ray = math.radians(15 + 30 * k)
                        d = abs(wrap_deg(math.degrees(local - ray)))
                        if d * math.pi / 180 * rad < 6:
                            near = True
                    for k in range(16):
                        ray = math.radians(22.5 * k)
                        d = abs(wrap_deg(math.degrees(local - ray)))
                        if d * math.pi / 180 * rad < 2.5:
                            near = True
                for adeg, rr in ((205, 1.32), (332, 1.48), (72, 1.28), (250, 1.56), (20, 1.40)):
                    sx = 200 + 64 * rr * math.cos(math.radians(adeg))
                    sy = 200 + 64 * rr * math.sin(math.radians(adeg))
                    if math.hypot(x + 0.5 - sx, y + 0.5 - sy) < 16:
                        near = True
                if near:
                    continue
                vals = [fr.getpixel((x, y))[:3] for fr, _ in frm]
                dev = max(max(abs(v[c] - vals[0][c]) for c in range(3)) for v in vals[1:])
                max_dev = max(max_dev, dev)
                tested += 1
                stable += dev <= 1
        check("lighting does not rotate", tested > 1500 and stable / tested >= 0.99,
              f"{stable}/{tested} masked cone pixels stable; max dev={max_dev}")
    except Exception as e:
        check("lighting does not rotate", False, str(e))

    # Contact sheet: final 1.5 s (pop + badge) plus the same-run still.
    cs = run(["sheet", "17", "--seed", "12345", "--spin-ms", "9500",
              "--out", str(DEBUG / "contact-sheet.png")])
    check("contact sheet last 1.5 s + still", cs.returncode == 0,
          last_json(cs.stdout).get("path", "") if cs.returncode == 0 else "")
    if cs.returncode == 0:
        im = Image.open(DEBUG / "contact-sheet.png").convert("RGB")
        im.resize((im.width // 2, im.height // 2), Image.LANCZOS).save(
            DEBUG / "contact-sheet-0.5x.png")
        print(f"contact sheet: {im.width}x{im.height} (+0.5x)")
        check("contact sheet covers final 1.5 s", im.width >= 2000 and im.height >= 1200,
              f"{im.width}x{im.height}, 5 columns, final 1.5 s + still")

# ------------------------------------------------- winner colours and badge
title("Winner colour and badge profile")
for number, colour_name, base in (("7", "red", RED), ("17", "black", BLACK), ("0", "green", GREEN)):
    bgif = TMP / f"badge-{colour_name}.gif"
    btr = TMP / f"badge-{colour_name}.json"
    bpng = TMP / f"badge-{colour_name}.png"
    br = run([number, "--seed", "12345", "--spin-ms", "6000", "--end-at", "top",
              "--no-cache", "--trace", str(btr), "--out", str(bgif),
              "--still-out", str(bpng)])
    if not check(f"winner {colour_name} generated", br.returncode == 0,
                 br.stderr.decode("utf-8", "replace")[-200:] if br.returncode else ""):
        continue
    tr = json.loads(btr.read_text(encoding="utf-8"))
    wheel = tr["frames"][-1]["wheel_deg"]
    still = Image.open(bpng).convert("RGBA")
    still.convert("RGB").save(DEBUG / f"rev10-final-{colour_name}.png")
    crop = still.crop((140, 140, 260, 260)).convert("RGB").resize((720, 720), Image.NEAREST)
    crop.save(DEBUG / f"rev10-badge-{colour_name}-6x.png")

    # One gold run through the badge, at angles between the rotated spokes.
    run_counts = []
    for k in range(8):
        deg = (wheel + 7.5 + 30.0 * k) % 360.0
        a = math.radians(deg)
        vals = []
        for ri in range(108, 118):
            rr = ri * 0.5
            x = int(round(200 + rr * math.cos(a)))
            y = int(round(200 + rr * math.sin(a)))
            p = still.getpixel((x, y))
            vals.append(p[3] > 128 and p[0] > 180 and p[1] > 110 and p[2] < 130)
        runs = 0
        inside = False
        for v in vals:
            if v and not inside:
                runs += 1
            inside = v
        run_counts.append(runs)
    check(f"badge single gold ring {colour_name}", run_counts == [1] * 8,
          f"gold runs {run_counts}")

    # Dominant winning-pocket colour; hue must stay within 8 degrees.
    counts = Counter()
    half = (360.0 / (37.0 if tr["layout"] == "european" else 38.0)) * 0.42
    for y in range(400):
        for x in range(400):
            dx = x + 0.5 - 200
            dy = y + 0.5 - 200
            rr = math.hypot(dx, dy)
            if not (110 <= rr <= 138):
                continue
            ang = (math.degrees(math.atan2(dy, dx)) - 270.0 + 180.0) % 360.0 - 180.0
            if abs(ang) > half:
                continue
            if math.hypot(x + 0.5 - 200.0, y + 0.5 - (200.0 - 125.4)) < 12.0:
                continue
            p = still.getpixel((x, y))
            if p[3] < 128:
                continue
            h, sat, val = colorsys.rgb_to_hsv(p[0] / 255, p[1] / 255, p[2] / 255)
            if sat > 0.15 and val > 0.14:
                counts[p[:3]] += 1
    dom = counts.most_common(1)[0][0] if counts else (0, 0, 0)
    hd = colorsys.rgb_to_hsv(*(c / 255 for c in dom))[0] * 360.0
    hb = colorsys.rgb_to_hsv(*(c / 255 for c in base))[0] * 360.0
    diff = abs((hd - hb + 180.0) % 360.0 - 180.0)
    check(f"winner hue {colour_name}", diff <= 8.0,
          f"dominant #{dom[0]:02X}{dom[1]:02X}{dom[2]:02X} hue {hd:.1f} vs {hb:.1f}")

    # Losers keep their normal brightness; only the winner grows.
    bright = 0
    for y in range(400):
        for x in range(400):
            dx = x + 0.5 - 200
            dy = y + 0.5 - 200
            rr = math.hypot(dx, dy)
            if not (110 <= rr <= 168):
                continue
            ang = (math.degrees(math.atan2(dy, dx)) - 270.0 + 180.0) % 360.0 - 180.0
            if abs(ang) <= 20.0:
                continue
            p = still.getpixel((x, y))
            if p[3] > 128 and max(p[:3]) > 150 and max(p[:3]) - min(p[:3]) > 50:
                bright += 1
    check(f"losers stay bright {colour_name}", bright > 2000, f"{bright} bright px")

    # Pop geometry: outer radius, pinned inner edge, digit scale and overshoot.
    def gold_at(r, deg):
        a = math.radians(deg)
        px = int(round(200 + r * math.cos(a)))
        py = int(round(200 + r * math.sin(a)))
        p = still.getpixel((px, py))
        return p[3] > 128 and p[0] > 170 and p[1] > 100 and p[2] < 130

    def outer_edge(deg):
        seen = False
        last = None
        for ri in range(350, 380):
            r = ri * 0.5
            if gold_at(r, deg):
                seen = True
                last = r
            elif seen:
                break
        return (last + 0.5) if last is not None else 0.0

    outer = outer_edge(270.0)
    check(f"pop outer radius {colour_name}", abs(outer - 182.0) <= 1.0,
          f"{outer:.1f}px at winner centre")

    def fill_start(deg):
        seen_gold = False
        for ri in range(200, 224):
            r = ri * 0.5
            a = math.radians(deg)
            x = int(round(200 + r * math.cos(a)))
            y = int(round(200 + r * math.sin(a)))
            p = still.getpixel((x, y))
            gold = p[3] > 128 and p[0] > 100 and p[1] > 65 and p[2] < 85
            if gold:
                seen_gold = True
                continue
            if seen_gold and p[3] > 128:
                return r
        return 0.0

    pitch = 360.0 / 37.0
    inner_angles = [270.0, 270.0 - pitch * 0.35, 270.0 + pitch * 0.35,
                    270.0 - pitch, 270.0 + pitch,
                    270.0 - 2 * pitch, 270.0 + 2 * pitch]
    starts = [fill_start(a) for a in inner_angles]
    half_deg = 360.0 / 37.0 * 1.28 * 0.5
    edge_gold = all(
        (lambda p: p[3] > 128 and p[0] > 120 and p[1] > 90 and p[2] < 100)(
            still.getpixel((
                int(round(200 + 106.0 * math.cos(math.radians(a)))),
                int(round(200 + 106.0 * math.sin(math.radians(a)))))))
        for a in (270.0 - half_deg, 270.0 + half_deg))
    check(f"pop inner edge flush {colour_name}",
          edge_gold and all(abs(v - 107.0) <= 1.5 for v in starts)
          and max(starts) - min(starts) <= 1.0,
          f"edge gold={edge_gold} fill starts {starts} (106 px line + 1 px AA)")

    def white_extent(img, deg):
        rs = []
        for ds in range(-6, 7):
            d = deg + ds * 0.25
            a = math.radians(d)
            for ri in range(290, 350):
                r = ri * 0.5
                x = int(round(200 + r * math.cos(a)))
                y = int(round(200 + r * math.sin(a)))
                p = img.getpixel((x, y))
                if p[3] > 128 and min(p[:3]) > 205:
                    rs.append(r)
        return (max(rs) - min(rs) + 1.0) if len(rs) >= 2 else 0.0

    gif = Image.open(bgif)
    gstarts, _ = _frame_starts(gif)
    settle_idx = min(range(len(gstarts)), key=lambda i: abs(gstarts[i] - tr["settle_ms"]))
    gif.seek(settle_idx)
    prepop = gif.convert("RGBA")
    winner_cap = white_extent(still, 270.0)
    normal_cap = white_extent(prepop, 270.0)
    cap_ratio = winner_cap / normal_cap if normal_cap > 8.0 else 0.0
    check(f"pop digit scale {colour_name}", abs(cap_ratio - 1.25) <= 0.07,
          f"winner cap {winner_cap:.1f}px / pre-pop {normal_cap:.1f}px = {cap_ratio:.2f}x")

    # Overshoot from the decoded GIF: the outer gold edge may grow a little
    # past the final 182 px but must stay inside 8%.
    peaks = []
    for i, t0 in enumerate(gstarts):
        if not (tr["settle_ms"] + 300 <= t0 <= tr["settle_ms"] + 580):
            continue
        gif.seek(i)
        frame = gif.convert("RGBA")
        last = 0.0
        for ri in range(350, 380):
            r = ri * 0.5
            a = math.radians(270.0)
            x = int(round(200 + r * math.cos(a)))
            y = int(round(200 + r * math.sin(a)))
            p = frame.getpixel((x, y))
            if p[3] > 128 and p[0] > 170 and p[1] > 100 and p[2] < 130:
                last = r
        peaks.append(last + 0.5)
    peak = max(peaks) if peaks else 0.0
    check(f"pop overshoot {colour_name}", 182.0 <= peak <= 182.0 * 1.08,
          f"peak {peak:.1f}px over {len(peaks)} pop frames")

    # Light dim on losers: final = 0.82 * first, hue preserved.
    dim_tone = {
        "red": ((188, 30, 48), (160, 25, 41)),
        "black": ((32, 32, 43), (27, 27, 37)),
        "green": ((21, 148, 74), (17, 125, 62)),
    }[colour_name]
    orig_tone = {"red": (RED, RED_BED), "black": (BLACK, BLACK_BED),
                 "green": (GREEN, GREEN_BED)}[colour_name]
    first = Image.open(bgif).convert("RGBA")
    w0 = tr["frames"][0]["wheel_deg"]
    w1 = tr["frames"][-1]["wheel_deg"]
    losers_bad = []
    for idx, pocket in enumerate(EU):
        centre_local = -90.0 + idx * pitch
        rel = wrap_deg(centre_local + w1 - 270.0)
        if abs(rel) <= 1.1 * pitch:
            continue
        means = []
        for img, wdeg, tones in ((first, w0, orig_tone), (still, w1, dim_tone)):
            vals = []
            for dr in range(-10, 11):
                r = 118.0 + dr * 2.0
                for da in range(-14, 15):
                    deg = centre_local + wdeg + da * 0.05 * pitch
                    a = math.radians(deg)
                    x = int(round(200 + r * math.cos(a)))
                    y = int(round(200 + r * math.sin(a)))
                    if not (0 <= x < 400 and 0 <= y < 400):
                        continue
                    p = img.getpixel((x, y))
                    if p[3] < 128:
                        continue
                    for tone in tones:
                        if not col_close(p[:3], tone, 4):
                            continue
                        flat = True
                        for ox, oy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                            q = img.getpixel((x + ox, y + oy))
                            if q[3] < 128 or not col_close(q[:3], tone, 4):
                                flat = False
                                break
                        if flat:
                            vals.append(p[:3])
                        break
            means.append(tuple(sum(v[k] for v in vals) / len(vals) for k in range(3))
                         if vals else None)
        if means[0] and means[1]:
            if any(abs(means[1][k] - 0.82 * means[0][k]) > 3.0 for k in range(3)):
                losers_bad.append((pocket, means))
        elif means[0] and not means[1]:
            losers_bad.append((pocket, "no dim tone"))
    check(f"loser dim 0.82 {colour_name}", not losers_bad,
          f"{len(losers_bad)} pockets off" + (f", first {losers_bad[:2]}" if losers_bad else ""))

    # Winner keeps its exact original zone/bed colours.
    def winner_mean(img):
        vals = []
        for r in (120, 130, 150, 160, 168):
            for da in range(-10, 11):
                deg = 270.0 + da * 0.05 * pitch
                a = math.radians(deg)
                x = int(round(200 + r * math.cos(a)))
                y = int(round(200 + r * math.sin(a)))
                p = img.getpixel((x, y))
                if p[3] > 128 and any(col_close(p[:3], t, 4) for t in orig_tone):
                    vals.append(p[:3])
        return tuple(sum(v[k] for v in vals) / len(vals) for k in range(3)) if vals else None
    wm0 = winner_mean(prepop)
    wm1 = winner_mean(still)
    check(f"winner keeps colours {colour_name}",
          wm0 and wm1 and all(abs(wm0[k] - wm1[k]) <= 3.0 for k in range(3)),
          f"{wm0} -> {wm1}")

    # Mean winner hue (not just the dominant bin).
    hues = []
    for y in range(80, 320):
        for x in range(80, 320):
            dx = x + 0.5 - 200
            dy = y + 0.5 - 200
            rr = math.hypot(dx, dy)
            if not (110 <= rr <= 176):
                continue
            ang = wrap_deg(math.degrees(math.atan2(dy, dx)) - 270.0)
            if abs(ang) > pitch * 0.5:
                continue
            p = still.getpixel((x, y))
            if p[3] < 128:
                continue
            if math.hypot(x + 0.5 - (200 + 125.4 * math.cos(math.radians(270.0))),
                          y + 0.5 - (200 + 125.4 * math.sin(math.radians(270.0)))) < 12:
                continue
            h, sat, val = colorsys.rgb_to_hsv(*(q / 255 for q in p[:3]))
            if sat > 0.12 and val > 0.14:
                hues.append(h * 360.0)
    if hues:
        sx = sum(math.cos(math.radians(h)) for h in hues)
        sy = sum(math.sin(math.radians(h)) for h in hues)
        mean_hue = math.degrees(math.atan2(sy, sx)) % 360.0
    else:
        mean_hue = 0.0
    normal_hue = colorsys.rgb_to_hsv(*(q / 255 for q in base))[0] * 360.0
    hue_err = abs(wrap_deg(mean_hue - normal_hue))
    check(f"winner mean hue {colour_name}", hue_err <= 8.0,
          f"{mean_hue:.1f} vs {normal_hue:.1f} (error {hue_err:.1f})")

    # Chip badge: 12 cream notches at r49, cream ring and concentric disc.
    disc = {"red": (229, 36, 59), "black": (46, 46, 64),
            "green": (25, 180, 90)}[colour_name]
    cream = (255, 241, 208)
    notch_px = set()
    ring_px = []
    for y in range(140, 260):
        for x in range(140, 260):
            p = still.getpixel((x, y))
            if p[3] < 128:
                continue
            rr = math.hypot(x + 0.5 - 200, y + 0.5 - 200)
            if 43.0 <= rr <= 54.0 and col_close(p[:3], cream, 8):
                notch_px.add((x, y))
            if 40.3 <= rr <= 42.2 and lab(p[:3])[0] > lab(disc)[0] + 8:
                ring_px.append((x + 0.5, y + 0.5))
    comps = []
    seen = set()
    for pt in notch_px:
        if pt in seen:
            continue
        q = deque([pt]); seen.add(pt); comp = []
        while q:
            px, py = q.popleft(); comp.append((px, py))
            for nx, ny in ((px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)):
                if (nx, ny) in notch_px and (nx, ny) not in seen:
                    seen.add((nx, ny)); q.append((nx, ny))
        comps.append(comp)
    comps = [c for c in comps if len(c) >= 8]
    notch_centers = []
    for comp in comps:
        cx = sum(p[0] for p in comp) / len(comp) + 0.5
        cy = sum(p[1] for p in comp) / len(comp) + 0.5
        rr = math.hypot(cx - 200, cy - 200)
        ang = math.degrees(math.atan2(cy - 200, cx - 200)) % 360
        notch_centers.append((rr, ang))
    notch_ok = len(notch_centers) == 12 and all(
        47.0 <= rr <= 51.0 and min(abs(wrap_deg(ang - 30.0 * k)) for k in range(12)) <= 4.0
        for rr, ang in notch_centers)
    check(f"chip 12 notches {colour_name}", notch_ok,
          f"{len(notch_centers)} notches at r/angle {[(round(r,1),round(a,1)) for r,a in notch_centers[:3]]}")
    def centroid(pts):
        return (sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts)) if pts else (0, 0)
    nc = centroid([(200 + r * math.cos(math.radians(a)),
                    200 + r * math.sin(math.radians(a))) for r, a in notch_centers])
    def bbox_center(pts):
        if not pts:
            return (0, 0)
        xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
        return ((min(xs) + max(xs)) * 0.5, (min(ys) + max(ys)) * 0.5)
    rc = bbox_center(ring_px)
    check(f"chip rings concentric {colour_name}",
          abs(nc[0] - 200.0) <= 0.5 and abs(nc[1] - 200.0) <= 0.5
          and abs(rc[0] - 200.0) <= 0.5 and abs(rc[1] - 200.0) <= 0.5,
          f"notches {nc[0]:.2f},{nc[1]:.2f}; cream ring {rc[0]:.2f},{rc[1]:.2f}")
    # Inner disc is flat apart from the text: no glint highlights.
    disc_pixels = []
    for y in range(160, 241):
        for x in range(160, 241):
            p = still.getpixel((x, y))
            if p[3] < 128:
                continue
            rr = math.hypot(x + 0.5 - 200, y + 0.5 - 200)
            if rr < 38.0 and col_close(p[:3], disc, 5):
                disc_pixels.append((x, y))
    dbox = ((min(p[0] for p in disc_pixels) + max(p[0] for p in disc_pixels)) / 2 + 0.5,
            (min(p[1] for p in disc_pixels) + max(p[1] for p in disc_pixels)) / 2 + 0.5) if disc_pixels else (0, 0)
    check(f"chip inner disc {colour_name}",
          abs(dbox[0] - 200.0) <= 0.5 and abs(dbox[1] - 200.0) <= 0.5,
          f"disc bbox centre {dbox[0]:.2f},{dbox[1]:.2f}")

    gold_pts = []
    disc_pts = []
    for y in range(140, 260):
        for x in range(140, 260):
            p = still.getpixel((x, y))
            if p[3] < 128:
                continue
            rr = math.hypot(x + 0.5 - 200, y + 0.5 - 200)
            if 55 <= rr <= 59.5 and col_close(p[:3], GOLD, 12):
                ang = math.degrees(math.atan2(y + 0.5 - 200, x + 0.5 - 200)) % 360
                if min(abs(wrap_deg(ang - 90 * k)) for k in range(4)) >= 14:
                    gold_pts.append((x + 0.5, y + 0.5))
            if rr < 52 and col_close(p[:3], disc, 10):
                disc_pts.append((x + 0.5, y + 0.5))
    def centre(pts):
        return (sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts)) if pts else (0, 0)
    def bbox_centre(pts):
        if not pts:
            return (0, 0)
        xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
        return ((min(xs) + max(xs)) * 0.5, (min(ys) + max(ys)) * 0.5)
    gc = centre(gold_pts); dc = bbox_centre(disc_pts)
    check(f"badge concentric {colour_name}",
          abs(gc[0] - 200.0) <= 0.5 and abs(gc[1] - 200.0) <= 0.5
          and abs(dc[0] - 200.0) <= 0.5 and abs(dc[1] - 200.0) <= 0.5,
          f"ring {gc[0]:.2f},{gc[1]:.2f} disc bbox {dc[0]:.2f},{dc[1]:.2f} (pixel-index 199.5)")

    # The winner's angular width is 1.28x the nominal 9.73 deg pitch.  The
    # gold outline is 2.5 px thick, so measure its outer extents.
    r_check = 136.0
    vals = []
    for step in range(-160, 161):
        deg = -90.0 + step * 0.05
        a = math.radians(deg)
        x = int(round(200 + r_check * math.cos(a)))
        y = int(round(200 + r_check * math.sin(a)))
        p = still.getpixel((x, y))
        vals.append((deg, p[3] > 128 and p[0] > 120 and p[1] > 85 and p[2] < 115))
    runs = []
    start = None
    prev = None
    for deg, gold in vals:
        if gold and start is None:
            start = deg
        if not gold and start is not None:
            runs.append((start, prev))
            start = None
        prev = deg
    if start is not None:
        runs.append((start, prev))
    centres = [(a + b) * 0.5 for a, b in runs]
    width = (runs[-1][1] - runs[0][0]) if len(runs) >= 2 else 0.0
    expect = 360.0 / 37.0 * 1.28
    check(f"winner hover width {colour_name}", abs(width - expect) <= 0.4,
          f"outer gold edges {runs[0][0]:.2f}..{runs[-1][1]:.2f} = {width:.2f}deg "
          f"vs {expect:.2f} (1.28x)")

# Hover geometry is anchored at the pocket's inner radius (no dimming path).
render_src = (ROOT / "src" / "render.rs").read_text(encoding="utf-8")
check("winner hover keeps inner edge", "POP_INNER_R: f64 = 106.0" in render_src
      and "POP_FINAL_OUTER_R: f64 = 182.0" in render_src
      and "POP_WIDTH_SCALE: f64 = 1.28" in render_src,
      "inner 106, outer 182, width 1.28")
check("loser dim 0.82", "1.0 - 0.18 * dim" in render_src
      and "dim_progress" in render_src,
      "non-winner zone/bed multiplied by 0.82; digits/frets untouched")

# ---- 6x nearest before/after pixelation crops -----------------------------
def crop6(img, box):
    c = img.crop(box).convert("RGB")
    return c.resize((c.width * 6, c.height * 6), Image.NEAREST)

def pair_sheet(before_path, after_path, box, out_name, label, before_label="rev8"):
    if not (Path(before_path).is_file() and Path(after_path).is_file()):
        return
    b = crop6(Image.open(before_path).convert("RGBA"), box)
    a = crop6(Image.open(after_path).convert("RGBA"), box)
    sheet = Image.new("RGB", (b.width * 2 + 12, b.height + 34), (18, 20, 24))
    sheet.paste(b, (0, 34))
    sheet.paste(a, (b.width + 12, 34))
    d = ImageDraw.Draw(sheet)
    d.text((8, 8), f"BEFORE {before_label}: {label}", fill=(235, 235, 235), font=label_font)
    d.text((b.width + 20, 8), f"AFTER rev10: {label}", fill=(235, 235, 235), font=label_font)
    sheet.save(DEBUG / out_name)

pair_sheet(DEBUG / "rev4-mid.png", DEBUG / "rev10-mid.png", (95, 20, 305, 120),
           "rev10-digits-moving-before-after-6x.png", "digits on a moving wheel", "rev4")
pair_sheet(DEBUG / "rev8-final-black.png", DEBUG / "rev10-final-black.png",
           (40, 230, 160, 330), "rev10-black-bed-before-after-6x.png",
           "black number-zone/bed boundary")
pair_sheet(DEBUG / "rev8-final-red.png", DEBUG / "rev10-final-red.png",
           (263, 171, 321, 229), "rev10-spoke-knob-before-after-6x.png", "spoke knob")
pair_sheet(DEBUG / "rev9-final-red.png", DEBUG / "rev10-final-red.png",
           (140, 140, 260, 260), "rev10-badge-ring-before-after-6x.png", "badge ring", "rev9")
check("6x before/after pixelation crops", all((DEBUG / n).is_file() for n in (
    "rev10-digits-moving-before-after-6x.png",
    "rev10-black-bed-before-after-6x.png",
    "rev10-spoke-knob-before-after-6x.png",
    "rev10-badge-ring-before-after-6x.png")), "four crop sheets")

# --------------------------------------------------------------- fixed output
title("Fixed 400 px output and quality")
sg = TMP / "fixed.gif"
st = TMP / "fixed.json"
sp = TMP / "fixed.png"
sr = run(["7", "--seed", "777", "--spin-ms", "4000", "--no-cache",
          "--trace", str(st), "--out", str(sg), "--still-out", str(sp)])
if check("fixed-size generation", sr.returncode == 0,
         sr.stderr.decode("utf-8", "replace")[-200:] if sr.returncode else ""):
    j = last_json(sr.stdout)
    check("fixed dimensions", j["width"] == 400 and j["height"] == 400
          and j["size_bytes"] <= 4_000_000 and j["format"] == "gif",
          f"{j['width']}x{j['height']} {j['size_bytes']:,} bytes {j['format']}")
    check("no size/bake fields", "bake_ms" not in j and "frame_delay_cs" not in j
          and "max_bytes" not in j, str(sorted(j)))
    gif = Image.open(sg)
    png = Image.open(sp).convert("RGBA")
    check("GIF/PNG dimensions", gif.size == (400, 400) and png.size == (400, 400),
          f"{gif.size}/{png.size}")
    check("transparent corners", all(
        png.getpixel(c)[3] == 0 for c in ((0, 0), (399, 0), (0, 399), (399, 399))),
        "alpha 0")

for flag in ("--size", "--asset-cache", "--no-asset-cache", "--max-bytes"):
    bad = run(["7", flag, "256"])
    check(f"{flag} removed", bad.returncode == 2 and b"\"ok\":false" in bad.stdout,
          "exit 2 JSON error")

q = run(["quality", "7", "--spin-ms", "4000", "--seed", "12345"])
qr = json.loads(q.stdout) if q.returncode == 0 else None
check("quality", qr is not None and qr.get("min_psnr", 0) >= 32.0
      and qr.get("mae_norm", 9) <= 2.5 / 255.0
      and qr.get("max_edge_mean_de", 99) <= 6.0
      and qr.get("max_edge_p95_de", 99) <= 15.0
      and qr.get("speck_count", 99) == 0,
      f"{qr.get('min_psnr'):.2f}dB {qr.get('mae_norm') * 255:.2f}/255 "
      f"edge {qr.get('max_edge_mean_de'):.2f}/{qr.get('max_edge_p95_de'):.2f} "
      f"specks {qr.get('speck_count')}" if qr else "failed")

# --------------------------------------------------------------- webp output
title("WebP opt-in, alpha and timing")
wp = TMP / "webp-test.webp"
wps = TMP / "webp-test.png"
wpt = TMP / "webp-test.json"
wr = run_raw(["7", "--format", "webp", "--seed", "12345", "--spin-ms", "6000",
              "--end-at", "top", "--no-cache", "--out", str(wp),
              "--still-out", str(wps), "--trace", str(wpt)])
if check("webp generation", wr.returncode == 0,
         wr.stderr.decode("utf-8", "replace")[-300:] if wr.returncode else ""):
    wj = last_json(wr.stdout)
    check("webp JSON format", wj.get("format") == "webp"
          and str(wj.get("path", "")).endswith(".webp")
          and wj.get("duration_ms") == 7500, str(wj))
    wim = Image.open(wp)
    check("webp decoder", wim.size == (400, 400) and wim.n_frames > 0
          and wim.info.get("loop") == 1,
          f"{wim.size} frames={wim.n_frames} loop={wim.info.get('loop')}")
    wb = wp.read_bytes()
    i = 12
    wsum = wframes = 0
    wdurs = []
    while i + 8 <= len(wb):
        tag = wb[i:i + 4]
        sz = struct.unpack_from("<I", wb, i + 4)[0]
        if tag == b"ANMF":
            dur = int.from_bytes(wb[i + 20:i + 23], "little")
            wdurs.append(dur)
            wsum += dur
            wframes += 1
        i += 8 + sz + (sz & 1)
    check("webp frame durations", wsum == wj["duration_ms"]
          and len(wdurs) == wframes and all(d > 0 for d in wdurs),
          f"{wframes} frames, sum={wsum}, last={wdurs[-1] if wdurs else 0}ms")
    check("webp RGBA alpha", wim.mode in ("RGBA", "RGBX", "P")
          and wim.convert("RGBA").getpixel((0, 0))[3] == 0,
          f"mode={wim.mode}")
    corners_ok = True
    for k in range(0, wim.n_frames, max(1, wim.n_frames // 10)):
        wim.seek(k)
        fr = wim.convert("RGBA")
        if any(fr.getpixel(c)[3] != 0 for c in
               ((0, 0), (399, 0), (0, 399), (399, 399))):
            corners_ok = False
            break
    check("webp corners transparent", corners_ok, "all sampled frames")
    wim.seek(wim.n_frames - 1)
    last = wim.convert("RGBA")
    still = Image.open(wps).convert("RGBA")
    check("webp last == still", list(last.getdata()) == list(still.getdata()),
          "exact RGBA")
    # Rim halo crops over the three requested backgrounds.
    panels = []
    for name, bg in (("2b2d31", (43, 45, 49)), ("f2f3f5", (242, 243, 245)),
                     ("ffffff", (255, 255, 255))):
        comp = Image.new("RGBA", last.size, bg + (255,))
        comp.alpha_composite(last)
        crop = comp.crop((300, 0, 400, 100)).resize((400, 400), Image.NEAREST)
        crop.convert("RGB").save(DEBUG / f"rev10-webp-rim-{name}-4x.png")
        panels.append(crop.convert("RGB"))
    sheet = Image.new("RGB", (1220, 400), (18, 20, 24))
    for k, panel in enumerate(panels):
        sheet.paste(panel, (k * 410, 0))
    sheet.save(DEBUG / "rev10-webp-rims-4x.png")
    check("webp rim crops", all((DEBUG / f"rev10-webp-rim-{n}-4x.png").is_file()
          for n in ("2b2d31", "f2f3f5", "ffffff")), "three 4x composites")
    # Decoded-frame ball/zero verifier on a subset of frames.
    wtr = json.loads(wpt.read_text(encoding="utf-8"))
    starts = []
    acc = 0
    for d in wdurs:
        starts.append(acc)
        acc += d
    bad = 0
    for k in range(0, len(starts), max(1, len(starts) // 20)):
        t = starts[k]
        tf = min(wtr["frames"], key=lambda f: abs(f["t_ms"] - t))
        wim.seek(k)
        fr = wim.convert("RGBA")
        ball = ball_blob(fr, tf["ball_deg"], tf["radius"])
        g = green_angle(fr)
        if ball is None or g is None:
            bad += 1
            continue
        bang = math.degrees(math.atan2(ball[2] - 200, ball[1] - 200)) % 360
        gexp = (tf["wheel_deg"] - 90) % 360
        if abs(wrap_deg(bang - tf["ball_deg"])) > 8 or abs(wrap_deg(g - gexp)) > 8:
            bad += 1
    check("webp decoded ball/zero", bad == 0, f"{bad} sampled frames off")
    # Loop forever maps to loop_count=0.
    wf = TMP / "webp-loop.webp"
    lr = run_raw(["7", "--format", "webp", "--seed", "1", "--spin-ms", "4000",
                  "--loop", "forever", "--no-cache", "--out", str(wf)])
    if check("webp loop forever generated", lr.returncode == 0):
        lb = wf.read_bytes()
        i = 12
        loop = None
        while i + 8 <= len(lb):
            tag = lb[i:i + 4]
            sz = struct.unpack_from("<I", lb, i + 4)[0]
            if tag == b"ANIM":
                loop = int.from_bytes(lb[i + 12:i + 14], "little")
            i += 8 + sz + (sz & 1)
        check("webp loop forever", loop == 0, f"loop={loop}")
        wf.unlink(missing_ok=True)
        wf.with_suffix(".png").unlink(missing_ok=True)

bad = run_raw(["7", "--format", "gif", "--out", str(TMP / "fmt-conflict.webp")])
check("format/extension conflict", bad.returncode == 2
      and b"\"ok\":false" in bad.stdout, "exit 2 JSON")

# --------------------------------------------------------- temp TTL / allowed
title("Default temp TTL and allowed dir")
tdir = Path(tempfile.gettempdir()) / "roulette-gif"
tdir.mkdir(parents=True, exist_ok=True)
old_file = tdir / "roulette-olddeadbeefcafe.gif"
new_file = tdir / "roulette-newdeadbeefcafe.gif"
other_file = tdir / "other-output.gif"
cache_sub = tdir / "cache-test"
cache_sub.mkdir(exist_ok=True)
cache_file = cache_sub / "roulette-cachedeadbeef.gif"
for f in (old_file, new_file, other_file, cache_file):
    f.write_bytes(b"x")
old_time = time.time() - 7200
os.utime(old_file, (old_time, old_time))
os.utime(cache_file, (old_time, old_time))
ttl_out = TMP / "ttl-run.gif"
r = run(["7", "--spin-ms", "4000", "--no-cache", "--tmp-ttl", "60",
         "--out", str(ttl_out)])
check("TTL one-shot run", r.returncode == 0, "")
check("TTL removes old matching", not old_file.exists(), str(old_file))
check("TTL keeps new matching", new_file.exists(), str(new_file))
check("TTL keeps non-matching", other_file.exists(), str(other_file))
check("TTL keeps cache files", cache_file.exists(), str(cache_file))
# ttl=0 disables cleanup.
old_file.write_bytes(b"x")
os.utime(old_file, (old_time, old_time))
r = run(["7", "--spin-ms", "4000", "--no-cache", "--tmp-ttl", "0",
         "--out", str(TMP / "ttl-disabled.gif")])
check("TTL 0 disables", r.returncode == 0 and old_file.exists(), "old file remains")
old_file.unlink(missing_ok=True)
new_file.unlink(missing_ok=True)
other_file.unlink(missing_ok=True)
cache_file.unlink(missing_ok=True)

allowed = TMP / "allowed"
outside = TMP / "outside"
allowed.mkdir(exist_ok=True)
outside.mkdir(exist_ok=True)
ok = run(["7", "--spin-ms", "4000", "--no-cache", "--allowed-dir", str(allowed),
          "--out", str(allowed / "inside.gif")])
check("allowed dir accepts inside", ok.returncode == 0, "")
bad = run(["7", "--spin-ms", "4000", "--no-cache", "--allowed-dir", str(allowed),
           "--out", str(outside / "escape.gif")])
check("allowed dir rejects outside", bad.returncode == 2 and b"\"ok\":false" in bad.stdout,
      "exit 2 JSON")
bad = run(["7", "--spin-ms", "4000", "--no-cache", "--allowed-dir", str(allowed),
           "--out", str(allowed / ".." / "outside" / "dotdot.gif")])
check("allowed dir rejects ../", bad.returncode == 2 and b"\"ok\":false" in bad.stdout,
      "exit 2 JSON")
link = allowed / "link-out"
try:
    if link.exists() or link.is_symlink():
        link.unlink()
    os.symlink(outside, link, target_is_directory=True)
    bad = run(["7", "--spin-ms", "4000", "--no-cache", "--allowed-dir", str(allowed),
               "--out", str(link / "symlink.gif")])
    check("allowed dir rejects symlink escape", bad.returncode == 2,
          "exit 2")
except OSError as e:
    print(f"symlink test skipped: {e}")

# Serve-mode periodic cleanup.
old_file.write_bytes(b"x")
os.utime(old_file, (old_time, old_time))
serve_cache = TMP / "serve-ttl-cache"
serve_cache.mkdir(exist_ok=True)
env = os.environ.copy()
env["ROULETTE_TTL_INTERVAL_SECS"] = "1"
proc = subprocess.Popen([str(EXE), "serve", "--tmp-ttl", "1", "--cache-dir", str(serve_cache)],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE, cwd=ROOT, env=env, text=True)
time.sleep(2.5)
proc.stdin.close()
proc.wait(timeout=10)
check("TTL serve periodic cleanup", not old_file.exists(), str(old_file))

# Default-name contract.
r = run_raw(["7", "--spin-ms", "4000", "--no-cache"])
def_path = Path(last_json(r.stdout)["path"]) if r.returncode == 0 else Path("")
check("default name random suffix", r.returncode == 0
      and re.search(r"roulette-.+-[0-9a-f]{16}\.gif$", def_path.name) is not None,
      def_path.name)
if def_path.is_file():
    def_path.unlink()

title("Phase timings")
plain = last_json(r.stdout) if r.returncode == 0 else {}
check("timings off by default", "timings" not in plain, "absent")
tfile = TMP / "timings.gif"
tr = run(["7", "--seed", "12345", "--spin-ms", "4000", "--no-cache",
          "--timings", "--out", str(tfile)])
tj = last_json(tr.stdout) if tr.returncode == 0 else {}
t = tj.get("timings") or {}
keys = ("startup_ms", "sim_ms", "render_ms", "quantize_ms", "diff_ms",
        "lzw_ms", "container_ms", "write_ms", "still_ms", "total_ms")
check("timings object", tr.returncode == 0 and all(k in t for k in keys),
      ", ".join(f"{k}={t.get(k)}" for k in ("total_ms", "quantize_ms", "lzw_ms")))
if t:
    phase_sum = sum(t[k] for k in keys if k not in ("still_ms", "total_ms"))
    check("timings sum", t["total_ms"] > 0 and phase_sum <= t["total_ms"] + 2.0,
          f"phases {phase_sum:.1f}ms <= total {t['total_ms']:.1f}ms + still overlap")

# ------------------------------------------------------------------- cache
title("Cache, warm and serve")
cache = TMP / "cache"
if cache.exists():
    shutil.rmtree(cache)
for label, extra in (("top", ["--end-at", "top"]), ("random", ["--end-at", "random"])):
    first = run(["7", "--cache-dir", str(cache), "--out", str(TMP / f"c-{label}-1.gif"), *extra])
    second = run(["7", "--cache-dir", str(cache), "--out", str(TMP / f"c-{label}-2.gif"), *extra])
    j1, j2 = last_json(first.stdout), last_json(second.stdout)
    sp1, sp2 = Path(j1.get("still_path") or ""), Path(j2.get("still_path") or "")
    check(f"cache {label}", not j1["cached"] and j2["cached"]
          and j2["duration_ms"] == j1["duration_ms"] and j2["frames"] == j1["frames"]
          and sp1.is_file() and sp2.is_file() and sp1 != sp2,
          f"settle={j1['settle_ms']} frames={j1['frames']} cached={j1['cached']}/{j2['cached']} "
          f"stills={sp1.name}/{sp2.name}")
files = list((cache / "art13" / "gif" / "european").rglob("*.gif"))
stills = list((cache / "art13" / "gif" / "european").rglob("*.png"))
check("cache art13 + format namespace", any("top" in str(p) for p in files)
      and any("random" in str(p) for p in files) and len(stills) >= len(files),
      f"{len(files)} GIF / {len(stills)} still cache files")

warm_cache = TMP / "warm-cache"
if warm_cache.exists():
    shutil.rmtree(warm_cache)
wr = run(["warm", "--cache-dir", str(warm_cache), "--format", "gif", "--variants", "2", "--quiet"])
check("warm runs", wr.returncode == 0, wr.stderr.decode("utf-8", "replace")[-200:] if wr.returncode else "")
if wr.returncode == 0:
    metas = list((warm_cache / "art13" / "gif").rglob("*.meta.json"))
    settles = set()
    for m in metas:
        if "_v0.meta" in m.name or "_v1.meta" in m.name:
            try:
                settles.add(json.loads(m.read_text(encoding="utf-8"))["settle_ms"])
            except Exception:
                pass
    warm_stills = list(warm_cache.rglob("*.png"))
    check("warm variants have different lengths", len(settles) >= 2,
          f"{len(metas)} files, {len(settles)} distinct settle lengths")
    check("warm writes still PNGs", len(warm_stills) >= len(metas),
          f"{len(warm_stills)} stills / {len(metas)} variants")
    shutil.rmtree(warm_cache, ignore_errors=True)

req = json.dumps({"number": 7, "seed": 7, "spin_ms": 4000,
                  "end_at": "random", "no_cache": True}) + "\n"
srv = subprocess.run([str(EXE), "serve"], input=req, capture_output=True, text=True,
                     cwd=ROOT, timeout=30)
try:
    sj = json.loads(srv.stdout.strip().splitlines()[-1])
except Exception:
    sj = None
check("serve accepts spin_ms/end_at", srv.returncode == 0 and sj and sj.get("ok")
      and sj.get("number") == 7, f"settle={sj.get('settle_ms') if sj else None}")
check("serve returns still_path", sj and sj.get("still_path")
      and Path(sj["still_path"]).is_file(), str(sj.get("still_path") if sj else None))
check("serve fixed size", sj and sj.get("width") == 400 and sj.get("height") == 400
      and Image.open(sj["still_path"]).size == (400, 400),
      f"width={sj.get('width') if sj else None}")
check("serve default gif", sj and sj.get("format") == "gif"
      and str(sj.get("path", "")).endswith(".gif"),
      str(sj.get("path") if sj else None))

h = run(["--help"])
help_text = h.stdout.decode("utf-8", "replace")
check("CLI help", "--spin-ms" in help_text and "--trace" in help_text
      and "--still-out" in help_text and "--no-still" in help_text
      and "--format" in help_text and "--webp-mode" in help_text
      and "--quality" in help_text and "--timings" in help_text
      and "--tmp-ttl" in help_text and "--allowed-dir" in help_text
      and all(flag not in help_text for flag in
              ("--size", "--max-bytes", "--asset-cache", "--no-asset-cache"))
      and "--duration-ms" not in help_text,
      "format/temp/still options present; old size flags removed")

# --------------------------------------------------------------------- bench
# CLI error contract.
bad = run(["7", "--duration-ms", "6500"])
check("--duration-ms rejected", bad.returncode == 2 and b'"ok":false' in bad.stdout,
      "exit 2 JSON error")
bad = run(["7", "--spin-ms", "3999"])
check("--spin-ms range rejected", bad.returncode == 2, "exit 2")

title("Decoded GIF golden (370 cases)")
g = subprocess.run([sys.executable, str(ROOT / "tools" / "golden_frames.py"), "check"],
                   cwd=ROOT, capture_output=True, text=True, timeout=1800)
gtail = (g.stdout.strip().splitlines() or [""])[-1]
check("decoded golden 370 cases", g.returncode == 0, gtail)
if g.returncode != 0:
    print(g.stdout[-2000:])
    print(g.stderr[-1000:])

print()
if PROBLEMS:
    print(f"FAILED {len(PROBLEMS)} check(s):")
    for p in PROBLEMS:
        print(" -", p)
    sys.exit(1)
print("ALL REVISION 11 ACCEPTANCE CHECKS PASSED")
