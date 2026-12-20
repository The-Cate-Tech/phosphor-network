# Threat model

## What it protects against

| Risk | How |
|---|---|
| **VPN drops, devices fall back to your real IP** | The forward chain allows hotspot traffic out through the VPN interface only, then drops everything else. Tested with real packets (tests/leak-test.sh, sections 2 and 3). |
| **DNS leaks** (lookups bypassing the VPN) | All port-53 traffic from the hotspot is rewritten to the VPN's DNS server and leaves through the tunnel. With the VPN down it's dropped like everything else (section 4). |
| **IPv6 leaks** | IPv6 from and to the hotspot is dropped; the hotspot hands out no IPv6 addresses. |
| **Encrypted DNS on port 853** going around your choice of resolver | Refused (TCP reset), so devices fall back to plain DNS, which is captured. |
| **Devices phoning home without you knowing** | The device list shows who is connected and how much data each one moves. One click blocks a device. |
| **Something on the hotspot attacking this PC** | "Keep hotspot devices away from this PC" (on by default) drops everything from hotspot devices to the PC except DHCP and DNS. |
| **The app crashing or closing** | The rules live in the kernel, not in the app. Nothing changes when the app stops. |
| **Hotspot starting without rules** (at boot, on resume) | The NetworkManager connection is created with autoconnect off. Rules are always loaded before the hotspot starts. If a hotspot is running without rules anyway, the status shows **Not enforced** in red. |
| **Command injection through the helper** | The helper (root) accepts no rule text. Interface names, MAC addresses and the DNS address are checked against strict patterns; the rules are built inside the helper. Hostile input is part of the tests. |

## What it does NOT protect against

Say this plainly so nobody relies on something it doesn't do.

- **DNS over HTTPS (DoH).** DoH looks like ordinary HTTPS on port 443. A
  device or browser using DoH picks its own resolver. Its queries still go
  through the VPN (everything does), so they don't leak your IP, but they
  bypass the DNS server you chose. Blocking DoH fully needs blocklists of
  DoH servers; none are bundled (see LICENSING.md).
- **What's inside connections.** The app never inspects content. HTTPS stays
  HTTPS. It sees connection metadata only.
- **A compromised PC.** If this PC is compromised, everything routed through
  it is too.
- **A compromised or dishonest VPN provider.** The app makes sure traffic
  goes through your VPN. It can't make the VPN trustworthy.
- **Your VPN client's own leaks** for this PC's traffic. That's the VPN
  client's job (and Phosphor Shield's checklist).
- **Wi-Fi attacks on the hotspot itself.** Use WPA3 where your devices
  support it, and a strong password (the app generates one).
- **Devices that misbehave once online** (malware on a phone, a TV that
  tracks you). The app shows and blocks devices; it doesn't clean them.
- **Split tunnels.** If your VPN only routes some traffic, hotspot traffic
  still only goes through the VPN interface, but the status shows **Blocked**
  when internet traffic isn't routed through the VPN, because devices may
  find sites unreachable.
- **Tailscale as a privacy VPN.** Tailscale is listed but never chosen
  automatically: by default it doesn't carry internet traffic. If you use a
  Tailscale exit node, you can select `tailscale0` on purpose.

## Trust boundaries

- The GUI runs as you. The helper runs as root only for its four jobs.
- Device names come from the devices and are untrusted text: cleaned to a
  short safe subset and escaped before display.
- The quirks file only changes labels and which bands are offered. It can't
  change rules.
- Optional quirk files in `/etc/phosphor-network/quirks.toml` and
  `~/.config/phosphor-network/quirks.toml` are parsed strictly; a broken one
  is skipped and reported.
