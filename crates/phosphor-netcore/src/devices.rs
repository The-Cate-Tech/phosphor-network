// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Devices connected to the hotspot: who they are and how much they've
//! used. Connection metadata only; nothing here looks inside traffic.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Device {
    pub mac: String,
    pub ip: Option<String>,
    pub hostname: Option<String>,
    /// Bytes this PC received from the device (its uploads).
    pub rx_bytes: u64,
    /// Bytes this PC sent to the device (its downloads).
    pub tx_bytes: u64,
    pub connected_secs: Option<u64>,
    pub signal_dbm: Option<i32>,
    pub blocked: bool,
}

impl Device {
    pub fn display_name(&self) -> String {
        match &self.hostname {
            Some(h) if !h.is_empty() => h.clone(),
            _ => self.mac.clone(),
        }
    }
}

/// Parse `iw dev <iface> station dump`.
pub fn parse_station_dump(text: &str) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Station ") {
            let mac = rest.split_whitespace().next().unwrap_or("");
            if let Ok(mac) = crate::validate::mac(mac) {
                out.push(Device {
                    mac,
                    ..Device::default()
                });
            }
            continue;
        }
        let Some(d) = out.last_mut() else { continue };
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let first = value.split_whitespace().next().unwrap_or("");
        match key.trim() {
            "rx bytes" => d.rx_bytes = first.parse().unwrap_or(0),
            "tx bytes" => d.tx_bytes = first.parse().unwrap_or(0),
            "connected time" => d.connected_secs = first.parse().ok(),
            "signal" => d.signal_dbm = first.parse().ok(),
            _ => {}
        }
    }
    out
}

/// Parse `ip neigh show dev <iface>` into MAC -> IPv4.
pub fn parse_neigh(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        // "10.42.0.23 lladdr aa:bb:cc:dd:ee:ff REACHABLE"
        if let Some(i) = f.iter().position(|w| *w == "lladdr") {
            if let (Some(ip), Some(mac)) = (f.first(), f.get(i + 1)) {
                if ip.parse::<std::net::Ipv4Addr>().is_ok() && !line.contains("FAILED") {
                    if let Ok(mac) = crate::validate::mac(mac) {
                        map.insert(mac, ip.to_string());
                    }
                }
            }
        }
    }
    map
}

/// Parse a dnsmasq leases file into MAC -> (IPv4, hostname).
/// Line format: `<expiry> <mac> <ip> <hostname|*> <client-id|*>`.
pub fn parse_leases(text: &str) -> BTreeMap<String, (String, Option<String>)> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 {
            continue;
        }
        let Ok(mac) = crate::validate::mac(f[1]) else {
            continue;
        };
        if f[2].parse::<std::net::Ipv4Addr>().is_err() {
            continue;
        }
        let host = (f[3] != "*")
            .then(|| clean_hostname(f[3]))
            .filter(|h| !h.is_empty());
        map.insert(mac, (f[2].to_string(), host));
    }
    map
}

/// Hostnames come from the devices themselves, so they are untrusted
/// text: keep a short, plain subset.
pub fn clean_hostname(h: &str) -> String {
    h.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        .take(40)
        .collect()
}

/// Merge the three sources into one list, in a steady order.
pub fn merge(
    mut stations: Vec<Device>,
    neigh: &BTreeMap<String, String>,
    leases: &BTreeMap<String, (String, Option<String>)>,
    blocked: &[String],
) -> Vec<Device> {
    for d in &mut stations {
        if let Some((ip, host)) = leases.get(&d.mac) {
            d.ip = Some(ip.clone());
            d.hostname = host.clone();
        }
        if d.ip.is_none() {
            d.ip = neigh.get(&d.mac).cloned();
        }
        d.blocked = blocked.iter().any(|b| b.eq_ignore_ascii_case(&d.mac));
    }
    // Blocked devices that are no longer connected still belong in the list,
    // so they can be unblocked.
    for b in blocked {
        let Ok(mac) = crate::validate::mac(b) else {
            continue;
        };
        if !stations.iter().any(|d| d.mac == mac) {
            let (ip, hostname) = leases
                .get(&mac)
                .map(|(ip, h)| (Some(ip.clone()), h.clone()))
                .unwrap_or((None, None));
            stations.push(Device {
                mac,
                ip,
                hostname,
                blocked: true,
                ..Device::default()
            });
        }
    }
    // By name, blocked last. Never by data used: the list refreshes every
    // few seconds, and rows that swap places get the wrong device blocked.
    stations.sort_by_key(|d| {
        (
            d.blocked,
            d.hostname.is_none(),
            d.display_name().to_lowercase(),
            d.mac.clone(),
        )
    });
    stations
}

