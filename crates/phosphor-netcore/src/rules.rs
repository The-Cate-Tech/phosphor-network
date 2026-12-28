// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The firewall rules that make the hotspot "VPN or nothing".
//!
//! This module only *writes text*: an nftables ruleset for one table,
//! `inet phosphor_network`. The helper loads it with `nft -f -`, which
//! swaps the whole table in one atomic step.
//!
//! Why this is enough to stop leaks: in nftables a `drop` in any chain is
//! final. Other firewalls on the machine (firewalld, NetworkManager's own
//! sharing rules) can accept a packet, but they can't un-drop one that
//! this table dropped. So the rule "traffic from the hotspot may only
//! leave through the VPN interface" holds no matter what else is loaded,
//! and it holds whether or not the app is running. If the VPN goes down,
//! the kernel routes hotspot traffic toward the wired connection, and the
//! forward chain drops it there.

use crate::validate;
use serde::{Deserialize, Serialize};

pub const TABLE: &str = "phosphor_network";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Hotspot devices reach the internet only through the VPN interface.
    VpnRequired,
    /// Plain sharing through the wired connection. Not protected.
    Direct,
    /// Everything from the hotspot is cut. Devices stay connected to the
    /// Wi-Fi network (DHCP still answers) but nothing gets through.
    Panic,
}

impl Mode {
    pub fn id(self) -> &'static str {
        match self {
            Mode::VpnRequired => "vpn",
            Mode::Direct => "direct",
            Mode::Panic => "panic",
        }
    }

    pub fn from_id(id: &str) -> Option<Mode> {
        match id {
            "vpn" => Some(Mode::VpnRequired),
            "direct" => Some(Mode::Direct),
            "panic" => Some(Mode::Panic),
            _ => None,
        }
    }
}

/// Everything the rules depend on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub mode: Mode,
    /// The Wi-Fi interface that hosts the hotspot.
    pub hotspot: String,
    /// The VPN interface. Required in `VpnRequired` mode.
    pub vpn: Option<String>,
    /// The wired interface. Required in `Direct` mode.
    pub uplink: Option<String>,
    /// In `VpnRequired` mode: the DNS server (IPv4) that every DNS query
    /// from the hotspot is sent to, *through the tunnel*. Sending DNS
    /// through the forward path means the kill switch covers it too: with
    /// the VPN down, not even a lookup leaves the PC.
    #[serde(default)]
    pub dns: Option<String>,
    /// MAC addresses that get nothing at all.
    #[serde(default)]
    pub blocked: Vec<String>,
    /// Stop hotspot devices from reaching services on this PC (SSH,
    /// Jellyfin, file shares). DHCP and DNS still work.
    #[serde(default = "yes")]
    pub isolate_host: bool,
    /// Refuse DNS-over-TLS/QUIC (port 853) so devices fall back to plain
    /// DNS, which is then redirected to this PC's resolver.
    #[serde(default = "yes")]
    pub block_dot: bool,
}

fn yes() -> bool {
    true
}

impl Plan {
    /// Check every field and return a cleaned copy (MACs lower-cased,
    /// sorted, de-duplicated).
    pub fn checked(&self) -> Result<Plan, String> {
        let mut p = self.clone();
        validate::iface(&p.hotspot)?;
        if let Some(v) = &p.vpn {
            validate::iface(v)?;
            if *v == p.hotspot {
                return Err("the VPN interface can't be the hotspot interface".into());
            }
        }
        if let Some(u) = &p.uplink {
            validate::iface(u)?;
            if *u == p.hotspot {
                return Err("the wired interface can't be the hotspot interface".into());
            }
        }
        match p.mode {
            Mode::VpnRequired => {
                let v = p
                    .vpn
                    .as_ref()
                    .ok_or("VPN required mode needs a VPN interface")?;
                if p.uplink.as_ref() == Some(v) {
                    return Err("the VPN interface and the wired interface are the same".into());
                }
                let dns = p
                    .dns
                    .as_ref()
                    .ok_or("VPN required mode needs a DNS server address")?;
                let ip: std::net::Ipv4Addr = dns
                    .parse()
                    .map_err(|_| format!("not a valid IPv4 address: {dns:?}"))?;
                if ip.is_loopback() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast()
                {
                    return Err(format!("{ip} can't be used as the hotspot's DNS server"));
                }
                p.dns = Some(ip.to_string());
            }
            Mode::Direct => {
                p.uplink
                    .as_ref()
                    .ok_or("Direct mode needs a wired interface")?;
            }
            Mode::Panic => {}
        }
        let mut macs = Vec::new();
        for m in &p.blocked {
            macs.push(validate::mac(m)?);
        }
        macs.sort();
        macs.dedup();
        p.blocked = macs;
        Ok(p)
    }
}

