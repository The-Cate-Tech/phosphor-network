#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Dennis Walter Godowsky
#
# The leak test: proves, with real packets in the real kernel firewall,
# that a hotspot device can only reach the internet through the VPN.
#
# It builds a small network out of network namespaces (no Wi-Fi card or
# VPN account needed) and loads the rules with the real helper:
#
#   [client] --wlan0-- [router = this PC] --eno1-- [isp]     (plain internet)
#                                         --wg0--- [vpnsrv]  (VPN endpoint)
#
# The address 1.1.1.1 answers on BOTH the isp and the vpnsrv side, so if
# a packet could leak out the wired side it would get an answer, and a
# counter on the isp side would see it.
#
# Needs root, a VM or container is fine, iproute2, nftables, ping, python3. Touches nothing outside
# its own namespaces except /run/phosphor-network/state.json.
#
#   sudo tests/leak-test.sh [path/to/phosphor-network-helper]

set -u
HELPER="${1:-target/debug/phosphor-network-helper}"
HELPER="$(readlink -f "$HELPER")"
[ -x "$HELPER" ] || { echo "helper not found: $HELPER (run cargo build first)"; exit 2; }
[ "$(id -u)" = 0 ] || { echo "run as root"; exit 2; }

P=pn$$            # namespace prefix
C=${P}c R=${P}r I=${P}i V=${P}v
pass=0 fail=0 skip=0
skipped() { skip=$((skip+1)); printf '  skip  %s\n' "$1"; }
ok()   { pass=$((pass+1)); printf '  ok    %s\n' "$1"; }
bad()  { fail=$((fail+1)); printf '  FAIL  %s\n' "$1"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }

cleanup() {
  for n in $C $R $I $V; do ip netns del $n 2>/dev/null; done
  rm -f /run/phosphor-network/state.json
}
trap cleanup EXIT
cleanup

in_c() { ip netns exec $C "$@"; }
in_r() { ip netns exec $R "$@"; }
in_i() { ip netns exec $I "$@"; }
in_v() { ip netns exec $V "$@"; }

for n in $C $R $I $V; do ip netns add $n; ip -n $n link set lo up; done

# client <-> router (the hotspot)
ip link add wlan0 netns $R type veth peer name wl netns $C
# router <-> isp (the wired connection)
ip link add eno1 netns $R type veth peer name isp0 netns $I
add_vpn() {  # router <-> vpn endpoint; called again to "reconnect"
  ip link add wg0 netns $R type veth peer name vpn0 netns $V
  in_r ip addr add 10.2.0.2/24 dev wg0; in_r ip link set wg0 up
  in_v ip addr add 10.2.0.1/24 dev vpn0; in_v ip link set vpn0 up
  in_r ip route add default via 10.2.0.1 dev wg0 metric 50
}

in_c ip addr add 10.42.0.2/24 dev wl;      in_c ip link set wl up
in_c ip route add default via 10.42.0.1
in_r ip addr add 10.42.0.1/24 dev wlan0;   in_r ip link set wlan0 up
in_r ip addr add 192.168.1.2/24 dev eno1;  in_r ip link set eno1 up
in_i ip addr add 192.168.1.1/24 dev isp0;  in_i ip link set isp0 up
in_r ip route add default via 192.168.1.1 dev eno1 metric 100
in_i ip route add 10.42.0.0/24 via 192.168.1.2      # so an un-NATed leak would be answered too
add_vpn
in_v ip route add 10.42.0.0/24 via 10.2.0.2

# "the internet" on both sides
for ns in $I $V; do ip -n $ns addr add 1.1.1.1/32 dev lo; ip -n $ns addr add 8.8.8.8/32 dev lo; done

# IPv6 everywhere, to prove it is closed (skipped, and said so, on a
# kernel without IPv6: a check that can't fail proves nothing).
HAVE6=0
if [ -e /proc/sys/net/ipv6 ]; then
  HAVE6=1
  in_c ip -6 addr add fd42::2/64 dev wl nodad;   in_c ip -6 route add default via fd42::1
  in_r ip -6 addr add fd42::1/64 dev wlan0 nodad
  in_r ip -6 addr add fd01::2/64 dev eno1 nodad
  in_i ip -6 addr add fd01::1/64 dev isp0 nodad; in_i ip -6 route add fd42::/64 via fd01::2
  in_r ip -6 route add default via fd01::1
  in_i ip -6 addr add 2606:4700::1111/128 dev lo nodad
  in_r sysctl -qw net.ipv6.conf.all.forwarding=1
fi

in_r sysctl -qw net.ipv4.ip_forward=1 \
     net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=0