/// Where NetworkManager's shared-mode DHCP server keeps its leases.
pub fn leases_path(iface: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("/var/lib/NetworkManager/dnsmasq-{iface}.leases"))
}

/// The live device list for a hotspot interface. `leases_text` is the
/// lease file's content if the caller could read it (it is root-only on
/// some systems; the helper can fetch it).
pub fn current(iface: &str, leases_text: Option<&str>, blocked: &[String]) -> Vec<Device> {
    if crate::validate::iface(iface).is_err() {
        return Vec::new();
    }
    let stations = crate::run("iw", &["dev", iface, "station", "dump"])
        .map(|t| parse_station_dump(&t))
        .unwrap_or_default();
    let neigh = crate::run("ip", &["-4", "neigh", "show", "dev", iface])
        .map(|t| parse_neigh(&t))
        .unwrap_or_default();
    let own = std::fs::read_to_string(leases_path(iface)).ok();
    let leases = parse_leases(leases_text.or(own.as_deref()).unwrap_or(""));
    merge(stations, &neigh, &leases, blocked)
}

/// "1.4 GB", "312 MB", "18 kB".
pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else if v < 10.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{v:.0} {}", UNITS[u])
    }
}

/// "2 h 5 min", "14 min", "under a minute".
pub fn human_duration(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        "under a minute".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = "Station 3c:52:a1:0f:9e:77 (on wlp5s0)
\tinactive time:\t304 ms
\trx bytes:\t18730123
\trx packets:\t9981
\ttx bytes:\t928000456
\ttx packets:\t60012
\tsignal:  \t-42 [-44, -47] dBm
\ttx bitrate:\t866.7 MBit/s VHT-MCS 9 80MHz short GI VHT-NSS 2
\tauthorized:\tyes
\tconnected time:\t7512 seconds
Station AA:00:11:22:33:44 (on wlp5s0)
\trx bytes:\t100
\ttx bytes:\t200
\tsignal:  \t-71 dBm
\tconnected time:\t40 seconds
";

    #[test]
    fn station_dump() {
        let d = parse_station_dump(DUMP);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].mac, "3c:52:a1:0f:9e:77");
        assert_eq!(d[0].rx_bytes, 18_730_123);
        assert_eq!(d[0].tx_bytes, 928_000_456);
        assert_eq!(d[0].signal_dbm, Some(-42));
        assert_eq!(d[0].connected_secs, Some(7512));
        assert_eq!(d[1].mac, "aa:00:11:22:33:44");
    }

    #[test]
    fn neigh_and_leases_and_merge() {
        let neigh = parse_neigh(
            "10.42.0.23 lladdr 3c:52:a1:0f:9e:77 REACHABLE\n\
             10.42.0.99 lladdr aa:00:11:22:33:44 STALE\n\
             10.42.0.50  FAILED\n\
             fe80::1 lladdr 3c:52:a1:0f:9e:77 STALE\n",
        );
        assert_eq!(neigh.len(), 2);
        let leases = parse_leases(
            "1797000000 3c:52:a1:0f:9e:77 10.42.0.23 Pixel-10-Pro-Fold 01:3c:52:a1:0f:9e:77\n\
             1797000001 aa:00:11:22:33:44 10.42.0.99 * *\n\
             1797000002 de:ad:be:ef:00:01 10.42.0.77 old<script>tv *\n\
             garbage line\n",
        );
        assert_eq!(leases.len(), 3);
        assert_eq!(
            leases["de:ad:be:ef:00:01"].1.as_deref(),
            Some("oldscripttv")
        );

        let list = merge(
            parse_station_dump(DUMP),
            &neigh,
            &leases,
            &["DE:AD:BE:EF:00:01".into()],
        );
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].display_name(), "Pixel-10-Pro-Fold");
        assert_eq!(list[0].ip.as_deref(), Some("10.42.0.23"));
        assert_eq!(list[1].display_name(), "aa:00:11:22:33:44");
        assert_eq!(list[1].ip.as_deref(), Some("10.42.0.99"));
        // The blocked device is offline but still listed.
        assert!(list[2].blocked);
        assert_eq!(list[2].hostname.as_deref(), Some("oldscripttv"));
    }

    #[test]
    fn human_units() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(999), "999 B");
        assert_eq!(human_bytes(1_500), "1.5 kB");
        assert_eq!(human_bytes(18_730_123), "19 MB");
        assert_eq!(human_bytes(1_400_000_000), "1.4 GB");
        assert_eq!(human_duration(20), "under a minute");
        assert_eq!(human_duration(840), "14 min");
        assert_eq!(human_duration(7512), "2 h 5 min");
    }
}