/// The complete ruleset for a plan, ready for `nft -f -`.
pub fn ruleset(plan: &Plan) -> Result<String, String> {
    let p = plan.checked()?;
    let hs = &p.hotspot;
    let mut s = String::new();

    // "table" then "delete table" then the new table: nft applies a file
    // as one transaction, so there is no moment without rules.
    s.push_str(&format!(
        "table inet {TABLE}\ndelete table inet {TABLE}\n\n"
    ));
    s.push_str(&format!("table inet {TABLE} {{\n"));

    s.push_str("\tset blocked {\n\t\ttype ether_addr\n");
    if !p.blocked.is_empty() {
        s.push_str(&format!("\t\telements = {{ {} }}\n", p.blocked.join(", ")));
    }
    s.push_str("\t}\n\n");

    // ---- forward: traffic passing THROUGH this PC -------------------
    s.push_str("\tchain forward {\n");
    s.push_str("\t\ttype filter hook forward priority filter - 5; policy accept;\n");
    s.push_str(&format!(
        "\t\tiifname != \"{hs}\" oifname != \"{hs}\" accept comment \"not hotspot traffic\"\n"
    ));
    s.push_str("\t\tmeta nfproto ipv6 drop comment \"no IPv6 on the hotspot\"\n");
    s.push_str(&format!(
        "\t\tiifname \"{hs}\" ether saddr @blocked drop comment \"blocked devices\"\n"
    ));
    match p.mode {
        Mode::Panic => {
            s.push_str("\t\tdrop comment \"panic: nothing passes\"\n");
        }
        Mode::VpnRequired | Mode::Direct => {
            let (out, label) = if p.mode == Mode::VpnRequired {
                (p.vpn.as_deref().unwrap(), "vpn")
            } else {
                (p.uplink.as_deref().unwrap(), "direct, not protected")
            };
            if p.block_dot {
                s.push_str(&format!(
                    "\t\tiifname \"{hs}\" tcp dport 853 reject with tcp reset comment \"no DNS-over-TLS\"\n"
                ));
                s.push_str(&format!(
                    "\t\tiifname \"{hs}\" udp dport 853 drop comment \"no DNS-over-QUIC\"\n"
                ));
            }
            // VPN tunnels carry smaller packets than Wi-Fi. Without this, some
            // sites hang half-loaded on hotspot devices.
            s.push_str("\t\ttcp flags syn tcp option maxseg size set rt mtu comment \"fit packets to the tunnel\"\n");
            s.push_str(&format!(
                "\t\tiifname \"{hs}\" oifname \"{out}\" accept comment \"out: {label}\"\n"
            ));
            s.push_str(&format!(
                "\t\tiifname \"{out}\" oifname \"{hs}\" ct state established,related accept comment \"replies\"\n"
            ));
            s.push_str("\t\tdrop comment \"kill switch: any other path is closed\"\n");
        }
    }
    s.push_str("\t}\n\n");

    // ---- input: traffic from hotspot devices TO this PC -------------
    s.push_str("\tchain input {\n");
    s.push_str("\t\ttype filter hook input priority filter - 5; policy accept;\n");
    s.push_str(&format!("\t\tiifname != \"{hs}\" accept\n"));
    s.push_str("\t\tmeta nfproto ipv6 drop\n");
    s.push_str("\t\tudp dport 67 accept comment \"DHCP: devices stay connected\"\n");
    s.push_str("\t\tether saddr @blocked drop\n");
    if p.mode == Mode::Panic {
        s.push_str("\t\tdrop comment \"panic\"\n");
    } else {
        if p.mode == Mode::Direct {
            s.push_str("\t\tudp dport 53 accept comment \"DNS\"\n");
            s.push_str("\t\ttcp dport 53 accept comment \"DNS\"\n");
        }
        if p.isolate_host {
            s.push_str("\t\tct state established,related accept\n");
            s.push_str("\t\tdrop comment \"hotspot devices can't reach this PC's services\"\n");
        }
    }
    s.push_str("\t}\n\n");

    // ---- nat --------------------------------------------------------
    s.push_str("\tchain prerouting {\n");
    s.push_str("\t\ttype nat hook prerouting priority dstnat - 5; policy accept;\n");
    match p.mode {
        Mode::VpnRequired => {
            let dns = p.dns.as_deref().unwrap();
            s.push_str(&format!(
                "\t\tiifname \"{hs}\" meta nfproto ipv4 udp dport 53 dnat ip to {dns} comment \"all DNS goes through the tunnel\"\n"
            ));
            s.push_str(&format!(
                "\t\tiifname \"{hs}\" meta nfproto ipv4 tcp dport 53 dnat ip to {dns}\n"
            ));
        }
        Mode::Direct => {
            s.push_str(&format!(
                "\t\tiifname \"{hs}\" meta nfproto ipv4 udp dport 53 redirect to :53 comment \"all DNS goes to this PC\"\n"
            ));
            s.push_str(&format!(
                "\t\tiifname \"{hs}\" meta nfproto ipv4 tcp dport 53 redirect to :53\n"
            ));
        }
        Mode::Panic => {}
    }
    s.push_str("\t}\n\n");

    s.push_str("\tchain postrouting {\n");
    s.push_str("\t\ttype nat hook postrouting priority srcnat - 5; policy accept;\n");
    match p.mode {
        Mode::VpnRequired => s.push_str(&format!(
            "\t\tiifname \"{hs}\" oifname \"{}\" masquerade\n",
            p.vpn.as_deref().unwrap()
        )),
        Mode::Direct => s.push_str(&format!(
            "\t\tiifname \"{hs}\" oifname \"{}\" masquerade\n",
            p.uplink.as_deref().unwrap()
        )),
        Mode::Panic => {}
    }
    s.push_str("\t}\n}\n");
    Ok(s)
}

