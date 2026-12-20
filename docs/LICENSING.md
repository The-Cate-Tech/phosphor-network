# Licensing

Phosphor Network is **GPL-3.0-or-later**. Copyright © 2026 Dennis Walter
Godowsky. The names and icon: see TRADEMARKS.md.

## System programs (called as separate programs or over D-Bus, never linked)

| Program | Licence | How it's used |
|---|---|---|
| NetworkManager | GPL-2.0-or-later (daemon) | Over D-Bus (`AddConnection`) and through `nmcli` as a separate program. |
| dnsmasq | GPL-2.0-only or GPL-3.0 | Started by NetworkManager for DHCP in shared mode. Never called by this app. |
| nftables (`nft`) | GPL-2.0-only | Run by the helper as a separate program; rules passed on stdin. |
| iw | ISC | Run as a separate program to read adapter capabilities and stations; by the helper to disconnect blocked devices. |
| iproute2 (`ip`) | GPL-2.0-or-later | Run as a separate program to read routes and neighbours. |
| polkit (`pkexec`) | LGPL-2.0-or-later (libpolkit), GPL for pkexec | Runs the helper. |
| util-linux `logger` | Public domain / BSD | Journals helper actions. |

Running GPL-2.0-only programs as separate processes, exchanging data over
pipes and D-Bus, doesn't combine them with this program into one work, so
GPL-3.0 is compatible here (the suite rule: GPL-2.0-only tools are called,
never linked).

## Libraries linked into the binaries

| Crate / library | Licence | Used by |
|---|---|---|
| GTK 4, libadwaita, GLib | LGPL-2.1-or-later | the window (dynamic linking) |
| gtk4-rs, libadwaita-rs, glib-rs, gio-rs | MIT | the window |
| serde, serde_json | MIT OR Apache-2.0 | all |
| toml | MIT OR Apache-2.0 | netcore (quirks file) |
| dirs | MIT OR Apache-2.0 | the window (config path) |
| libc | MIT OR Apache-2.0 | helper (euid check) |

The full transitive list with licences is generated into THIRD-PARTY.md at
release time (`cargo about` or the suite's `gen-third-party.sh`).

## Data

| File | Licence |
|---|---|
| data/quirks.toml | GPL-3.0-or-later (contributions accepted under the same) |
| data/*.metainfo.xml | CC0-1.0 (AppStream requirement) |
| Icon (data/icons) | GPL-3.0-or-later; the design is a trademark (TRADEMARKS.md) |
| Inter font (used by the theme, not bundled in 0.1) | OFL-1.1 |

## Not bundled, on purpose

- **No IP reputation, tracker or DoH blocklists.** Most carry licences that
  restrict redistribution or commercial use. If a future version offers one,
  it'll be a separate download, off by default, with its licence recorded
  here first.
- **No eBPF programs in 0.1.** If added later they must be GPL-compatible
  (the kernel requires it for most helpers) and recorded here.
