#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Dennis Walter Godowsky
"""Write the Phosphor Network icon: an SVG plus every PNG size.

The signature Phosphor dark tile with an Ethernet (RJ45) plug at the top and
its cable running out the bottom. Between them: "Network" in phosphor green,
Inter Bold, with a green wrench beside it. At 16 and 24 px the word and wrench
are dropped (Design Guide rule).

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
TILE_TOP = "#1a1e27"


def svg(with_word: bool) -> str:
    """Dark Phosphor tile; an RJ45 plug at the top, its cable running out the
    bottom, and between them "Network" in phosphor green with a green wrench."""
    pins = "".join(
        f'<rect x="{190 + i * 18}" y="95" width="8" height="32" rx="2" fill="{WHITE}" opacity="0.9"/>'
        for i in range(8)
    )
    if with_word:
        middle = f"""
  <g filter="url(#glow)">
    <text x="216" y="306" text-anchor="middle" font-family="Inter, 'Noto Sans', 'DejaVu Sans', sans-serif"
          font-weight="700" font-size="70" letter-spacing="-1" fill="{GREEN}">Network</text>
    <g transform="translate(424 280) rotate(45)" fill="{GREEN}" mask="url(#notch)">
      <rect x="-8" y="-4" width="16" height="64" rx="8"/>
      <circle cx="0" cy="-22" r="24"/>
    </g>
  </g>"""
    else:
        middle = ""
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <defs>
    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{TILE_TOP}"/><stop offset="1" stop-color="{BLACK}"/>
    </linearGradient>
    <mask id="notch" maskUnits="userSpaceOnUse" x="-60" y="-60" width="120" height="140">
      <rect x="-60" y="-60" width="120" height="140" fill="white"/>
      <rect x="-9" y="-60" width="18" height="36" fill="black"/>
    </mask>
    <filter id="glow" x="-20%" y="-40%" width="140%" height="180%">
      <feGaussianBlur stdDeviation="5" result="b"/>
      <feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>
  </defs>
  <rect x="16" y="16" width="480" height="480" rx="104" fill="url(#tile)"/>
  <!-- cable out the bottom -->
  <path d="M256 400 C256 440 250 470 236 496" stroke="#050608" stroke-width="40" fill="none"/>
  <path d="M243 400 C243 440 237 470 223 496" stroke="{WHITE}" stroke-width="3" fill="none" opacity="0.4"/>
  <!-- strain relief boot -->
  <path d="M206 356 L306 356 L290 412 L222 412 Z" fill="#050608" stroke="{EDGE}" stroke-width="4" stroke-linejoin="round"/>
  <path d="M220 376 H292 M226 394 H286" stroke="{WHITE}" stroke-width="3" opacity="0.5"/>
  <!-- RJ45 plug at the top -->
  <path d="M222 84 L222 64 Q222 56 230 56 L282 56 Q290 56 290 64 L290 84" fill="#050608" stroke="{EDGE}" stroke-width="5"/>
  <rect x="168" y="82" width="176" height="92" rx="16" fill="#050608" stroke="{EDGE}" stroke-width="5"/>
  <rect x="182" y="90" width="148" height="44" rx="6" fill="{FACE}"/>
  {pins}
  <rect x="196" y="174" width="120" height="20" fill="#050608" stroke="{EDGE}" stroke-width="4"/>
  <!-- the cable between plug and boot, behind the word -->
  <path d="M256 194 L256 356" stroke="#050608" stroke-width="30" opacity="{"0.55" if with_word else "1"}"/>
  {middle}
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
