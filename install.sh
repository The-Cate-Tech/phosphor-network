#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Dennis Walter Godowsky
#
# Build and install Phosphor Network from source.
#
#   ./install.sh               build (as you) and install (asks for sudo)
#   ./install.sh --uninstall   remove everything this script installed
#
# Rocky/RHEL 10 (the first line turns on the CRB repository, which has the GTK build files):
#   sudo dnf config-manager --set-enabled crb
# Rocky/RHEL 10 and Fedora:
#   sudo dnf install cargo rust gtk4-devel libadwaita-devel NetworkManager-wifi dnsmasq iw nftables polkit
# Arch:
#   sudo pacman -S --needed rust gcc pkgconf gtk4 libadwaita networkmanager dnsmasq iw nftables polkit
# Debian 13 / Ubuntu 24.04 (their own Rust is too old: use rustup, or the AppImage):
#   sudo apt install gcc pkg-config libgtk-4-dev libadwaita-1-dev network-manager dnsmasq-base iw nftables pkexec

set -euo pipefail
cd "$(dirname "$0")"

APP=io.github.the_cate_tech.PhosphorNetwork
PREFIX=/usr/local
HELPER=/usr/libexec/phosphor-network-helper
POLKIT=/usr/share/polkit-1/actions/$APP.policy

files=(
  "$PREFIX/bin/phosphor-network"
  "$HELPER"
  "$POLKIT"
  "$PREFIX/share/applications/$APP.desktop"
  "$PREFIX/share/metainfo/$APP.metainfo.xml"
  "$PREFIX/share/icons/hicolor/scalable/apps/$APP.svg"
)
for z in 16 24 32 48 64 128 256 512; do
  files+=("$PREFIX/share/icons/hicolor/${z}x${z}/apps/$APP.png")
done

if [ "${1:-}" = "--uninstall" ]; then
  echo "Removing Phosphor Network. Stopping the hotspot and clearing its rules first."
  nmcli connection down id "Phosphor Hotspot" >/dev/null 2>&1 || true
  [ -x "$HELPER" ] && sudo "$HELPER" clear || true
  nmcli connection delete id "Phosphor Hotspot" >/dev/null 2>&1 || true
  sudo rm -f "${files[@]}"
  sudo gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" 2>/dev/null || true
  echo "Removed. Your settings remain in ~/.config/phosphor-network (delete it if you like)."
  exit 0
fi

PATH="$PATH:/usr/sbin:/sbin"   # Debian keeps iw, nft and dnsmasq there
for tool in cargo nmcli iw nft dnsmasq pkexec; do
  command -v "$tool" >/dev/null || { echo "Missing: $tool (see the top of this script for the packages)"; exit 1; }
done

need=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
have=$(cargo --version | awk '{print $2}')
if [ "$(printf '%s\n%s\n' "$need" "$have" | sort -V | head -1)" != "$need" ]; then
  echo "This needs Rust $need or newer and you have $have. Get a newer one from https://rustup.rs, or use the AppImage."
  exit 1
fi

echo "Building (release)…"
PHOSPHOR_NETWORK_HELPER="$HELPER" cargo build --release --locked

echo "Installing (sudo)…"
sudo install -Dm755 target/release/phosphor-network "$PREFIX/bin/phosphor-network"
sudo install -Dm755 target/release/phosphor-network-helper "$HELPER"
sudo install -Dm644 data/$APP.policy "$POLKIT"
sudo install -Dm644 data/$APP.desktop "$PREFIX/share/applications/$APP.desktop"
sudo install -Dm644 data/$APP.metainfo.xml "$PREFIX/share/metainfo/$APP.metainfo.xml"
sudo install -Dm644 data/icons/hicolor/scalable/apps/$APP.svg "$PREFIX/share/icons/hicolor/scalable/apps/$APP.svg"
for z in 16 24 32 48 64 128 256 512; do
  sudo install -Dm644 data/icons/hicolor/${z}x${z}/apps/$APP.png "$PREFIX/share/icons/hicolor/${z}x${z}/apps/$APP.png"
done
# SELinux: give the helper the normal label for system binaries.
command -v restorecon >/dev/null && sudo restorecon "$HELPER" "$PREFIX/bin/phosphor-network" 2>/dev/null || true
sudo gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" 2>/dev/null || true

echo
"$PREFIX/bin/phosphor-network" --selftest
echo
echo "Installed. Start it from your app menu or run: phosphor-network"
