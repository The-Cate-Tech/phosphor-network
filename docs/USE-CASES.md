# Use cases

## Privacy

- **A phone gets your VPN without using its VPN slot.** Android allows one
  VPN at a time. Join the PC's hotspot and the phone is behind the PC's VPN,
  so its own slot is free for Tailscale (or nothing). GrapheneOS users who
  juggle Proton VPN and Tailscale know this one.
- **Devices that can't run a VPN at all**: smart TVs, streaming sticks,
  game consoles, e-readers. Put them on the hotspot and they're behind the
  VPN, with a kill switch.
- **No DNS leaks from cheap devices** that hard-code a public DNS server.
  All plain DNS is captured and sent through the tunnel.

## Security

- **Quarantine IoT.** Smart plugs, cameras and TVs on the hotspot can't
  reach this PC's services, and you can see how much each one talks. Block
  the ones that phone home too much.
- **A guest device in a box.** A visitor's laptop, or a device you don't
  trust yet, gets internet through the VPN and nothing else on your network.
- **Panic switch** during an incident: one click cuts everything the
  hotspot carries, without unplugging anything.
- **Testing what a device sends.** Watch a new gadget's data use from first
  boot, with the option to cut it off instantly.

## Home lab

- **Lab devices behind the VPN** without a second router.
- **Testing VPN providers' kill-switch behaviour** with a real client
  device: pull the VPN and watch the status go to Blocked.
- **Pairs with Phosphor Shield** (planned), which shares the same engine
  for this PC's own network posture.

## Small business and travel

- **A laptop as a secure travel router.** In a hotel, plug the laptop into
  the room's Ethernet and give your phone and tablet a hotspot that only
  leaves through the company VPN.
- **Client sites.** Field staff share one VPN-protected connection on site
  without configuring each device.
- **Point-of-sale or kiosk devices** on a temporary setup, isolated from the
  host machine and kept behind the VPN.

## When not to use it

- **A permanent home network for many devices.** A dedicated router (for
  example OpenWrt with WireGuard) is better: it doesn't depend on a PC being
  on.
- **Range.** A PC's Wi-Fi card has less range than a router. Fine for a room,
  not a house.
- **High throughput.** Many PC Wi-Fi cards host slower than they connect,
  especially on 2.4 GHz.
