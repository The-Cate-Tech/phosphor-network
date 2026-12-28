# Packaging

| Package | Root helper | Best for |
|---|---|---|
| **RPM** (reference) | installed with the package | Rocky, RHEL, Fedora |
| **AppImage** | "Set Up" on first start | Debian 13, Ubuntu 24.04, Arch and others with GTK 4.14 and libadwaita 1.5 or newer |
| **Flatpak** | "Set Up" on first start | anywhere Flatpak runs |
| Source, vendored source | `install.sh` / `rpmbuild -ta` | building it yourself |

## The helper, and "Set Up"

Changing a firewall needs root. The window never runs as root; a small
helper does, started through polkit. It has to live on the real system
(`/usr/libexec/phosphor-network-helper`, with its polkit policy in
`/usr/share/polkit-1/actions/`).

The RPM installs both. An AppImage or Flatpak can't, so the app shows
**Set Up** when they're missing or from another version. It asks for an
administrator password once, copies the two files, and checks them by
SHA-256 on the root side before putting them in place. The same from a
terminal: `--setup-helper`, and `--remove-helper` before you delete the
AppImage or Flatpak. On systems with a read-only `/usr` (Silverblue and
relatives) Set Up can't write there; layer the RPM instead.

## What the Flatpak sandbox does and doesn't do

- **It has no network permission.** The app itself can't make a connection,
  and that is enforced, not promised.
- **It is not a security boundary.** The app's job is this PC's hotspot and
  firewall, so it runs `nmcli`, `iw`, `ip` and `pkexec` on the real system
  through `org.freedesktop.Flatpak`. A program with that permission can run
  anything you can.

## What the system needs

NetworkManager **with its Wi-Fi support** (`NetworkManager-wifi` on Rocky,
RHEL and Fedora), `wpa_supplicant`, `dnsmasq` (`dnsmasq-base` on Debian),
`iw`, `nftables`, `iproute2` and polkit. The RPM requires them all. The app
says so when one is missing.

## Building

```
rpmbuild -ta phosphor-network-VERSION-vendored.tar.gz
build-aux/appimage/build-appimage.sh
flatpak run org.flatpak.Builder --user --install --install-deps-from=flathub --force-clean flatpak-build build-aux/flatpak/io.github.the_cate_tech.PhosphorNetwork.yml
```

On Rocky and RHEL 10 the GTK build files are in the CRB repository
(`sudo dnf config-manager --set-enabled crb`). Rust 1.92 or newer.
`build-aux/check-glibc.sh` refuses a helper that needs a newer glibc than
Rocky 10 has, because the Flatpak's helper runs on the real system.
