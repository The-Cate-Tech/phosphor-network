# Roadmap

What is planned, what is waiting on a decision, and where each item comes from.
Decision numbers point to [DECISIONS.md](DECISIONS.md).

## 0.2

- **Packages (D14).** The RPM is the reference package; the .deb and the Arch
  PKGBUILD follow it. AppImage and Flatpak are poor fits for a root helper with
  a system-wide polkit policy: if they are offered, their docs say plainly what
  they can't do.
- **Connection timeline (D16).** Which device talked to what, sampled from
  conntrack. Needs no eBPF privileges; misses very short connections.
- **Phosphor (PHOSPHOR.md).** The local-model assistant reads status and can
  ask for the hotspot, block a device or press panic, always through the same
  helper and rules as the window.

## Later

- **eBPF timeline (D16)**, if conntrack's accuracy isn't enough. Any eBPF code
  must carry a GPL-compatible licence.
- **A D-Bus service with per-job polkit actions (D12)**, replacing the
  one-password-per-session helper.

## Waiting on Dennis

1. **D2:** keep Network separate from Phosphor Shield, or fold Shield in?
2. **First real host:** the workstation or the travel laptop?
3. **D17:** should panic also drop this PC's Tailscale? (Default: no, it's the lifeline.)
4. **D9:** add hostapd in 0.2, or later?

## Not planned

Watching what devices *say* (content inspection), or anything aimed at devices
that aren't yours. See [ETHICS.md](ETHICS.md).
