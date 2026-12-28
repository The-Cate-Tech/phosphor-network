// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The one status the whole app is built around.

use crate::rules::Mode;
use crate::state::State;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "detail")]
pub enum Status {
    /// The hotspot is off.
    Off,
    /// The hotspot is off but this app's rules are still loaded on that
    /// Wi-Fi interface (the hotspot was stopped from somewhere else, or
    /// the PC went to sleep).
    Leftover(String),
    /// Hotspot on, rules loaded, VPN up and carrying traffic.
    Protected,
    /// Hotspot on, rules loaded, but the VPN is down or isn't carrying
    /// internet traffic. Devices stay connected and get no internet.
    Blocked(String),
    /// Plain sharing through the wired connection. Not protected.
    Direct,
    /// The panic switch is on: nothing passes.
    Panic,
    /// The hotspot is on but this app's rules are NOT loaded (for
    /// example it was started from the system settings, or the rules
    /// were removed). Traffic is not being enforced.
    Unenforced,
}

impl Status {
    pub fn title(&self) -> &'static str {
        match self {
            Status::Off => "Off",
            Status::Leftover(_) => "Off — rules still loaded",
            Status::Protected => "Protected",
            Status::Blocked(_) => "Blocked (VPN down)",
            Status::Direct => "Direct — not protected",
            Status::Panic => "Panic — everything cut",
            Status::Unenforced => "Not enforced",
        }
    }

    pub fn explanation(&self) -> String {
        match self {
            Status::Off => "The hotspot is off. Nothing is being shared.".into(),
            Status::Leftover(iface) => format!(
                "The hotspot was stopped outside this app. Its firewall rules are still on {iface} and can get in the way of normal Wi-Fi there. Remove them, or start the hotspot again."
            ),
            Status::Protected => {
                "Devices on the hotspot reach the internet only through your VPN.".into()
            }
            Status::Blocked(why) => format!(
                "{why} Devices stay connected to the hotspot but get no internet. Nothing falls back to your plain connection."
            ),
            Status::Direct => {
                "Devices on the hotspot use your plain wired connection. Your VPN is not involved.".into()
            }
            Status::Panic => {
                "All hotspot traffic is cut. Devices stay connected to the Wi-Fi network and get nothing.".into()
            }
            Status::Unenforced => {
                "The hotspot is running without this app's rules. Devices may be using your plain connection. Stop it, then start it from here.".into()
            }
        }
    }

    /// CSS class for the status light.
    pub fn class(&self) -> &'static str {
        match self {
            Status::Off | Status::Leftover(_) => "pn-off",
            Status::Protected => "pn-protected",
            Status::Blocked(_) => "pn-blocked",
            Status::Direct => "pn-direct",
            Status::Panic | Status::Unenforced => "pn-danger",
        }
    }
}

/// What the app could observe about the machine.
#[derive(Clone, Debug, Default)]
pub struct Observed {
    /// The hotspot connection is active on this interface.
    pub hotspot_iface: Option<String>,
    /// The VPN interface exists and is up.
    pub vpn_up: bool,
    /// Internet-bound traffic from this PC leaves through this interface.
    pub internet_dev: Option<String>,
    /// The helper looked for the firewall table and it was gone (another
    /// program flushed the firewall).
    pub rules_missing: bool,
}

pub fn compute(state: Option<&State>, seen: &Observed) -> Status {
    let Some(hotspot) = &seen.hotspot_iface else {
        return match state {
            Some(s) if !seen.rules_missing => Status::Leftover(s.plan.hotspot.clone()),
            _ => Status::Off,
        };
    };
    if seen.rules_missing {
        return Status::Unenforced;
    }
    let Some(state) = state.filter(|s| s.plan.hotspot == *hotspot) else {
        return Status::Unenforced;
    };
    match state.plan.mode {
        Mode::Panic => Status::Panic,
        Mode::Direct => Status::Direct,
        Mode::VpnRequired => {
            let vpn = state.plan.vpn.as_deref().unwrap_or("");
            if !seen.vpn_up {
                Status::Blocked(format!("The VPN interface {vpn} is down."))
            } else if seen.internet_dev.as_deref() != Some(vpn) {
                Status::Blocked(format!(
                    "The VPN interface {vpn} is up but internet traffic isn't routed through it."
                ))
            } else {
                Status::Protected
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Plan;

    fn state(mode: Mode) -> State {
        State {
            plan: Plan {
                mode,
                hotspot: "wlan0".into(),
                vpn: Some("wg0".into()),
                uplink: Some("eno1".into()),
                dns: Some("10.2.0.1".into()),
                blocked: vec![],
                isolate_host: true,
                block_dot: true,
            },
            before_panic: None,
            applied_at: 0,
            saved_rp_filter: None,
        }
    }

    fn seen(hotspot: Option<&str>, vpn_up: bool, dev: Option<&str>) -> Observed {
        Observed {
            hotspot_iface: hotspot.map(str::to_string),
            vpn_up,
            internet_dev: dev.map(str::to_string),
            rules_missing: false,
        }
    }

    #[test]
    fn every_status() {
        let vpn = state(Mode::VpnRequired);
        assert_eq!(compute(None, &seen(None, true, Some("wg0"))), Status::Off);
        assert_eq!(
            compute(Some(&vpn), &seen(None, true, Some("wg0"))),
            Status::Leftover("wlan0".into())
        );
        // The state file says loaded, but the table is gone: never "Protected".
        let mut gone = seen(Some("wlan0"), true, Some("wg0"));
        gone.rules_missing = true;
        assert_eq!(compute(Some(&vpn), &gone), Status::Unenforced);
        assert_eq!(
            compute(Some(&vpn), &seen(Some("wlan0"), true, Some("wg0"))),
            Status::Protected
        );
        assert!(matches!(
            compute(Some(&vpn), &seen(Some("wlan0"), false, Some("eno1"))),
            Status::Blocked(_)
        ));
        // VPN interface up but split-tunnelled: still reported as blocked.
        assert!(matches!(
            compute(Some(&vpn), &seen(Some("wlan0"), true, Some("eno1"))),
            Status::Blocked(_)
        ));
        assert_eq!(
            compute(
                Some(&state(Mode::Direct)),
                &seen(Some("wlan0"), false, Some("eno1"))
            ),
            Status::Direct
        );
        assert_eq!(
            compute(
                Some(&state(Mode::Panic)),
                &seen(Some("wlan0"), true, Some("wg0"))
            ),
            Status::Panic
        );
        // Hotspot running with no rules, or rules for another interface.
        assert_eq!(
            compute(None, &seen(Some("wlan0"), true, Some("wg0"))),
            Status::Unenforced
        );
        assert_eq!(
            compute(Some(&vpn), &seen(Some("wlan1"), true, Some("wg0"))),
            Status::Unenforced
        );
    }
}