/// Removes the table. Safe to run when the table doesn't exist.
pub fn clear_ruleset() -> String {
    format!("table inet {TABLE}\ndelete table inet {TABLE}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vpn_plan() -> Plan {
        Plan {
            mode: Mode::VpnRequired,
            hotspot: "wlan0".into(),
            vpn: Some("wg0".into()),
            uplink: Some("eno1".into()),
            dns: Some("10.2.0.1".into()),
            blocked: vec![],
            isolate_host: true,
            block_dot: true,
        }
    }

    #[test]
    fn vpn_mode_only_opens_the_vpn_path() {
        let r = ruleset(&vpn_plan()).unwrap();
        assert!(r.contains("iifname \"wlan0\" oifname \"wg0\" accept"));
        // The wired interface must never appear in an accept rule.
        for line in r.lines().filter(|l| l.contains("accept")) {
            assert!(!line.contains("eno1"), "wired path opened: {line}");
        }
        // The forward chain ends in a drop.
        let fwd = r.split("chain forward").nth(1).unwrap();
        let fwd = fwd.split("chain input").next().unwrap();
        let last = fwd
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty() && *l != "}")
            .unwrap();
        assert!(last.starts_with("drop"), "forward chain must end in drop");
    }

    #[test]
    fn vpn_mode_without_a_vpn_is_refused() {
        let mut p = vpn_plan();
        p.vpn = None;
        assert!(ruleset(&p).is_err());
        p.vpn = Some("eno1".into());
        assert!(ruleset(&p).is_err(), "vpn == wired must be refused");
        p.vpn = Some("wlan0".into());
        assert!(ruleset(&p).is_err(), "vpn == hotspot must be refused");
    }

    #[test]
    fn direct_mode_opens_only_the_wired_path() {
        let mut p = vpn_plan();
        p.mode = Mode::Direct;
        let r = ruleset(&p).unwrap();
        assert!(r.contains("iifname \"wlan0\" oifname \"eno1\" accept"));
        assert!(r.contains("not protected"));
        assert!(!r.contains("oifname \"wg0\""));
        p.uplink = None;
        assert!(ruleset(&p).is_err());
    }

    #[test]
    fn panic_mode_passes_nothing_but_dhcp() {
        let mut p = vpn_plan();
        p.mode = Mode::Panic;
        let r = ruleset(&p).unwrap();
        assert!(!r.contains("oifname \"wg0\" accept"));
        assert!(!r.contains("redirect"));
        assert!(!r.contains("masquerade"));
        assert!(r.contains("udp dport 67 accept"));
        assert!(r.contains("panic: nothing passes"));
    }

    #[test]
    fn ipv6_is_always_dropped_and_dns_is_always_captured() {
        let p = vpn_plan();
        let r = ruleset(&p).unwrap();
        assert!(r.contains("meta nfproto ipv6 drop"));
        assert!(r.contains("udp dport 53 dnat ip to 10.2.0.1"));
        assert!(r.contains("tcp dport 53 dnat ip to 10.2.0.1"));
        // In VPN mode the PC's own resolver is never used for the hotspot:
        // it would answer over the wired connection when the VPN is down.
        assert!(!r.contains("redirect"));
        assert!(!r.contains("dport 53 accept"));

        let mut p = vpn_plan();
        p.mode = Mode::Direct;
        let r = ruleset(&p).unwrap();
        assert!(r.contains("meta nfproto ipv6 drop"));
        assert!(r.contains("udp dport 53 redirect to :53"));
        assert!(r.contains("tcp dport 53 redirect to :53"));
    }

    #[test]
    fn vpn_mode_needs_a_usable_dns_server() {
        let mut p = vpn_plan();
        p.dns = None;
        assert!(ruleset(&p).is_err());
        for bad in [
            "127.0.0.1",
            "0.0.0.0",
            "10.2.0.1; accept",
            "example.com",
            "::1",
        ] {
            p.dns = Some(bad.into());
            assert!(ruleset(&p).is_err(), "{bad} accepted");
        }
    }

    #[test]
    fn blocked_devices_and_options() {
        let mut p = vpn_plan();
        p.blocked = vec!["AA:BB:CC:00:11:22".into(), "aa:bb:cc:00:11:22".into()];
        p.isolate_host = false;
        p.block_dot = false;
        let r = ruleset(&p).unwrap();
        assert!(r.contains("elements = { aa:bb:cc:00:11:22 }"));
        assert!(!r.contains("853"));
        assert!(!r.contains("can't reach this PC"));
        p.blocked = vec!["nonsense".into()];
        assert!(ruleset(&p).is_err());
    }

    #[test]
    fn hostile_names_never_reach_the_ruleset() {
        let mut p = vpn_plan();
        p.hotspot = "wlan0\" accept; #".into();
        assert!(ruleset(&p).is_err());
        let mut p = vpn_plan();
        p.vpn = Some("wg0\n\taccept".into());
        assert!(ruleset(&p).is_err());
    }

    #[test]
    fn replace_is_atomic_and_clear_is_idempotent() {
        let r = ruleset(&vpn_plan()).unwrap();
        assert!(r.starts_with("table inet phosphor_network\ndelete table inet phosphor_network\n"));
        assert_eq!(
            clear_ruleset(),
            "table inet phosphor_network\ndelete table inet phosphor_network\n"
        );
    }
}
