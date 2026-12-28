// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! One look at the machine: adapters, interfaces, hotspot, status,
//! devices. Gathered off the UI thread every few seconds. Read-only and
//! unprivileged.

use crate::helper::{self, Installed};
use phosphor_netcore::adapters::{self, Adapter};
use phosphor_netcore::devices::{self, Device};
use phosphor_netcore::ifaces::{self, Iface};
use phosphor_netcore::quirks::Quirks;
use phosphor_netcore::state::State;
use phosphor_netcore::status::{self, Observed, Status};
use phosphor_netcore::{hotspot, rules};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub adapters: Vec<Adapter>,
    pub adapter_error: Option<String>,
    pub ifaces: Vec<Iface>,
    pub internet_dev: Option<String>,
    pub nm_running: bool,
    pub hotspot_iface: Option<String>,
    pub state: Option<State>,
    pub status: Status,
    pub devices: Vec<Device>,
    pub helper: Installed,
    pub has_dnsmasq: bool,
    /// Why the adapter can't host, if it takes the person to fix it.
    pub wifi_blocker: Option<&'static str>,
}

/// Facts that rarely change. Looking them up means starting several
/// programs, so they are kept for half a minute, or until a Wi-Fi radio or
/// network interface comes or goes.
#[derive(Clone)]
struct Slow {
    at: Instant,
    key: String,
    adapters: Result<Vec<Adapter>, String>,
    helper: Installed,
    has_dnsmasq: bool,
    wifi_blocker: Option<&'static str>,
}
static SLOW: Mutex<Option<Slow>> = Mutex::new(None);

/// Quiet questions to the helper: the DHCP names, and whether the rules
/// are really loaded. Asked now and then, never with a prompt.
#[derive(Default)]
struct Asked {
    /// Not allowed here (for example over SSH): stop asking.
    refused: bool,
    leases: Option<(Instant, String)>,
    /// When it was checked, for which load of the rules, and the answer.
    check: Option<(Instant, u64, bool)>,
}
static ASKED: Mutex<Asked> = Mutex::new(Asked {
    refused: false,
    leases: None,
    check: None,
});

