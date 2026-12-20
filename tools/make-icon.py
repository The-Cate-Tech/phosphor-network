#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Dennis Walter Godowsky
"""Write the Phosphor Network icon: an SVG plus every PNG size.

The object: an Ethernet (RJ45) plug and its cable, drawn as a black modern
version of itself with white accent lines (the clip, the contact pins, the
strain relief). The word: "P-network" in phosphor green, Inter Bold,
centred on the plug. At 16 and 24 px the word is dropped (Design Guide rule).

    python3 tools/make-icon.py          # needs rsvg-convert for the PNGs
"""
import pathlib
import shutil
import subprocess

APP = "io.github.the_cate_tech.PhosphorNetwork"
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "data" / "icons" / "hicolor"

# Phosphor Modern tokens (copied from Phosphor Mic via Fi; never new hex values).
GREEN = "#4ade80"
WHITE = "#e3e6ec"
EDGE = "#262b35"
BLACK = "#0b0d10"
FACE = "#171a21"


def svg(with_word: bool) -> str:
    word = (
        f'<text x="256" y="300" text-anchor="middle" font-family="Inter, \'Noto Sans\', sans-serif" '
        f'font-weight="700" font-size="64" letter-spacing="-1.5" fill="{GREEN}">P-network</text>'
        if with_word
        else ""
    )
    # Contact pins: eight white lines across the plug's front face.
    pins = "".join(
        f'<rect x="{150 + i * 28}" y="84" width="12" height="46" rx="3" fill="{WHITE}" opacity="0.9"/>'
        for i in range(8)
    )
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <!-- cable -->
  <path d="M256 430 C256 470 250 490 236 512" stroke="{BLACK}" stroke-width="58" fill="none" stroke-linecap="butt"/>
  <path d="M256 430 C256 470 250 490 236 512" stroke="{WHITE}" stroke-width="3" fill="none" opacity="0.55" transform="translate(-22 0)"/>
  <!-- strain relief: tapered boot with white ribs -->
  <path d="M190 360 L322 360 L296 440 L216 440 Z" fill="{BLACK}" stroke="{WHITE}" stroke-width="4" stroke-linejoin="round"/>
  <path d="M206 384 H306 M214 408 H298" stroke="{WHITE}" stroke-width="4" opacity="0.7"/>
  <!-- plug body -->
  <rect x="80" y="60" width="352" height="310" rx="34" fill="{BLACK}" stroke="{WHITE}" stroke-width="6"/>
  <rect x="104" y="76" width="304" height="66" rx="12" fill="{FACE}" stroke="{EDGE}" stroke-width="2"/>
  {pins}
  <!-- latch clip on top -->
  <path d="M196 60 L196 26 Q196 14 208 14 L304 14 Q316 14 316 26 L316 60" fill="{BLACK}" stroke="{WHITE}" stroke-width="6" stroke-linejoin="round"/>
  <!-- seam line under the word -->
  <path d="M112 330 H400" stroke="{WHITE}" stroke-width="3" opacity="0.45"/>
  {word}
</svg>
"""


def main() -> None:
    scalable = OUT / "scalable" / "apps"
    scalable.mkdir(parents=True, exist_ok=True)
    (scalable / f"{APP}.svg").write_text(svg(True))
    small = ROOT / "build-aux" / "icon-small.svg"
    small.parent.mkdir(parents=True, exist_ok=True)
    small.write_text(svg(False))
    rsvg = shutil.which("rsvg-convert")
    if not rsvg:
        print("rsvg-convert not found: wrote the SVG only")
        return
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        d = OUT / f"{size}x{size}" / "apps"
        d.mkdir(parents=True, exist_ok=True)
        src = small if size <= 24 else scalable / f"{APP}.svg"
        subprocess.run([rsvg, "-w", str(size), "-h", str(size), "-o", str(d / f"{APP}.png"), str(src)], check=True)
    print("icon written:", OUT)


if __name__ == "__main__":
    main()
