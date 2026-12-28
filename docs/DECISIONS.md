# Decisions

Numbered, with reasons. Change one by adding a new entry that supersedes it.

**D1. Rust + GTK4/libadwaita, three crates.** Suite default for system tools
(Design Guide). `phosphor-netcore` (no GUI, no root, no sockets),
`phosphor-network` (the window), `phosphor-network-helper` (root, via polkit).

**D2. Split from Phosphor Shield around a shared engine.** *Default taken
while building; Dennis may overturn.* Phosphor Network owns everything
network (hotspot, devices, rules, panic). Shield keeps its posture checklist
and will depend on `phosphor-netcore` for listening ports, connections and
its panic switch, so there is one engine, not two.

**D3. nftables, one table, atomic replace.** `inet phosphor_network`. A drop
in nftables is final regardless of other tables, so firewalld and
NetworkManager's sharing rules can't undo it. Replaced in one `nft -f`
transaction, so there is never a moment without rules. firewalld zones were
rejected: they can't express "forward only to this interface" as cleanly,
and changing the user's zones is more invasive.

**D4. The kill switch is a firewall rule, not a route.** Routing tricks (a
separate table for the hotspot subnet) fail open if the route disappears. A
final `drop` in the forward chain fails closed. Both "VPN interface down" and
"VPN interface deleted" are tested.

**D5. DNS goes through the tunnel (VPN mode).** Redirecting DNS to this PC's
resolver would leak lookups over the wired connection whenever the VPN was
down. DNAT to the VPN's DNS server puts DNS under the same kill switch. The
server is found from NetworkManager or resolv.conf, or entered by hand.

**D6. IPv6 closed on the hotspot.** Simplest leak-proof choice. The hotspot
hands out no IPv6 (`ipv6.method=disabled`) and the rules drop any IPv6
anyway. Tunnelling IPv6 can come later.

**D7. Rules before hotspot; autoconnect off.** Start loads rules then starts
the hotspot; Stop stops the hotspot then removes rules. The connection never
autostarts. A hotspot running without rules shows **Not enforced** in red.

**D8. Direct mode takes a deliberate click and is never remembered.** Every
run starts in VPN required. Choosing Direct shows a warning. Panic isn't
remembered either (it lives in the kernel until restore or reboot).

**D9. NetworkManager backend only in 0.1.** It's on every target distro and
does NAT and DHCP. hostapd (for Wi-Fi 6 features, finer channel control) is
planned behind the same interface. *Default taken while building.*

**D10. The Wi-Fi password goes over D-Bus, never a command line.** Command
lines are readable by other local programs. Creating the connection uses
NetworkManager's `AddConnection` over the system bus. The password is stored
only by NetworkManager (root-only), never in the app's settings.

**D11. The helper accepts values, not rules.** Interface names (strict
pattern, 15 chars), MAC addresses, one IPv4 address, a mode. It builds the
rules itself. It runs `nft`, `iw` and `logger` from fixed paths with a clean
environment, and journals every change.

**D12. One polkit action, `auth_admin_keep`.** pkexec only sees the program
path, so per-job actions would need a D-Bus service. One action plus a helper
that only does four jobs is simpler and auditable. Password asked once per
session. A D-Bus service with per-job actions may come later.

**D13. Capability detection, quirks as data.** No approved-card list. `iw
phy` is parsed for modes, channel flags and combinations. Known behaviour
lives in `data/quirks.toml`; contributions are PRs to that file. Quirks can
change labels and offered bands, never rules.

**D14. Packages in 0.2.** 0.1.0 ships source, `install.sh`, the RPM spec and
CI. AppImage and Flatpak are poor fits for a root helper with a polkit policy
(the policy must be installed system-wide); the RPM is the reference package.
The .deb and PKGBUILD follow the RPM. The Flatpak would need host network
access and a host-installed helper, which defeats the sandbox; its docs will
say so plainly.

**D15. Status colours carry meaning.** Green = protected, blue = held safely
(VPN down, nothing flows, nothing leaks), amber = Direct (not protected),
red = danger (panic, not enforced). Blue for Blocked is deliberate: it is a
*safe* state and shouldn't look like an alarm.

**D16. Connection timeline: conntrack sampling first.** *Default, for 0.2.*
Simple, needs no eBPF privileges, misses very short connections. eBPF later
if accuracy matters; any eBPF code needs a GPL-compatible licence.

**D17. Panic keeps Tailscale.** *Default.* The panic switch only touches the
hotspot's traffic, so this PC's own Tailscale and VPN keep working as a
lifeline. Shield's panic switch (which blocks the PC itself) is a separate
decision.

**D18. Icon: an Ethernet plug with "P-network".** Dennis's choice. Nine
characters, an exception to the 7-character rule like Read's "PDF-Sign"; the
plug was widened so the word fits and stays readable at 48 px. At 16 and 24
px only the plug is shown.

**D19. Isolation from the PC on by default.** Hotspot devices reach DHCP and
DNS on the PC and nothing else, so a misbehaving device can't reach SSH,
Jellyfin or file shares. One switch turns it off.

**D20. One polkit action per job (replaces D12).** D12 was wrong: pkexec can
tell jobs apart by their first argument (`exec.argv1`). Loading and removing
rules ask for an administrator password. Panic asks for none, because it can
only cut traffic and a password prompt has no place in an emergency. Two
read-only looks (device names, "are the rules loaded?") ask for none either.
This holds for the person at the keyboard; over SSH everything asks.

**D21. Direct mode gets its own route.** With the PC's VPN up, the PC's
default route goes into the VPN, and the kill switch dropped Direct traffic.
Hotspot traffic now has a routing rule (priority 5177, table 5277) to the
wired gateway, and the wired interface's `rp_filter` goes from strict to
loose while Direct runs. Both are undone on every change and on Stop.

**D22. Blocked devices stay on the Wi-Fi network.** Removing them at the
driver level left wpa_supplicant believing they were still there, and an
unblocked device couldn't rejoin. The rules already drop everything.

**D23. The app gets the adapter ready.** NetworkManager's "no suitable device
found" hides four different causes. Before starting, the app turns Wi-Fi on
if it's off, takes over an unmanaged adapter, and names a missing package or
a hardware switch.

**D24. AppImage and Flatpak ship from 0.1.2 (replaces part of D14).**
Dennis's choice. Both work through "Set Up" (docs/PACKAGING.md). The RPM in
the Phosphor repository stays the reference.

**D25. On Debian the hotspot connection belongs to the user.** Saving a
system-wide connection needs a second password there. The user's own
connection doesn't; the hotspot then stops at logout.

## Open for Dennis

1. D2: keep the split from Shield, or fold Shield in?
2. First real host: the workstation or the travel laptop?
3. D17: should panic also drop Tailscale?
4. D9: add hostapd in 0.2, or later?
