# How it works

## The pieces

| Piece | Runs as | Does |
|---|---|---|
| `phosphor-network` (the window) | you | Reads interfaces, adapters and devices. Builds the plan. Never runs as root. |
| `phosphor-network-helper` | root, through polkit | Loads or clears one firewall table. Accepts only checked values, never rule text. |
| `phosphor-netcore` (library) | (inside both) | Adapter detection, quirks, rule generation, device list, status. No GUI, no sockets. |
| NetworkManager | system | Hosts the hotspot in "shared" mode: NAT and DHCP (through dnsmasq). |

## Starting the hotspot

0. The app gets the adapter ready: Wi-Fi switched on, managed by
   NetworkManager, able to host.
1. The app works out the plan: hotspot radio, VPN interface, wired
   interface, the VPN's DNS server, blocked devices, options.
2. **Rules first.** The helper loads the firewall table through polkit. If
   you cancel the password prompt, nothing starts.
3. **Then the hotspot.** The app saves a NetworkManager connection called
   "Phosphor Hotspot" over D-Bus (so the Wi-Fi password never appears on a
   command line) and brings it up. If that fails, the rules are removed again.
4. The connection has `autoconnect=false`: it never starts by itself at boot
   or on resume, only from this app, after the rules are in place.

Stopping reverses the order: hotspot down, then rules removed. There is
never a moment with the hotspot up and no rules.

The rules live in the kernel, not in the app. Closing the app, or the app
crashing, changes nothing. After a reboot both the rules (in `/run`) and the
hotspot are gone.

## The rules

One nftables table, `inet phosphor_network`, replaced atomically on every
change. See the exact rules for your setup with **menu → Show the firewall
rules**, or `phosphor-network --rules vpn <hotspot> <vpn> <wired> <dns>`.

The key fact: **in nftables a `drop` is final.** Other firewalls on the
machine (firewalld, NetworkManager's own sharing rules) can accept a packet,
but nothing can undo a drop from this table. So "hotspot traffic may only
leave through the VPN" holds no matter what else is loaded.

### forward (traffic passing through the PC)

```
iifname != "wlan0" oifname != "wlan0" accept   # not hotspot traffic: untouched
meta nfproto ipv6 drop                         # no IPv6 on the hotspot
iifname "wlan0" ether saddr @blocked drop      # blocked devices
iifname "wlan0" tcp dport 853 reject           # no DNS-over-TLS
iifname "wlan0" udp dport 853 drop             # no DNS-over-QUIC
iifname "wlan0" oifname "wg0" accept           # out through the VPN
iifname "wg0" oifname "wlan0" ct state established,related accept   # replies
drop                                           # the kill switch: every other path
```

When the VPN drops, the kernel routes hotspot traffic toward the wired
connection, and the last line drops it. When the VPN comes back, traffic
flows again with no change to the rules.

### DNS

In VPN mode every DNS query from the hotspot (to any address, on port 53) is
rewritten to go to the VPN's DNS server, and it leaves through the forward
chain like everything else. That matters: if DNS were answered by this PC's
own resolver, the resolver would look names up over the wired connection
whenever the VPN was down. Sending DNS through the tunnel means the kill
switch covers it too.

In Direct mode DNS is answered by this PC.

### Direct mode's route

This PC's own default route may go into a VPN, and Direct must not. The
helper adds `ip rule add priority 5177 iif <hotspot> lookup 5277`, with the
wired gateway as the only route in table 5277. This PC's own traffic is not
touched and stays in the VPN.

### input (traffic from hotspot devices to the PC)

DHCP is always allowed (devices stay connected, even in panic). With "Keep
hotspot devices away from this PC" on, everything else to the PC is dropped.

### Panic

The forward chain becomes a single `drop`. DNS rewriting and NAT are
removed. DHCP still answers, so devices stay on the Wi-Fi network and get
nothing. The previous mode is remembered so **Restore traffic** returns to it.

## Status

The app compares what it sees with what the helper recorded in
`/run/phosphor-network/state.json`:

- hotspot active + rules for that interface + VPN up + internet routed
  through the VPN → **Protected**
- same, but VPN down or not carrying internet traffic (split tunnel) →
  **Blocked (VPN down)**
- hotspot active but no rules for it → **Not enforced**
- hotspot off but rules still loaded → **Off — rules still loaded**, with a
  button to remove them

"Hotspot active" means any interface in access-point mode, whoever started
it. Every half minute the window also asks the helper whether the table is
really in the kernel, in case another program flushed the firewall.

## Devices

From `iw station dump` (MAC, data, signal, time connected), `ip neigh`
(addresses) and NetworkManager's DHCP lease file (names the devices give
themselves). Names are untrusted text and are cleaned and escaped before
display. Nothing inspects traffic contents.
