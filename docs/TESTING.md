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
- [ ] Block: it drops off and can't rejoin usefully. Unblock: it works again.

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
