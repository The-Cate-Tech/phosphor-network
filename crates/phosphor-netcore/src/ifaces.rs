// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Network interfaces on this machine: which are wired, Wi-Fi or VPN,
//! which one carries internet traffic right now, and the VPN's DNS server.

use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Ethernet,
    Wifi,
    WireGuard,
    /// tun/tap: OpenVPN, Tailscale, most commercial VPN apps.
    Tun,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Iface {
    pub name: String,
    pub kind: Kind,
    /// "up", "down", "unknown" (WireGuard and tun report "unknown" when up).
    pub operstate: String,
}

impl Iface {
    pub fn is_vpn(&self) -> bool {
        matches!(self.kind, Kind::WireGuard | Kind::Tun)
    }

    /// Tailscale is a mesh network, not a privacy VPN: by default it does
    /// not carry internet traffic. It is listed, but never picked
    /// automatically.
    pub fn is_tailscale(&self) -> bool {
        self.name.starts_with("tailscale")
    }

    pub fn is_up(&self) -> bool {
        self.operstate == "up" || (self.is_vpn() && self.operstate == "unknown")
    }
}

/// Every interface under `sys_class_net` (normally `/sys/class/net`).
pub fn list_in(sys_class_net: &Path) -> Vec<Iface> {
    let mut out = Vec::new();
    let Ok(dir) = fs::read_dir(sys_class_net) else {
        return out;
    };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "lo" {
            continue;
        }
        let p = entry.path();
        let uevent = fs::read_to_string(p.join("uevent")).unwrap_or_default();
        let devtype = uevent
            .lines()
            .find_map(|l| l.strip_prefix("DEVTYPE="))
            .unwrap_or("");
        let link_type = fs::read_to_string(p.join("type")).unwrap_or_default();
        let kind = if devtype == "wireguard" {
            Kind::WireGuard
        } else if p.join("tun_flags").exists() {
            // A tap device plugged into a bridge is a virtual machine's
            // network card, not a VPN.
            if p.join("master").exists() || p.join("brport").exists() {
                Kind::Other
            } else {
                Kind::Tun
            }
        } else if devtype == "wlan" || p.join("wireless").exists() || p.join("phy80211").exists() {
            Kind::Wifi
        } else if link_type.trim() == "1" && devtype.is_empty() && p.join("device").exists() {
            Kind::Ethernet
        } else {
            Kind::Other
        };
        let operstate = fs::read_to_string(p.join("operstate"))
            .unwrap_or_default()
            .trim()
            .to_string();
        out.push(Iface {
            name,
            kind,
            operstate,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn list() -> Vec<Iface> {
    list_in(Path::new("/sys/class/net"))
}

/// The interface named after "dev" in one line of `ip route get` output,
/// e.g. `1.1.1.1 dev wg0 table 51820 src 10.2.0.2 uid 1000`.
pub fn parse_route_dev(ip_route_get: &str) -> Option<String> {
    let mut words = ip_route_get.split_whitespace();
    while let Some(w) = words.next() {
        if w == "dev" {
            return words.next().map(str::to_string);
        }
    }
    None
}

/// The interface that internet-bound traffic leaves through right now.
/// With a full-tunnel VPN connected this is the VPN interface.
pub fn internet_dev() -> Option<String> {
    let out = crate::run("ip", &["-4", "route", "get", "1.1.1.1"]).ok()?;
    parse_route_dev(&out)
}

/// The wired interface that holds a default route, from the text of
/// `/proc/net/route`. Lowest metric wins.
pub fn parse_default_route(proc_net_route: &str, wired: &[String]) -> Option<String> {
    let mut best: Option<(u32, String)> = None;
    for line in proc_net_route.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8 || f[1] != "00000000" || f[7] != "00000000" {
            continue;
        }
        if !wired.iter().any(|w| w == f[0]) {
            continue;
        }
        let metric: u32 = f[6].parse().unwrap_or(u32::MAX);
        if best.as_ref().map(|(m, _)| metric < *m).unwrap_or(true) {
            best = Some((metric, f[0].to_string()));
        }
    }
    best.map(|(_, n)| n)
}

/// The wired interface that has the default route, else the first wired
/// interface that is up.
pub fn guess_uplink(ifaces: &[Iface]) -> Option<String> {
    let wired: Vec<String> = ifaces
        .iter()
        .filter(|i| i.kind == Kind::Ethernet)
        .map(|i| i.name.clone())
        .collect();
    let table = crate::read_host(Path::new("/proc/net/route")).unwrap_or_default();
    parse_default_route(&table, &wired).or_else(|| {
        ifaces
            .iter()
            .find(|i| i.kind == Kind::Ethernet && i.is_up())
            .map(|i| i.name.clone())
    })
}

/// The VPN interface to suggest: one that is up and is not Tailscale,
/// preferring the one that carries internet traffic right now.
pub fn guess_vpn(ifaces: &[Iface], internet_dev: Option<&str>) -> Option<String> {
    let cands: Vec<&Iface> = ifaces
        .iter()
        .filter(|i| i.is_vpn() && !i.is_tailscale())
        .collect();
    if let Some(dev) = internet_dev {
        if let Some(i) = cands.iter().find(|i| i.name == dev) {
            return Some(i.name.clone());
        }
    }
    cands
        .iter()
        .find(|i| i.is_up())
        .or(cands.first())
        .map(|i| i.name.clone())
}

/// The usable IPv4 nameservers in resolv.conf-style text. Loopback
/// addresses (a local stub resolver) are skipped: hotspot devices can't
/// use them.
pub fn parse_nameservers(resolv_conf: &str) -> Vec<String> {
    resolv_conf
        .lines()
        .filter_map(|l| l.trim().strip_prefix("nameserver"))
        .filter_map(|rest| rest.trim().parse::<std::net::Ipv4Addr>().ok())
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .map(|ip| ip.to_string())
        .collect()
}

/// Does traffic to this address leave through `dev`? The kill switch drops
/// everything else, so a DNS server that isn't reached through the VPN
/// (your router's, say) would leave hotspot devices without DNS.
pub fn routed_through(ip: &str, dev: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok()
        && crate::run("ip", &["-4", "route", "get", ip])
            .ok()
            .and_then(|o| parse_route_dev(&o))
            .as_deref()
            == Some(dev)
}

/// The DNS server the VPN handed out, if it can be found:
/// NetworkManager's record for the VPN interface first, then systemd's
/// upstream list, then /etc/resolv.conf. Only servers that are really
/// reached through the VPN count.
pub fn guess_vpn_dns(vpn: &str) -> Option<String> {
    if crate::validate::iface(vpn).is_err() {
        return None;
    }
    if let Ok(out) = crate::run("nmcli", &["-g", "IP4.DNS", "device", "show", vpn]) {
        // "10.2.0.1 | 10.2.0.2" or one per line
        for part in out.split(['|', '\n']) {
            if let Ok(ip) = part.trim().parse::<std::net::Ipv4Addr>() {
                if !ip.is_loopback() && routed_through(&ip.to_string(), vpn) {
                    return Some(ip.to_string());
                }
            }
        }
    }
    for path in ["/run/systemd/resolve/resolv.conf", "/etc/resolv.conf"] {
        for ip in parse_nameservers(&crate::read_host(Path::new(path)).unwrap_or_default()) {
            if routed_through(&ip, vpn) {
                return Some(ip);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(root: &Path, name: &str, files: &[(&str, &str)], dirs: &[&str]) {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        for (f, body) in files {
            fs::write(d.join(f), body).unwrap();
        }
        for sub in dirs {
            fs::create_dir_all(d.join(sub)).unwrap();
        }
    }

    #[test]
    fn classifies_interfaces() {
        let root = std::env::temp_dir().join(format!("pn-ifaces-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fake(&root, "lo", &[("type", "772\n")], &[]);
        fake(
            &root,
            "eno1",
            &[
                ("type", "1\n"),
                ("uevent", "INTERFACE=eno1\n"),
                ("operstate", "up\n"),
            ],
            &["device"],
        );
        fake(
            &root,
            "wlp5s0",
            &[
                ("type", "1\n"),
                ("uevent", "DEVTYPE=wlan\n"),
                ("operstate", "down\n"),
            ],
            &["device", "wireless"],
        );
        fake(
            &root,
            "wg0",
            &[
                ("type", "65534\n"),
                ("uevent", "DEVTYPE=wireguard\n"),
                ("operstate", "unknown\n"),
            ],
            &[],
        );
        fake(
            &root,
            "tailscale0",
            &[
                ("type", "65534\n"),
                ("tun_flags", "0x1001\n"),
                ("operstate", "unknown\n"),
            ],
            &[],
        );
        fake(
            &root,
            "virbr0",
            &[
                ("type", "1\n"),
                ("uevent", "DEVTYPE=bridge\n"),
                ("operstate", "down\n"),
            ],
            &[],
        );
        fake(
            &root,
            "vnet0",
            &[
                ("type", "1\n"),
                ("tun_flags", "0x1002\n"),
                ("operstate", "unknown\n"),
            ],
            &["master"],
        );
        let l = list_in(&root);
        assert_eq!(
            l.iter().find(|i| i.name == "vnet0").unwrap().kind,
            Kind::Other,
            "a virtual machine's tap is not a VPN"
        );
        let kind = |n: &str| l.iter().find(|i| i.name == n).unwrap().kind;
        assert!(l.iter().all(|i| i.name != "lo"));
        assert_eq!(kind("eno1"), Kind::Ethernet);
        assert_eq!(kind("wlp5s0"), Kind::Wifi);
        assert_eq!(kind("wg0"), Kind::WireGuard);
        assert_eq!(kind("tailscale0"), Kind::Tun);
        assert_eq!(kind("virbr0"), Kind::Other);
        // Tailscale is never the automatic choice.
        assert_eq!(guess_vpn(&l, Some("tailscale0")).as_deref(), Some("wg0"));
        assert_eq!(guess_vpn(&l, Some("wg0")).as_deref(), Some("wg0"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn route_parsing() {
        assert_eq!(
            parse_route_dev("1.1.1.1 dev wg0 table 51820 src 10.2.0.2 uid 1000 \n    cache\n")
                .as_deref(),
            Some("wg0")
        );
        assert_eq!(
            parse_route_dev("1.1.1.1 via 192.168.1.1 dev eno1 src 192.168.1.240 uid 0").as_deref(),
            Some("eno1")
        );
        assert_eq!(
            parse_route_dev("RTNETLINK answers: Network is unreachable"),
            None
        );

        let table =
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                     wlp5s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                     eno1\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                     eno1\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(
            parse_default_route(table, &["eno1".into()]).as_deref(),
            Some("eno1")
        );
        assert_eq!(parse_default_route(table, &["enp9s0".into()]), None);
    }

    #[test]
    fn nameserver_parsing() {
        assert_eq!(
            parse_nameservers(
                "# made by NM\nsearch lan\nnameserver 127.0.0.53\nnameserver 10.2.0.1\n"
            ),
            vec!["10.2.0.1"]
        );
        assert_eq!(
            parse_nameservers("nameserver ::1\nnameserver 127.0.0.1\n"),
            Vec::<String>::new()
        );
    }
}
