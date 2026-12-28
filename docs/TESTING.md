# Testing

## Automated

```
cargo test --workspace         # unit tests: rules, parsers, quirks, status, validation
sudo tests/leak-test.sh        # real packets through the real kernel firewall
phosphor-network --selftest    # quick check of the installed binary
```

`tests/leak-test.sh` needs root, iproute2, nftables, ping and python3. It
builds four network namespaces (client, this PC, ISP, VPN endpoint), loads
the rules with the real helper and counts packets. It refuses to report a
pass if its packet counters don't work, and reports IPv6 checks as
*skipped* (not passed) on a kernel without IPv6. CI runs it on every push.

### Tested for 0.1.2 (2026-12-27)

Virtual machines with their own kernels, simulated Wi-Fi radios
(`mac80211_hwsim`), a WireGuard VPN, and a second radio in its own namespace
as the phone. The real window was clicked with xdotool.

| | Rocky 10.3 (RPM, firewalld, SELinux enforcing) | Debian 13 (AppImage) | Debian 13 (Flatpak) | Arch (AppImage) |
|---|---|---|---|---|
| Set Up | not needed | pass | pass | pass |
| Start with Wi-Fi switched off, phone joins, web and DNS through the VPN | pass | pass | pass | pass |
| VPN drops: no internet, 0 hotspot packets outside the VPN | pass | pass | pass (no packet count) | pass |
| Panic without a password, restore | pass | pass | panic only | not run |
| Block and unblock | not run | pass | not run | not run |
| Direct with this PC's VPN up | pass | pass | not run | not run |
| WPA3, password with `:` and `\` | not run | pass | not run | not run |
| `tests/leak-test.sh` | 39 of 39 on RHEL 10.3's image | not run | | 41 of 41, with IPv6 |

Not covered: real Wi-Fi hardware, 5 GHz, suspend and resume, a full RHEL
desktop (needs a subscription).

## Manual checklist (on real hardware)

Record the adapter, driver and distro with each run.

### Setup
- [ ] `phosphor-network --adapters` lists every radio with sensible bands.
- [ ] Adapters page matches; warnings appear for no-IR 5 GHz or DKMS drivers.
- [ ] Save adapter report: file contains no MAC addresses (`grep -E '([0-9a-f]{2}:){5}' report.json` finds only `xx:` lines).

### VPN required
- [ ] Connect the VPN. VPN interface and DNS are filled in automatically.
- [ ] Start: polkit asks once; status goes green **Protected**.
- [ ] A phone joins with the shown password; it gets internet.
- [ ] On the phone, an IP-check site shows the **VPN's** address.
- [ ] A DNS leak test site shows only the VPN provider's resolvers.
- [ ] Disconnect the VPN: status goes blue **Blocked** within a few seconds; the phone has no internet; the IP-check site doesn't load.
- [ ] Reconnect the VPN: status returns to green; the phone has internet again without touching anything.
- [ ] The phone can't open services on the PC (e.g. Jellyfin at the PC's hotspot address) with isolation on; can with it off.

### Devices
- [ ] The phone appears with its name, address and growing data counts.
- [ ] Block: it stays on the Wi-Fi network and nothing loads. Unblock: it works again at once.

### Panic
- [ ] Panic: status red; phone stays connected, no internet.
- [ ] Restore traffic: back to the previous mode.

### Direct
- [ ] Choosing Direct shows the warning; Keep VPN required reverts the choice.
- [ ] Start in Direct: amber status; phone works with the VPN off.
- [ ] Restart the app: mode is back to VPN required.

### Edges
- [ ] Start a hotspot from GNOME Settings instead: the app shows **Not enforced** in red.
- [ ] Close the app with the hotspot running: the phone stays protected (VPN off → no internet).
- [ ] Reboot: no hotspot and no rules (`sudo nft list table inet phosphor_network` fails).
- [ ] Unplug/plug a USB adapter: the Adapters page updates within a few seconds.
- [ ] Every helper action appears in `journalctl -t phosphor-network`.

### Offline proof
- [ ] `unshare -rn phosphor-network --selftest` passes (no network needed).
