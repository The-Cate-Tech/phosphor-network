# The gap this fills

Every piece of this exists somewhere. Nothing combines them for someone who
wants their other devices behind their VPN without configuring a router.

| Tool | Hotspot | Forces traffic through the VPN | Kill switch for forwarded traffic | Per-device view and blocking | Panic switch | GUI |
|---|---|---|---|---|---|---|
| GNOME Settings "Wi-Fi Hotspot" | yes | no | no | no | no | yes |
| KDE hotspot | yes | no | no | no | no | yes |
| create_ap / linux-wifi-hotspot | yes | no (manual) | no | partial | no | yes (wihotspot) |
| OpenSnitch | no | n/a | no | per *program* on this PC, not per device | no | yes |
| Portmaster | no | n/a (own SPN) | no | per program on this PC | no | yes |
| VPN apps' kill switches | no | n/a | protect this PC's own traffic only | no | no | yes |
| Tailscale exit node | no (routes devices that run Tailscale) | through Tailscale | partial | per node | no | partial |
| A router running OpenWrt + VPN | yes | yes | yes, if configured | yes | manual | web UI |
| **Phosphor Network** | **yes** | **yes, by default** | **yes, in the kernel** | **yes** | **yes** | **yes** |

## Why the existing pieces leave a gap

- **Desktop hotspot toggles** share your connection, full stop. With a VPN
  connected, devices *usually* go through it, because the PC's default route
  does. The moment the VPN drops, they quietly use your plain connection.
  Nothing tells you.
- **VPN kill switches** protect traffic the PC itself sends. Traffic the PC
  *forwards* for other devices often isn't covered.
- **Application firewalls** (OpenSnitch, Portmaster) decide per program on
  this PC. They don't see the devices the PC is routing for.
- **Tailscale exit nodes** need Tailscale on every device, and on Android
  they take the single VPN slot.
- **A dedicated router** does all of this well, but costs money, needs
  setup, and doesn't travel.

## What this app adds

1. VPN-or-nothing by default, enforced where nothing else can undo it.
2. DNS through the tunnel, IPv6 closed, encrypted DNS on port 853 refused.
3. A per-device view: who is connected and how much they use.
4. One-click block and a panic switch.
5. Support for any adapter with AP mode, with an honest, shared record of
   which adapters work well.
6. A clear, single status light, so you always know whether you're protected.