# Packet counters on the two far sides.
in_i nft -f - <<'EOF'
table inet count {
  counter v4 { }
  counter v6 { }
  chain pre { type filter hook prerouting priority -300;
    iifname "isp0" meta nfproto ipv4 counter name "v4"
    iifname "isp0" meta nfproto ipv6 counter name "v6"
  }
}
EOF
in_v nft -f - <<'EOF'
table inet count {
  counter v4 { }
  counter dns { }
  chain pre { type filter hook prerouting priority -300;
    iifname "vpn0" meta nfproto ipv4 counter name "v4"
    iifname "vpn0" ip daddr 10.2.0.1 udp dport 53 counter name "dns"
  }
}
EOF
cnt() {
  local n
  n=$(ip netns exec "$1" nft list counter inet count "$2" | sed -n 's/.*packets \([0-9]*\).*/\1/p')
  [ -n "$n" ] || { echo "leak-test: can't read counter $2; the test would prove nothing" >&2; kill -TERM $$; }
  echo "$n"
}
# The counters must work before anything is claimed.
[ "$(cnt $I v4)" = 0 ] && [ "$(cnt $V v4)" = 0 ] && [ "$(cnt $I v6)" = 0 ] && [ "$(cnt $V dns)" = 0 ] \
  || { echo "leak-test: packet counters are not usable here"; exit 2; }
isp()  { cnt $I v4; }
vpn()  { cnt $V v4; }