pub fn forget_slow_facts() {
    *SLOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn slow_facts(ifaces: &[Iface]) -> Slow {
    let mut key: Vec<String> = std::fs::read_dir("/sys/class/ieee80211")
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    key.sort();
    key.extend(ifaces.iter().map(|i| i.name.clone()));
    let key = key.join(" ");
    let mut slot = SLOW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = slot.as_ref() {
        if s.key == key && s.at.elapsed() < Duration::from_secs(30) {
            return s.clone();
        }
    }
    let (quirks, _problems) = Quirks::load(&quirk_files());
    let adapters = adapters::detect(&quirks);
    let wifi_blocker = adapters
        .iter()
        .flatten()
        .find(|a| a.can_host())
        .and_then(|a| hotspot::blocker(a.iface()?));
    let fresh = Slow {
        at: Instant::now(),
        key,
        wifi_blocker,
        adapters,
        helper: helper::installed(),
        has_dnsmasq: phosphor_netcore::has_program("dnsmasq"),
    };
    *slot = Some(fresh.clone());
    fresh
}

pub fn quirk_files() -> Vec<std::path::PathBuf> {
    let mut v = vec![std::path::PathBuf::from(
        "/etc/phosphor-network/quirks.toml",
    )];
    if let Some(c) = dirs::config_dir() {
        v.push(c.join("phosphor-network").join("quirks.toml"));
    }
    v
}

/// `ask` allows the quiet helper questions (the window does, the
/// command-line options don't).
pub fn gather(blocked: &[String], ask: bool) -> Snapshot {
    let ifaces = ifaces::list();
    let slow = slow_facts(&ifaces);
    let (adapters, adapter_error) = match slow.adapters {
        Ok(a) => (a, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let internet_dev = ifaces::internet_dev();
    let state = State::read();
    let hotspot_iface = hotspot::active_iface(state.as_ref().map(|s| s.plan.hotspot.as_str()));
    let vpn_up = state
        .as_ref()
        .and_then(|s| s.plan.vpn.as_ref())
        .map(|v| ifaces.iter().any(|i| i.name == *v && i.is_up()))
        .unwrap_or(false);

    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let mut rules_missing = false;
    if let (Some(st), true) = (&state, slow.helper == Installed::Yes) {
        let known = asked.check.filter(|(at, load, _)| {
            *load == st.applied_at && at.elapsed() < Duration::from_secs(30)
        });
        rules_missing = match known {
            Some((_, _, missing)) => missing,
            None if ask && !asked.refused => match helper::quiet("check") {
                Some(a) => {
                    let missing = a.trim() == "missing";
                    asked.check = Some((Instant::now(), st.applied_at, missing));
                    missing
                }
                None => {
                    asked.refused = true;
                    false
                }
            },
            None => false,
        };
    }
    let status = status::compute(
        state.as_ref(),
        &Observed {
            hotspot_iface: hotspot_iface.clone(),
            vpn_up,
            internet_dev: internet_dev.clone(),
            rules_missing,
        },
    );
    // While rules are loaded, they say who is blocked; the settings don't.
    let blocked = match &state {
        Some(s) => &s.plan.blocked,
        None => blocked,
    };
    let devices = match &hotspot_iface {
        Some(i) => {
            let mut list =
                devices::current(i, asked.leases.as_ref().map(|l| l.1.as_str()), blocked);
            let nameless = list.iter().any(|d| d.hostname.is_none() && !d.blocked);
            let old = asked
                .leases
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(20));
            if ask
                && nameless
                && old
                && !asked.refused
                && state.is_some()
                && slow.helper == Installed::Yes
            {
                match helper::quiet("leases") {
                    Some(text) => {
                        list = devices::current(i, Some(&text), blocked);
                        asked.leases = Some((Instant::now(), text));
                    }
                    None => asked.refused = true,
                }
            }
            list
        }
        None => Vec::new(),
    };
    Snapshot {
        adapters,
        adapter_error,
        ifaces,
        internet_dev,
        nm_running: hotspot::nm_running(),
        hotspot_iface,
        state,
        status,
        devices,
        helper: slow.helper,
        has_dnsmasq: slow.has_dnsmasq,
        wifi_blocker: slow.wifi_blocker,
    }
}

/// Sample data for `--demo`: lets you see every part of the window on a
/// machine with no Wi-Fi card. Changes nothing on the system.
pub fn demo() -> Snapshot {
    let quirks = Quirks::parse(phosphor_netcore::quirks::BUILTIN).unwrap();
    let phys = adapters::parse_iw_phy(DEMO_IW);
    let hw = [
        adapters::Hardware {
            driver: "ath9k".into(),
            id: "pci:168c:0030".into(),
            ifaces: vec!["wlp5s0".into()],
            out_of_tree: false,
        },
        adapters::Hardware {
            driver: "rtw89_8852ce".into(),
            id: "pci:10ec:c852".into(),
            ifaces: vec!["wlp9s0".into()],
            out_of_tree: false,
        },
    ];
    let adapters: Vec<Adapter> = phys
        .into_iter()
        .zip(hw)
        .map(|(p, h)| adapters::build(p, h, &quirks))
        .collect();
    let iface = |name: &str, kind, state: &str| Iface {
        name: name.into(),
        kind,
        operstate: state.into(),
    };
    let plan = rules::Plan {
        mode: rules::Mode::VpnRequired,
        hotspot: "wlp5s0".into(),
        vpn: Some("proton0".into()),
        uplink: Some("eno1".into()),
        dns: Some("10.2.0.1".into()),
        blocked: vec!["b0:4a:39:11:22:33".into()],
        isolate_host: true,
        block_dot: true,
    };
    let dev = |mac: &str, ip: &str, host: Option<&str>, rx, tx, secs, blocked| Device {
        mac: mac.into(),
        ip: Some(ip.into()),
        hostname: host.map(str::to_string),
        rx_bytes: rx,
        tx_bytes: tx,
        connected_secs: secs,
        signal_dbm: Some(-48),
        blocked,
    };
    Snapshot {
        adapters,
        adapter_error: None,
        ifaces: vec![
            iface("eno1", ifaces::Kind::Ethernet, "up"),
            iface("proton0", ifaces::Kind::WireGuard, "unknown"),
            iface("tailscale0", ifaces::Kind::Tun, "unknown"),
            iface("wlp5s0", ifaces::Kind::Wifi, "up"),
            iface("wlp9s0", ifaces::Kind::Wifi, "down"),
        ],
        internet_dev: Some("proton0".into()),
        nm_running: true,
        hotspot_iface: Some("wlp5s0".into()),
        state: Some(State {
            plan,
            before_panic: None,
            applied_at: 0,
            saved_rp_filter: None,
        }),
        status: Status::Protected,
        helper: Installed::Yes,
        has_dnsmasq: true,
        wifi_blocker: None,
        devices: vec![
            dev(
                "3c:52:a1:0f:9e:77",
                "10.42.0.23",
                Some("Pixel-10-Pro-Fold"),
                184_000_000,
                2_310_000_000,
                Some(7512),
                false,
            ),
            dev(
                "d8:3a:dd:45:10:02",
                "10.42.0.41",
                Some("living-room-tv"),
                22_000_000,
                912_000_000,
                Some(3300),
                false,
            ),
            dev(
                "a4:cf:12:9b:7e:10",
                "10.42.0.57",
                None,
                310_000,
                1_200_000,
                Some(260),
                false,
            ),
            Device {
                mac: "b0:4a:39:11:22:33".into(),
                ip: Some("10.42.0.66".into()),
                hostname: Some("smart-plug".into()),
                blocked: true,
                ..Device::default()
            },
        ],
    }
}

const DEMO_IW: &str = "Wiphy phy0
\tSupported interface modes:
\t\t * IBSS
\t\t * managed
\t\t * AP
\t\t * AP/VLAN
\t\t * monitor
\tBand 1:
\t\t\tHT20/HT40
\t\tFrequencies:
\t\t\t* 2412 MHz [1] (20.0 dBm)
\t\t\t* 2437 MHz [6] (20.0 dBm)
\t\t\t* 2462 MHz [11] (20.0 dBm)
\tBand 2:
\t\t\tHT20/HT40
\t\tFrequencies:
\t\t\t* 5180 MHz [36] (23.0 dBm)
\t\t\t* 5200 MHz [40] (23.0 dBm)
\t\t\t* 5260 MHz [52] (23.0 dBm) (radar detection)
\tvalid interface combinations:
\t\t * #{ managed } <= 2048, #{ AP, mesh point } <= 8, #{ P2P-client, P2P-GO } <= 1,
\t\t   total <= 2048, #channels <= 1
Wiphy phy1
\tSupported interface modes:
\t\t * managed
\t\t * AP
\t\t * monitor
\tBand 1:
\t\t\tHT20/HT40
\t\tHE Iftypes: managed, AP
\t\tFrequencies:
\t\t\t* 2412 MHz [1] (20.0 dBm)
\t\t\t* 2437 MHz [6] (20.0 dBm)
\tBand 2:
\t\tVHT Capabilities (0x339071f6):
\t\tFrequencies:
\t\t\t* 5180 MHz [36] (23.0 dBm) (no IR)
\t\t\t* 5260 MHz [52] (23.0 dBm) (no IR, radar detection)
\tBand 4:
\t\tFrequencies:
\t\t\t* 5955 MHz [1] (12.0 dBm) (no IR)
\tvalid interface combinations:
\t\t * #{ managed, P2P-client } <= 2, #{ AP, P2P-GO } <= 1,
\t\t   total <= 2, #channels <= 1
";
