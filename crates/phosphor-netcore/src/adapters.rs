// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Wi-Fi adapters: what each radio can do as a hotspot.
//!
//! There is no list of approved cards. For every radio the kernel is
//! asked (through `iw`, the standard nl80211 tool, run as a separate
//! program) which modes, bands and channel rules it supports. Any radio
//! whose driver offers AP mode works, including ones nobody has tested.
//! The quirks file (quirks.rs) then adds what is known from experience.

use crate::quirks::{Quirks, Tier};
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Freq {
    pub mhz: u32,
    /// The regulatory domain forbids this channel.
    pub disabled: bool,
    /// "No initiating radiation": the radio may join a network here but
    /// may not start one. A hotspot can't use this channel.
    pub no_ir: bool,
    /// Radar detection (DFS) is required before transmitting.
    pub radar: bool,
}

impl Freq {
    pub fn band(&self) -> &'static str {
        match self.mhz {
            0..=2500 => "2.4",
            2501..=5924 => "5",
            _ => "6",
        }
    }

    /// A hotspot may start here straight away.
    pub fn ap_ok(&self) -> bool {
        !self.disabled && !self.no_ir && !self.radar
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Combination {
    /// Each group: the interface types in it and how many may exist.
    pub groups: Vec<(Vec<String>, u32)>,
    pub total: u32,
    pub channels: u32,
}

/// What `iw phy` reports for one radio.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Phy {
    pub name: String,
    pub modes: Vec<String>,
    pub freqs: Vec<Freq>,
    pub combinations: Vec<Combination>,
    pub ht: bool,
    pub vht: bool,
    pub he: bool,
    pub eht: bool,
}

impl Phy {
    pub fn supports_ap(&self) -> bool {
        self.modes.iter().any(|m| m == "AP")
    }

    /// Channels on `band` where a hotspot may start right now.
    pub fn ap_channels(&self, band: &str) -> usize {
        self.freqs
            .iter()
            .filter(|f| f.band() == band && f.ap_ok())
            .count()
    }

    /// Can this radio host a hotspot while staying connected to another
    /// Wi-Fi network? Returns the number of channels it can use at once
    /// (1 = the hotspot must share the channel of the other connection).
    pub fn ap_plus_client(&self) -> Option<u32> {
        let mut best = None;
        for c in &self.combinations {
            if c.total < 2 {
                continue;
            }
            let has = |t: &str| {
                c.groups
                    .iter()
                    .position(|(types, _)| types.iter().any(|x| x == t))
            };
            let (Some(ap), Some(sta)) = (has("AP"), has("managed")) else {
                continue;
            };
            if ap != sta || c.groups[ap].1 >= 2 {
                best = Some(best.unwrap_or(0).max(c.channels.max(1)));
            }
        }
        best
    }

    pub fn generation(&self) -> &'static str {
        if self.eht {
            "Wi-Fi 7"
        } else if self.he {
            "Wi-Fi 6"
        } else if self.vht {
            "Wi-Fi 5"
        } else if self.ht {
            "Wi-Fi 4"
        } else {
            "802.11a/b/g"
        }
    }
}

