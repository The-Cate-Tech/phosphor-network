# Phosphor Network

**A Wi-Fi hotspot that can only leave through your VPN.**

Phosphor Network turns your PC's wired connection into a Wi-Fi hotspot for
your other devices, and makes sure their traffic can only reach the
internet through your VPN. If the VPN drops, the devices lose internet.
They never quietly fall back to your real connection and your real IP
address.

Part of the [Phosphor suite](https://github.com/The-Cate-Tech) by
Cate-Tech. GPL-3.0-or-later. No telemetry. The app makes no network
connections of its own.

![The Hotspot page](docs/screenshots/hotspot.png)

## The status light

| Light | What it means |
|---|---|
| **Protected** (green) | Devices reach the internet only through your VPN. |
| **Blocked (VPN down)** (blue) | The VPN is down or not carrying traffic. Devices stay connected to the hotspot and get no internet. Nothing leaks. |
| **Direct — not protected** (amber) | You chose plain sharing. Devices use your wired connection; the VPN is not involved. |
| **Panic — everything cut** (red) | You pressed the panic switch. Nothing passes. |
| **Not enforced** (red) | A hotspot is running without this app's rules (for example, started from system settings). Stop it or start it from here. |
| **Off** (grey) | Nothing is shared. |

## What it does

- **VPN required by default.** A kill switch in the kernel firewall allows
  hotspot traffic out through the VPN interface and nowhere else. It holds
  even if the app is closed or crashes.
- **DNS goes through the tunnel.** Every DNS query from every device is
  sent to your VPN's DNS server through the VPN. With the VPN down, not
  even a lookup leaves.
- **IPv6 is closed** on the hotspot so nothing slips around the VPN.
- **Encrypted DNS on port 853 is refused** (devices fall back to plain DNS,
  which is captured above). DNS over HTTPS can't be fully blocked; see
  [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md).
- **Hotspot devices can't reach this PC's own services** (SSH, file shares,
  media servers) unless you allow it.
- **Connected devices**: name, address, MAC, data used, time connected.
  Block or unblock with one click.
- **Panic switch**: one click cuts everything; one click restores it.
- **Direct mode**: plain sharing for a guest or a VPN outage. Takes a
  deliberate click and a warning; never turned on automatically or
  remembered between runs.
- **Any Wi-Fi adapter** whose driver supports AP mode works. There is no
  list of approved cards: each radio is asked what it can do. A shared list
  of known adapter behaviour ([data/quirks.toml](data/quirks.toml)) adds
  what people have seen. See [docs/ADAPTERS.md](docs/ADAPTERS.md).

## The proof

`tests/leak-test.sh` builds a small network out of Linux network
namespaces (a client, this PC, an ISP and a VPN endpoint), loads the rules
with the real helper, and counts packets on the wired side while the VPN
goes up, down and away entirely:

```
sudo tests/leak-test.sh
```

41 checks, including: zero packets reach the wired side with the VPN down
or deleted; DNS and IPv6 don't leak; blocked devices and panic pass nothing;
hostile input is refused. CI runs it on every push.

0.1.2 was also tested in virtual machines on Rocky 10, Debian 13 and Arch,
with simulated Wi-Fi radios, a WireGuard VPN and a second radio joining the
hotspot as a phone ([docs/TESTING.md](docs/TESTING.md)).

## Install

**Rocky Linux / RHEL 10** (the main target): from the Phosphor repository, so
it updates with `dnf` and GNOME Software. It brings along everything a
hotspot needs, including NetworkManager's Wi-Fi support, which a minimal
Rocky doesn't have.

```
sudo dnf install https://the-cate-tech.github.io/phosphor-packages/phosphor-repo.rpm
sudo dnf install phosphor-network
```

**Any other distribution:** the AppImage or the Flatpak from the
[releases page](https://github.com/The-Cate-Tech/phosphor-network/releases).
Both offer to set up the root helper on first start. You also need
NetworkManager, dnsmasq, iw, nftables and polkit. See
[docs/PACKAGING.md](docs/PACKAGING.md).

**From source:** `./install.sh` (the packages it needs are listed at the top
of the file). Remove it with `./install.sh --uninstall`.

## Command line

```
phosphor-network --status          # the status light, in words
phosphor-network --adapters        # what each Wi-Fi adapter can do
phosphor-network --adapter-report  # report to attach to an issue (no MACs, no serials)
phosphor-network --devices         # who is on the hotspot
phosphor-network --rules vpn wlan0 wg0 eno1 10.2.0.1   # print the rules; loads nothing
phosphor-network --demo            # the window with sample data; changes nothing
phosphor-network --selftest
```

## Documentation

| | |
|---|---|
| [GAPS.md](docs/GAPS.md) | What existing tools do and don't do, and why this exists |
| [THREAT-MODEL.md](docs/THREAT-MODEL.md) | What it protects against, and what it doesn't |
| [USE-CASES.md](docs/USE-CASES.md) | Security, privacy, home lab and small-business uses |
| [ETHICS.md](docs/ETHICS.md) | Metadata only, your own devices |
| [ADAPTERS.md](docs/ADAPTERS.md) | Adapter support, tiers, reports and the quirks format |
| [HOW-IT-WORKS.md](docs/HOW-IT-WORKS.md) | The rules, line by line |
| [PACKAGING.md](docs/PACKAGING.md) | RPM, AppImage, Flatpak, and what the last two can't do alone |
| [LICENSING.md](docs/LICENSING.md) | Every dependency and how it's used |
| [DECISIONS.md](docs/DECISIONS.md) | Numbered decisions, with reasons |
| [TESTING.md](docs/TESTING.md) | Automated tests and the manual checklist |
| [ROADMAP.md](docs/ROADMAP.md) | What's planned for 0.2 and later, and what's waiting on a decision |
| [PHOSPHOR.md](docs/PHOSPHOR.md) | How Phosphor (the local-model assistant) will use it |

## AI assistance

Written with AI assistance (Claude, by Anthropic). Dennis Godowsky decides what it does and answers for it. Details: [AI-POLICY.md](AI-POLICY.md).

## License

GPL-3.0-or-later. Copyright © 2026 Dennis Walter Godowsky. The names and
icon are covered by [TRADEMARKS.md](TRADEMARKS.md): forks rename.
