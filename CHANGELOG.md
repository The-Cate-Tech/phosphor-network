# Changelog

## 0.1.2 — 2026-12-27

A bug-fix release after a full audit. First AppImage and Flatpak.

Fixed:

- **"No suitable device found" when starting the hotspot**, on PCs whose adapter works. The app
  now switches Wi-Fi on if it's off (common on a wired PC), takes over an adapter that
  NetworkManager was told to ignore, and names the missing package if NetworkManager has no
  Wi-Fi support.
- **On Debian, starting the hotspot failed or asked for a second password.** The connection is
  now saved as your own there.
- **An unblocked device couldn't come back** until the hotspot was restarted. Blocked devices
  now stay on the Wi-Fi network with no traffic at all, and Unblock works at once.
- **Direct mode had no internet while this PC's VPN was connected.** Hotspot traffic now
  takes the wired connection on its own route; this PC's traffic stays in the VPN.
- **Stop could remove the rules while the hotspot was still running.** The rules now go only
  once the hotspot is really off.
- **Hotspots started elsewhere (GNOME Settings, other tools) showed "Off".** They now show
  "Not enforced" in red, as documented, and can be stopped from the app.
- **"Protected" could be shown after another program flushed the firewall.** The app now
  checks that the rules are really loaded, every half minute.
- **The panic switch could ask for a password.** It no longer does. Neither do device names.
- **Restore traffic could fail** after blocking a device during a panic.
- **A cancelled password left a "Blocked" badge** on a device that wasn't blocked.
- **Tailscale could be selected as the VPN by itself** when it was up before the real VPN.
  Virtual machines' network taps could be, too.
- **Passwords containing `:` or `\` came back changed** the next time the app opened.
- **The device list rebuilt itself every three seconds** and could swallow a click. Rows now
  stay put and update in place.
- **Some sites could hang on hotspot devices** behind VPNs with small packets; packet size is
  now fitted to the tunnel.
- A DNS server that the kill switch would block is refused with an explanation.
- Leftover rules (hotspot stopped elsewhere, or after sleep) are pointed out, with a button.
- Errors are shown in full in a dialog instead of one cut-off line.
- The 5 GHz choice no longer resets when a network interface comes or goes.
- **WPA3 hotspots never started.** They do now, with the management-frame protection WPA3 requires.
- `phosphor-network --status | head -1` no longer crashes.
- The RPM now requires dnsmasq, NetworkManager-wifi and wpa_supplicant; without them the
  hotspot can't start. The Rust version needed to build is stated correctly (1.92).

New:

- The app's name, version and maker at the bottom of the window.
- Store listing: shorter summary, brand colours and pictures.
- AppImage and Flatpak. Both offer to set up the root helper on first start
  (docs/PACKAGING.md).

## 0.1.1 — 2026-12-21

First release with downloads (0.1.0 was tagged but not released).

- New icon in the Phosphor look: an Ethernet plug and cable on the dark tile, with
  "Network" and a wrench in phosphor green. Used by the RPM, `install.sh` and the app window.

## 0.1.0 — 2026-12-20

First release.

- Wi-Fi hotspot through NetworkManager, started only from the app, after the rules.
- VPN required by default: kernel kill switch, DNS through the tunnel, IPv6 closed, port 853 refused.
- Direct mode (deliberate, warned, never remembered) and a panic switch.
- Connected devices with data used; block and unblock.
- Adapter detection from kernel capabilities, with a shared quirks file and support tiers.
- Adapter report with MAC addresses removed.
- Privileged helper via polkit; every change journaled.
- Real-packet leak test in network namespaces.
- Phosphor Modern look; Ethernet-plug "P-network" icon.
