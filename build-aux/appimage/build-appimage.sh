#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build Phosphor-Network-<version>-x86_64.AppImage.
#
# Inside: the app, its root helper with the polkit policy, icon, desktop file,
# licenses. An AppImage can't install a root helper by itself, so the app
# offers "Set Up" on first start and installs those two files after asking
# for an administrator password (docs/PACKAGING.md). Nothing else is inside:
# GTK 4 and libadwaita come from the host (every supported distro has them),
# the same way Phosphor Networklm's AppImage works.
#
# Run from the repo root on the oldest distro you support (we build on
# Ubuntu 24.04 / glibc 2.39, so it runs on Rocky 10, Fedora 42+, Debian 13,
# Arch). Needs: cargo, curl.
set -euo pipefail
cd "$(dirname "$0")/../.."
ver=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
id=io.github.the_cate_tech.PhosphorNetwork
work=build-aux/appimage/work
app=$work/AppDir
out="dist/Phosphor-Network-$ver-x86_64.AppImage"
rm -rf "$app" && mkdir -p "$app/usr/bin" dist

cargo build --release --locked
install -m755 target/release/phosphor-network "$app/usr/bin/"
install -Dm755 target/release/phosphor-network-helper "$app/usr/libexec/phosphor-network/phosphor-network-helper"
install -Dm644 data/$id.policy "$app/usr/libexec/phosphor-network/$id.policy"
install -Dm644 data/$id.desktop "$app/usr/share/applications/$id.desktop"
install -Dm644 data/$id.metainfo.xml "$app/usr/share/metainfo/$id.appdata.xml"
for z in 16 24 32 48 64 128 256 512; do
  install -Dm644 data/icons/hicolor/${z}x${z}/apps/$id.png "$app/usr/share/icons/hicolor/${z}x${z}/apps/$id.png"
done
install -Dm644 data/icons/hicolor/scalable/apps/$id.svg "$app/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 LICENSE TRADEMARKS.md docs/LICENSING.md -t "$app/usr/share/licenses/phosphor-network/"
cp data/$id.desktop "$app/$id.desktop"
cp data/icons/hicolor/256x256/apps/$id.png "$app/$id.png"
cp data/icons/hicolor/256x256/apps/$id.png "$app/.DirIcon"

cat > "$app/AppRun" <<'RUN'
#!/bin/sh
# Phosphor Network AppImage launcher: GTK 4 and libadwaita from the host.
here="$(dirname "$(readlink -f "$0")")"
missing=""
for l in libgtk-4.so.1 libadwaita-1.so.0; do
  PATH="$PATH:/usr/sbin:/sbin" ldconfig -p 2>/dev/null | grep -q "$l" || missing="$missing $l"
done
if [ -n "$missing" ]; then
  echo "Phosphor Network needs these system libraries:$missing" >&2
  echo "See https://github.com/The-Cate-Tech/phosphor-network/blob/main/docs/PACKAGING.md" >&2
  exit 1
fi
export PHOSPHOR_NETWORK_BUNDLE="$here/usr/libexec/phosphor-network"
exec "$here/usr/bin/phosphor-network" "$@"
RUN
chmod +x "$app/AppRun"

tool=$work/appimagetool-x86_64.AppImage
if [ ! -x "$tool" ]; then
  curl -fL --retry 3 -o "$tool.part" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  mv "$tool.part" "$tool"
  chmod +x "$tool"
fi
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream "$app" "$out"
sha256sum "$out" | tee "$out.sha256"