/// Parse the full text of `iw phy` (one or more radios).
pub fn parse_iw_phy(text: &str) -> Vec<Phy> {
    #[derive(PartialEq)]
    enum Sec {
        None,
        Modes,
        Freqs,
        Combos,
    }
    let mut phys: Vec<Phy> = Vec::new();
    let mut sec = Sec::None;
    let mut combo_text = String::new();

    fn flush_combos(phy: Option<&mut Phy>, text: &mut String) {
        if let Some(phy) = phy {
            for part in text.split("* #{").skip(1) {
                if let Some(c) = parse_combination(&format!("#{{{part}")) {
                    phy.combinations.push(c);
                }
            }
        }
        text.clear();
    }

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(name) = raw.strip_prefix("Wiphy ") {
            flush_combos(phys.last_mut(), &mut combo_text);
            phys.push(Phy {
                name: name.trim().to_string(),
                ..Phy::default()
            });
            sec = Sec::None;
            continue;
        }
        let Some(phy) = phys.last_mut() else { continue };

        // Section headers.
        if line == "Supported interface modes:" {
            sec = Sec::Modes;
            continue;
        }
        if line == "Frequencies:" {
            sec = Sec::Freqs;
            continue;
        }
        if line == "valid interface combinations:" {
            sec = Sec::Combos;
            continue;
        }
        if line.starts_with("HT20/HT40")
            || line.starts_with("HT TX/RX MCS")
            || line.starts_with("HT Max RX data rate")
        {
            phy.ht = true;
        }
        if line.starts_with("VHT Capabilities") || line.starts_with("VHT RX MCS set") {
            phy.vht = true;
        }
        if line.starts_with("HE Iftypes") {
            phy.he = true;
        }
        if line.starts_with("EHT Iftypes") {
            phy.eht = true;
        }

        match sec {
            Sec::Modes => {
                if let Some(m) = line.strip_prefix("* ") {
                    phy.modes.push(m.trim().to_string());
                } else {
                    sec = Sec::None;
                }
            }
            Sec::Freqs => {
                if let Some(rest) = line.strip_prefix("* ") {
                    if let Some(f) = parse_freq(rest) {
                        phy.freqs.push(f);
                    }
                } else if !line.is_empty() {
                    sec = Sec::None;
                }
            }
            Sec::Combos => {
                if line.starts_with("* #{")
                    || line.starts_with("total <=")
                    || line.contains("#channels")
                    || line.starts_with("#{")
                {
                    combo_text.push_str(line);
                    combo_text.push(' ');
                } else {
                    flush_combos(Some(phy), &mut combo_text);
                    sec = Sec::None;
                }
            }
            Sec::None => {}
        }
    }
    flush_combos(phys.last_mut(), &mut combo_text);
    phys
}

/// `2412 MHz [1] (20.0 dBm)` / `5260.0 MHz [52] (20.0 dBm) (no IR, radar detection)`
/// / `5500 MHz [100] (disabled)`
fn parse_freq(s: &str) -> Option<Freq> {
    let mut words = s.split_whitespace();
    let mhz: f32 = words.next()?.parse().ok()?;
    if words.next()? != "MHz" {
        return None;
    }
    Some(Freq {
        mhz: mhz as u32,
        disabled: s.contains("(disabled)"),
        no_ir: s.contains("no IR"),
        radar: s.contains("radar detection"),
    })
}

/// `#{ managed } <= 1, #{ AP, P2P-client, P2P-GO } <= 1, total <= 2, #channels <= 2`
fn parse_combination(s: &str) -> Option<Combination> {
    let mut c = Combination::default();
    let mut rest = s;
    while let Some(start) = rest.find("#{") {
        let after = &rest[start + 2..];
        let end = after.find('}')?;
        let types: Vec<String> = after[..end]
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let tail = &after[end + 1..];
        let max = number_after(tail, "<=").unwrap_or(1);
        c.groups.push((types, max));
        rest = tail;
    }
    c.total = s.find("total").and_then(|i| number_after(&s[i..], "<="))?;
    c.channels = s
        .find("#channels")
        .and_then(|i| number_after(&s[i..], "<="))
        .unwrap_or(1);
    Some(c)
}

