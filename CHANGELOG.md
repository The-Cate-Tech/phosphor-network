# Changelog

## Unreleased

- Store listing: shorter summary, brand colours and pictures.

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