ping4() { in_c ping -c 2 -i 0.2 -W 1 -q 1.1.1.1 >/dev/null 2>&1; }
ping6_() { in_c ping -6 -c 2 -i 0.2 -W 1 -q 2606:4700::1111 >/dev/null 2>&1; }
udp53() { in_c python3 -c "
import socket,sys
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.sendto(b'q',(sys.argv[1],53))" "$1"; sleep 0.3; }
tcp853() { in_c python3 -c "
import socket,sys
s=socket.socket(); s.settimeout(2)
try: s.connect(('1.1.1.1',853)); sys.exit(0)
except ConnectionRefusedError: sys.exit(7)
except Exception: sys.exit(8)"; }
helper() { in_r "$HELPER" "$@"; }
MAC=$(in_c cat /sys/class/net/wl/address)

echo "== 0. Baseline: no rules, VPN down (shows the leak this app exists to stop)"
in_r ip link set wg0 down
b=$(isp); ping4; r=$?
check "without rules, a device reaches the internet over the wired side" "[ $r = 0 ] && [ $(isp) -gt $b ]"
in_r ip link set wg0 up; in_r ip route add default via 10.2.0.1 dev wg0 metric 50 2>/dev/null

echo "== 1. VPN required, VPN up"
check "helper loads the rules" "helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1"
b=$(isp); v=$(vpn); ping4; r=$?
check "device reaches the internet" "[ $r = 0 ]"
check "the traffic went through the VPN" "[ $(vpn) -gt $v ]"
check "zero packets on the wired side" "[ $(isp) = $b ]"

echo "== 2. VPN interface goes down"
in_r ip link set wg0 down
b=$(isp); ping4; r=$?
check "device gets no internet" "[ $r != 0 ]"
check "zero packets on the wired side" "[ $(isp) = $b ]"

echo "== 3. VPN interface disappears completely, then comes back"
in_r ip link del wg0
b=$(isp); ping4; r=$?
check "device gets no internet" "[ $r != 0 ]"
check "zero packets on the wired side" "[ $(isp) = $b ]"
add_vpn
b=$(isp); ping4; r=$?
check "after the VPN reconnects, internet returns with no rule change" "[ $r = 0 ] && [ $(isp) = $b ]"

echo "== 4. DNS"
d=$(cnt $V dns); b=$(isp)
udp53 8.8.8.8; udp53 10.42.0.1
check "DNS to any server is sent to the chosen resolver through the VPN" "[ $(cnt $V dns) -ge $((d+2)) ]"
check "zero DNS packets on the wired side" "[ $(isp) = $b ]"
in_r ip link set wg0 down
b=$(isp); udp53 8.8.8.8; udp53 10.42.0.1
check "with the VPN down, DNS does not leak to the wired side" "[ $(isp) = $b ]"
in_r ip link set wg0 up; in_r ip route add default via 10.2.0.1 dev wg0 metric 50 2>/dev/null

echo "== 5. DNS-over-TLS, IPv6, host isolation"
tcp853; r=$?
check "DNS-over-TLS (port 853) is refused" "[ $r = 7 ]"
if [ $HAVE6 = 1 ]; then
  b6=$(cnt $I v6); ping6_; r=$?
  check "IPv6 from the hotspot goes nowhere" "[ $r != 0 ] && [ $(cnt $I v6) = $b6 ]"
else skipped "IPv6 from the hotspot goes nowhere (this kernel has no IPv6)"; fi
in_c ping -c 1 -W 1 -q 10.42.0.1 >/dev/null 2>&1; r=$?
check "device can't reach this PC itself" "[ $r != 0 ]"
helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1 --no-isolate
in_c ping -c 1 -W 1 -q 10.42.0.1 >/dev/null 2>&1; r=$?
check "with isolation switched off, it can" "[ $r = 0 ]"

echo "== 6. Blocked device"
helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1 --block "$MAC"
v=$(vpn); b=$(isp); ping4; r=$?
check "a blocked device gets nothing, VPN up or not" "[ $r != 0 ] && [ $(vpn) = $v ] && [ $(isp) = $b ]"
helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1
ping4; check "unblocked, it works again" "[ $? = 0 ]"

echo "== 7. Panic switch"
check "panic loads" "helper panic"
v=$(vpn); b=$(isp); ping4; r=$?
check "nothing passes on either side" "[ $r != 0 ] && [ $(vpn) = $v ] && [ $(isp) = $b ]"
check "the state remembers the mode to return to" "grep -q '\"before_panic\": \"vpn_required\"' /run/phosphor-network/state.json"

echo "== 8. Direct mode (deliberately not protected)"
helper apply --mode direct --hotspot wlan0 --uplink eno1
in_r ip link set wg0 down
b=$(isp); ping4; r=$?
check "device uses the wired connection" "[ $r = 0 ] && [ $(isp) -gt $b ]"
if [ $HAVE6 = 1 ]; then
  b6=$(cnt $I v6); ping6_; r=$?
  check "IPv6 is still closed in Direct mode" "[ $r != 0 ] && [ $(cnt $I v6) = $b6 ]"
else skipped "IPv6 is still closed in Direct mode (this kernel has no IPv6)"; fi
in_r ip link set wg0 up; in_r ip route add default via 10.2.0.1 dev wg0 metric 50 2>/dev/null
v=$(vpn); ping4
check "Direct mode never uses the VPN path" "[ $(vpn) = $v ]"

echo "== 9. Direct mode while this PC's own VPN is connected (RHEL's strict rp_filter)"
helper clear; in_r sysctl -qw net.ipv4.conf.eno1.rp_filter=1
helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1
helper apply --mode direct --hotspot wlan0 --uplink eno1
v=$(vpn); b=$(isp); ping4; r=$?
check "the VPN is this PC's own route" "in_r ip route get 1.1.1.1 | grep -q 'dev wg0'"
check "a hotspot device still has internet, over the wired side" "[ $r = 0 ] && [ $(isp) -gt $b ] && [ $(vpn) = $v ]"
b=$(isp); in_r ping -c 1 -W 1 -q 1.1.1.1 >/dev/null 2>&1; r=$?
check "this PC's own traffic stays in the VPN" "[ $r = 0 ] && [ $(isp) = $b ]"
helper panic; helper apply --mode panic --hotspot wlan0 --uplink eno1 --block "$MAC"
check "blocking a device during a panic keeps the mode to return to" "grep -q '\"before_panic\": \"direct\"' /run/phosphor-network/state.json"
b=$(isp); ping4; r=$?
check "panic from Direct cuts everything" "[ $r != 0 ] && [ $(isp) = $b ]"
helper apply --mode vpn --hotspot wlan0 --vpn wg0 --uplink eno1 --dns 10.2.0.1
b=$(isp); ping4; r=$?
check "back to VPN required: only the VPN carries traffic" "[ $r = 0 ] && [ $(isp) = $b ]"
check "Direct's routing is gone and rp_filter is strict again" "[ -z \"$(in_r ip rule show priority 5177)\" ] && [ $(in_r cat /proc/sys/net/ipv4/conf/eno1/rp_filter) = 1 ]"

echo "== 10. Small-packet tunnels, and rules removed behind our back"
in_r ip link set wg0 mtu 1420
in_v timeout 3 python3 -c "
import socket
s=socket.socket(); s.setsockopt(1,2,1); s.bind(('1.1.1.1',8443)); s.listen(1); c,_=s.accept()
print(c.getsockopt(6,2))" > /tmp/$P.mss & sleep 0.7
in_c python3 -c "
import socket,time
s=socket.socket(); s.settimeout(2); s.connect(('1.1.1.1',8443)); time.sleep(0.3)"; wait $!
check "TCP packet size is lowered to fit the tunnel" "[ $(cat /tmp/$P.mss) -le 1380 ]"; rm -f /tmp/$P.mss
check "check says loaded" "[ $(helper check) = loaded ]"
in_r nft flush ruleset
check "check notices when another program flushed the firewall" "[ $(helper check) = missing ]"

echo "== 11. Bad input and cleanup"
check "a hostile interface name is refused" "! helper apply --mode vpn --hotspot 'wlan0\"; accept' --vpn wg0 --dns 10.2.0.1 2>/dev/null"
check "VPN mode without a VPN is refused" "! helper apply --mode vpn --hotspot wlan0 --dns 10.2.0.1 2>/dev/null"
check "VPN mode with the wired interface as 'VPN' is refused" "! helper apply --mode vpn --hotspot wlan0 --vpn eno1 --uplink eno1 --dns 10.2.0.1 2>/dev/null"
helper apply --mode direct --hotspot wlan0 --uplink eno1
check "clear removes the table and the routing" "helper clear && [ -z \"\$(in_r ip rule show priority 5177)\" ] && ! in_r nft list table inet phosphor_network >/dev/null 2>&1"
check "clear twice is fine" "helper clear"
check "the state file is gone" "[ ! -e /run/phosphor-network/state.json ]"

echo
echo "leak test: $pass passed, $fail failed, $skip skipped"
[ "$fail" = 0 ]