fn number_after(s: &str, marker: &str) -> Option<u32> {
    let i = s.find(marker)? + marker.len();
    let digits: String = s[i..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// What sysfs knows about a radio: driver, bus IDs, its interfaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Hardware {
    pub driver: String,
    /// "pci:14c3:0616" / "usb:0bda:c811" / "" when unknown.
    pub id: String,
    pub ifaces: Vec<String>,
    /// The driver module is not part of the kernel it runs on (DKMS).
    pub out_of_tree: bool,
}

/// `pci:v000014C3d00000616sv...` -> `pci:14c3:0616`;
/// `usb:v0BDApC811d0200...` -> `usb:0bda:c811`.
pub fn id_from_modalias(modalias: &str) -> String {
    let m = modalias.trim();
    let hex = |s: &str, n: usize| -> Option<String> {
        let h: String = s.chars().take(n).collect();
        (h.len() == n && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
    };
    if let Some(rest) = m.strip_prefix("pci:v") {
        if let (Some(v), Some(d)) = (hex(rest, 8), rest.get(9..).and_then(|r| hex(r, 8))) {
            if rest.as_bytes().get(8) == Some(&b'd') {
                return format!("pci:{}:{}", &v[4..], &d[4..]);
            }
        }
    } else if let Some(rest) = m.strip_prefix("usb:v") {
        if let (Some(v), Some(p)) = (hex(rest, 4), rest.get(5..).and_then(|r| hex(r, 4))) {
            if rest.as_bytes().get(4) == Some(&b'p') {
                return format!("usb:{v}:{p}");
            }
        }
    } else if let Some(rest) = m.strip_prefix("sdio:") {
        // sdio:c07v02D0dA9A6
        if let (Some(vi), Some(di)) = (rest.find('v'), rest.find('d')) {
            if let (Some(v), Some(d)) = (
                rest.get(vi + 1..).and_then(|r| hex(r, 4)),
                rest.get(di + 1..).and_then(|r| hex(r, 4)),
            ) {
                return format!("sdio:{v}:{d}");
            }
        }
    }
    String::new()
}

/// Read one radio's hardware facts from `<sys>/class/ieee80211/<phy>`.
pub fn hardware_in(sys: &Path, phy: &str) -> Hardware {
    let dev = sys.join("class/ieee80211").join(phy).join("device");
    let driver = fs::read_link(dev.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let id = id_from_modalias(&fs::read_to_string(dev.join("modalias")).unwrap_or_default());
    // One card can carry two radios; keep only the interfaces of this one.
    let mine = |e: &fs::DirEntry| {
        fs::read_to_string(e.path().join("phy80211/name"))
            .map(|n| n.trim() == phy)
            .unwrap_or(true)
    };
    let mut ifaces: Vec<String> = fs::read_dir(dev.join("net"))
        .map(|d| {
            d.flatten()
                .filter(mine)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    ifaces.sort();
    // Module taint flags: 'O' = out-of-tree, 'E' = unsigned.
    let module = driver.replace('-', "_");
    let taint =
        crate::read_host(&sys.join("module").join(&module).join("taint")).unwrap_or_default();
    Hardware {
        driver,
        id,
        ifaces,
        out_of_tree: taint.contains('O'),
    }
}

/// One radio, with everything the UI and the report need.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Adapter {
    pub phy: Phy,
    pub hw: Hardware,
    pub tier: Tier,
    pub note: String,
    /// Bands a hotspot can be offered on, after kernel rules and quirks.
    pub ap_bands: Vec<String>,
    /// Plain-language warnings.
    pub warnings: Vec<String>,
}

impl Adapter {
    pub fn can_host(&self) -> bool {
        self.phy.supports_ap() && !self.ap_bands.is_empty() && !self.hw.ifaces.is_empty()
    }

    pub fn iface(&self) -> Option<&str> {
        self.hw.ifaces.first().map(String::as_str)
    }

    /// A one-line summary, e.g. "Hotspot ready on 2.4 and 5 GHz".
    pub fn summary(&self) -> String {
        if !self.phy.supports_ap() {
            return "Can't host a hotspot: the driver has no AP mode".into();
        }
        if self.ap_bands.is_empty() {
            return "Can't host a hotspot: no channel allows it".into();
        }
        if self.hw.ifaces.is_empty() {
            return "No network interface (is the radio switched off?)".into();
        }
        format!("Hotspot ready on {} GHz", self.ap_bands.join(" and "))
    }
}

pub fn build(phy: Phy, hw: Hardware, quirks: &Quirks) -> Adapter {
    let quirk = quirks.find(&hw.driver, &hw.id);
    let mut warnings = Vec::new();
    let mut ap_bands: Vec<String> = Vec::new();
    if phy.supports_ap() {
        for band in ["2.4", "5", "6"] {
            if phy.ap_channels(band) == 0 {
                continue;
            }
            let allowed = quirk
                .and_then(|q| q.ap_bands.as_ref())
                .map(|b| b.iter().any(|x| x == band))
                .unwrap_or(true);
            if allowed {
                ap_bands.push(band.to_string());
            }
        }
    }
    let world_only = phy.supports_ap()
        && phy.ap_channels("5") == 0
        && phy.freqs.iter().any(|f| f.band() == "5" && !f.disabled);
    if world_only {
        warnings.push(
            "5 GHz hosting is closed by the regulatory rules this radio is running under. \
             Setting your country in the system's Wi-Fi settings often opens the non-radar \
             5 GHz channels. This app never bypasses those rules."
                .into(),
        );
    }
    if hw.out_of_tree {
        warnings.push(format!(
            "The driver \"{}\" is not part of your kernel (it was added separately, usually \
             through DKMS). It has to be rebuilt on kernel updates and signed if Secure Boot \
             is on. This app never installs drivers.",
            hw.driver
        ));
    }
    let (tier, note) = match quirk {
        Some(q) => (q.tier, q.note.clone()),
        None => (Tier::DetectedOnly, String::new()),
    };
    Adapter {
        phy,
        hw,
        tier,
        note,
        ap_bands,
        warnings,
    }
}

/// Detect every radio on this machine.
pub fn detect(quirks: &Quirks) -> Result<Vec<Adapter>, String> {
    let text = match crate::run("iw", &["phy"]) {
        Ok(t) => t,
        // The kernel's Wi-Fi layer isn't loaded: a PC without any adapter.
        Err(e) if e.contains("nl80211 not found") => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "{e} (the \"iw\" tool is needed to read what your Wi-Fi adapters can do)"
            ))
        }
    };
    let mut list: Vec<Adapter> = parse_iw_phy(&text)
        .into_iter()
        .map(|phy| {
            let hw = hardware_in(Path::new("/sys"), &phy.name);
            build(phy, hw, quirks)
        })
        .collect();
    // iw lists the newest radio first; keep a steady, readable order.
    list.sort_by(|a, b| a.iface().cmp(&b.iface()));
    Ok(list)
}

/// Remove anything that looks like a MAC address from free text.
pub fn redact(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let is_mac_at = |i: usize| -> bool {
        if i + 17 > b.len() {
            return false;
        }
        (0..17).all(|k| {
            let c = b[i + k];
            if k % 3 == 2 {
                c == b':' || c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        }) && (i == 0 || !b[i - 1].is_ascii_hexdigit())
            && (i + 17 == b.len() || !b[i + 17].is_ascii_hexdigit())
    };
    while i < b.len() {
        if is_mac_at(i) {
            out.push_str("xx:xx:xx:xx:xx:xx");
            i += 17;
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// The adapter report: what a maintainer needs to add a quirk, and
/// nothing that identifies the machine. No MAC addresses, no serial
/// numbers, no hostname, no network names.
pub fn report(adapters: &[Adapter], raw_iw_phy: &str) -> String {
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let os = crate::read_host(Path::new("/etc/os-release"))
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .unwrap_or("")
        .trim_matches('"')
        .to_string();
    let v = serde_json::json!({
        "report": "phosphor-network adapter report",
        "app_version": env!("CARGO_PKG_VERSION"),
        "kernel": kernel.trim(),
        "os": os,
        "adapters": adapters.iter().map(|a| serde_json::json!({
            "driver": a.hw.driver,
            "id": a.hw.id,
            "out_of_tree": a.hw.out_of_tree,
            "generation": a.phy.generation(),
            "modes": a.phy.modes,
            "ap_channels": {
                "2.4": a.phy.ap_channels("2.4"),
                "5": a.phy.ap_channels("5"),
                "6": a.phy.ap_channels("6"),
            },
            "ap_plus_client_channels": a.phy.ap_plus_client(),
            "combinations": a.phy.combinations,
            "tier": a.tier,
            "offered_bands": a.ap_bands,
        })).collect::<Vec<_>>(),
        "iw_phy": redact(raw_iw_phy),
    });
    redact(&serde_json::to_string_pretty(&v).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape of `iw phy` for a MediaTek MT7922 (trimmed).
    const MT7922: &str = "Wiphy phy0
\twiphy index: 0
\tmax # scan SSIDs: 4
\tSupported interface modes:
\t\t * managed
\t\t * AP
\t\t * AP/VLAN
\t\t * monitor
\t\t * P2P-client
\t\t * P2P-GO
\tBand 1:
\t\tCapabilities: 0x9ff
\t\t\tHT20/HT40
\t\tHE Iftypes: managed
\t\t\tHE MAC Capabilities (0x08011a000040):
\t\tHE Iftypes: AP
\t\tFrequencies:
\t\t\t* 2412.0 MHz [1] (20.0 dBm)
\t\t\t* 2437.0 MHz [6] (20.0 dBm)
\t\t\t* 2462.0 MHz [11] (20.0 dBm)
\t\t\t* 2467.0 MHz [12] (disabled)
\tBand 2:
\t\tVHT Capabilities (0x339071f6):
\t\tFrequencies:
\t\t\t* 5180.0 MHz [36] (23.0 dBm)
\t\t\t* 5200.0 MHz [40] (23.0 dBm)
\t\t\t* 5260.0 MHz [52] (23.0 dBm) (radar detection)
\t\t\t* 5500.0 MHz [100] (disabled)
\tBand 4:
\t\tFrequencies:
\t\t\t* 5955.0 MHz [1] (12.0 dBm) (no IR)
\t\t\t* 5975.0 MHz [5] (12.0 dBm) (no IR)
\tSupported commands:
\t\t * new_interface
\tvalid interface combinations:
\t\t * #{ managed, P2P-client } <= 2, #{ AP, P2P-GO } <= 1,
\t\t   total <= 2, #channels <= 2
\tHT Capability overrides:
";

    /// Shape of `iw phy` for an Intel AX210 under the world domain, and a
    /// second radio with no AP mode at all.
    const TWO_RADIOS: &str = "Wiphy phy1
\tSupported interface modes:
\t\t * IBSS
\t\t * managed
\t\t * AP
\t\t * monitor
\tBand 1:
\t\tFrequencies:
\t\t\t* 2412 MHz [1] (22.0 dBm)
\t\t\t* 2472 MHz [13] (22.0 dBm) (no IR)
\tBand 2:
\t\tVHT Capabilities (0x039071f6):
\t\tFrequencies:
\t\t\t* 5180 MHz [36] (22.0 dBm) (no IR)
\t\t\t* 5260 MHz [52] (22.0 dBm) (no IR, radar detection)
\tvalid interface combinations:
\t\t * #{ managed } <= 1, #{ AP, P2P-client, P2P-GO } <= 1, #{ P2P-device } <= 1,
\t\t   total <= 3, #channels <= 2
Wiphy phy2
\tSupported interface modes:
\t\t * managed
\t\t * monitor
\tBand 1:
\t\tFrequencies:
\t\t\t* 2412 MHz [1] (20.0 dBm)
\tinterface combinations are not supported
";

    #[test]
    fn parses_a_wifi6e_radio() {
        let phys = parse_iw_phy(MT7922);
        assert_eq!(phys.len(), 1);
        let p = &phys[0];
        assert_eq!(p.name, "phy0");
        assert!(p.supports_ap());
        assert_eq!(p.modes.len(), 6);
        assert_eq!(p.freqs.len(), 10);
        assert_eq!(p.ap_channels("2.4"), 3);
        assert_eq!(
            p.ap_channels("5"),
            2,
            "radar and disabled channels don't count"
        );
        assert_eq!(p.ap_channels("6"), 0, "no-IR channels can't host");
        assert!(p.ht && p.vht && p.he && !p.eht);
        assert_eq!(p.generation(), "Wi-Fi 6");
        assert_eq!(p.combinations.len(), 1);
        assert_eq!(p.combinations[0].total, 2);
        assert_eq!(p.combinations[0].channels, 2);
        assert_eq!(p.ap_plus_client(), Some(2));
    }

    #[test]
    fn parses_two_radios_and_spots_the_one_without_ap() {
        let phys = parse_iw_phy(TWO_RADIOS);
        assert_eq!(phys.len(), 2);
        assert!(phys[0].supports_ap());
        assert_eq!(phys[0].ap_channels("2.4"), 1);
        assert_eq!(phys[0].ap_channels("5"), 0);
        assert_eq!(phys[0].combinations[0].groups.len(), 3);
        assert_eq!(phys[0].ap_plus_client(), Some(2));
        assert!(!phys[1].supports_ap());
        assert_eq!(phys[1].ap_plus_client(), None);
        assert!(phys[1].combinations.is_empty());
    }

    #[test]
    fn single_group_combinations() {
        // AP and managed in one group, limit 1: no concurrency.
        let c = parse_combination("#{ managed, AP } <= 1, total <= 1, #channels <= 1").unwrap();
        let p = Phy {
            combinations: vec![c],
            ..Phy::default()
        };
        assert_eq!(p.ap_plus_client(), None);
        // Same group, limit 2: both at once, one channel.
        let c = parse_combination("#{ managed, AP } <= 2, total <= 2, #channels <= 1").unwrap();
        let p = Phy {
            combinations: vec![c],
            ..Phy::default()
        };
        assert_eq!(p.ap_plus_client(), Some(1));
    }

    #[test]
    fn modalias_ids() {
        assert_eq!(
            id_from_modalias("pci:v000014C3d00000616sv00001A3Bsd00005300bc02sc80i00\n"),
            "pci:14c3:0616"
        );
        assert_eq!(
            id_from_modalias("usb:v0BDApC811d0200dc00dsc00dp00icFFiscFFipFFin00"),
            "usb:0bda:c811"
        );
        assert_eq!(id_from_modalias("sdio:c07v02D0dA9A6"), "sdio:02d0:a9a6");
        assert_eq!(id_from_modalias("platform:something"), "");
        assert_eq!(id_from_modalias(""), "");
    }

    #[test]
    fn quirks_and_kernel_rules_combine() {
        let quirks = Quirks::parse(crate::quirks::BUILTIN).unwrap();
        let mut phys = parse_iw_phy(TWO_RADIOS);
        let hw = Hardware {
            driver: "iwlwifi".into(),
            id: "pci:8086:2725".into(),
            ifaces: vec!["wlp6s0".into()],
            out_of_tree: false,
        };
        let a = build(phys.remove(0), hw, &quirks);
        assert!(a.can_host());
        assert_eq!(a.ap_bands, vec!["2.4"]);
        assert_eq!(a.tier, Tier::Reported);
        assert!(a.warnings.iter().any(|w| w.contains("regulatory")));
        assert_eq!(a.summary(), "Hotspot ready on 2.4 GHz");

        // The radio without AP mode can't host, whatever the quirks say.
        let hw = Hardware {
            driver: "ath9k".into(),
            ifaces: vec!["wlan1".into()],
            ..Hardware::default()
        };
        let a = build(phys.remove(0), hw, &quirks);
        assert!(!a.can_host());
        assert!(a.ap_bands.is_empty());

        // Unknown driver: works from kernel facts alone, tier "detected only".
        let hw = Hardware {
            driver: "brand_new_driver".into(),
            ifaces: vec!["wlan0".into()],
            out_of_tree: true,
            ..Hardware::default()
        };
        let a = build(parse_iw_phy(MT7922).remove(0), hw, &quirks);
        assert!(a.can_host());
        assert_eq!(a.ap_bands, vec!["2.4", "5"]);
        assert_eq!(a.tier, Tier::DetectedOnly);
        assert!(a
            .warnings
            .iter()
            .any(|w| w.contains("not part of your kernel")));
    }

    #[test]
    fn hardware_from_sysfs() {
        let sys = std::env::temp_dir().join(format!("pn-sys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&sys);
        let dev = sys.join("class/ieee80211/phy0/device");
        fs::create_dir_all(dev.join("net/wlp5s0")).unwrap();
        fs::create_dir_all(sys.join("bus/pci/drivers/mt7921e")).unwrap();
        std::os::unix::fs::symlink(sys.join("bus/pci/drivers/mt7921e"), dev.join("driver"))
            .unwrap();
        fs::write(dev.join("modalias"), "pci:v000014C3d00000616sv0000\n").unwrap();
        fs::create_dir_all(sys.join("module/mt7921e")).unwrap();
        fs::write(sys.join("module/mt7921e/taint"), "\n").unwrap();
        let hw = hardware_in(&sys, "phy0");
        assert_eq!(hw.driver, "mt7921e");
        assert_eq!(hw.id, "pci:14c3:0616");
        assert_eq!(hw.ifaces, vec!["wlp5s0"]);
        assert!(!hw.out_of_tree);
        fs::write(sys.join("module/mt7921e/taint"), "OE\n").unwrap();
        assert!(hardware_in(&sys, "phy0").out_of_tree);
        let _ = fs::remove_dir_all(&sys);
    }

    #[test]
    fn reports_carry_no_mac_addresses() {
        let text = "addr 3c:52:a1:0f:9e:77 and 3C-52-A1-0F-9E-78, not 12:34 or deadbeef";
        let r = redact(text);
        assert!(!r.contains("3c:52") && !r.contains("3C-52"));
        assert!(r.contains("not 12:34 or deadbeef"));
        let quirks = Quirks::default();
        let a = build(parse_iw_phy(MT7922).remove(0), Hardware::default(), &quirks);
        let rep = report(&[a], &format!("{MT7922}\n\tperm addr 3c:52:a1:0f:9e:77\n"));
        assert!(!rep.contains("3c:52:a1:0f:9e:77"));
        assert!(rep.contains("xx:xx:xx:xx:xx:xx"));
        assert!(rep.contains("\"ap_channels\""));
    }
}
