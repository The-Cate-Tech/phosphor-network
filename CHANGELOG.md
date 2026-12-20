# Changelog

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
