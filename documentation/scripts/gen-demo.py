#!/usr/bin/env python3
"""Render the one demo GIF and site icons from the real roulette-gif binary."""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
MEDIA = ROOT / "documentation" / "public" / "media"
EXE = Path(
    os.environ.get(
        "ROULETTE_BIN",
        ROOT / "target" / "release" / ("roulette-gif.exe" if os.name == "nt" else "roulette-gif"),
    )
)


def font(size: int, bold: bool = False):
    for path in (
        Path("C:/Windows/Fonts/segoeuib.ttf" if bold else "C:/Windows/Fonts/segoeui.ttf"),
        Path("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        Path("/System/Library/Fonts/Supplemental/Arial Bold.ttf" if bold else "/System/Library/Fonts/Supplemental/Arial.ttf"),
    ):
        if path.exists():
            return ImageFont.truetype(str(path), size)
    return ImageFont.load_default()


def circle(im: Image.Image, size: int) -> Image.Image:
    out = im.convert("RGBA").resize((size, size), Image.Resampling.LANCZOS)
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).ellipse((1, 1, size - 2, size - 2), fill=255)
    out.putalpha(mask)
    return out


def main() -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.mkdtemp(prefix="roulette-demo-"))
    try:
        gif = tmp / "demo.gif"
        png = tmp / "demo.png"
        proc = subprocess.run(
            [
                str(EXE),
                "17",
                "--seed",
                "1704",
                "--spin-ms",
                "4000",
                "--no-cache",
                "--out",
                str(gif),
                "--still-out",
                str(png),
            ],
            capture_output=True,
            cwd=ROOT,
        )
        if proc.returncode != 0:
            raise SystemExit(proc.stderr.decode("utf-8", "replace")[-800:])
        meta = json.loads(proc.stdout.decode().strip().splitlines()[-1])
        shutil.copyfile(gif, MEDIA / "demo.gif")
        shutil.copyfile(png, MEDIA / "demo-still.png")
        print(f"demo: {meta['number']} {meta['color']} {meta['size_bytes']:,} bytes")

        still = Image.open(png).convert("RGBA")
        circle(still, 256).save(MEDIA / "logo.png", optimize=True)
        circle(still, 64).save(MEDIA / "favicon.png", optimize=True)

        og = Image.new("RGB", (1200, 630), (44, 11, 16))
        d = ImageDraw.Draw(og)
        for y in range(630):
            t = y / 630
            d.line((0, y, 1200, y), fill=(int(44 + 30 * t), int(11 + 8 * t), int(16 + 10 * t)))
        wheel = still.resize((560, 560), Image.Resampling.LANCZOS)
        og.paste(wheel, (610, 35), wheel)
        d.text((72, 128), "roulette-gif", font=font(84, True), fill=(245, 197, 66))
        d.text((76, 238), "Give it a number.", font=font(54, True), fill=(255, 246, 223))
        d.text((76, 305), "Get a spinning GIF.", font=font(54, True), fill=(255, 246, 223))
        d.text((76, 410), "One command. One JSON line. Built for Discord bots.", font=font(27), fill=(215, 194, 162))
        og.save(MEDIA / "og.png", optimize=True, format="PNG")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    total = sum(p.stat().st_size for p in MEDIA.iterdir() if p.is_file())
    print(f"media total: {total / 1024 / 1024:.2f} MB")


if __name__ == "__main__":
    main()
