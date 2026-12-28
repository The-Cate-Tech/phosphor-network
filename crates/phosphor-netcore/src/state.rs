// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The record of which rules are loaded right now.
//!
//! The helper writes it (as root) after every change; the app reads it.
//! It lives in /run, so it disappears on reboot together with the rules
//! it describes.

use crate::rules::{Mode, Plan};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DIR: &str = "/run/phosphor-network";

pub fn path() -> PathBuf {
    Path::new(DIR).join("state.json")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub plan: Plan,
    /// The mode to return to after a panic.
    #[serde(default)]
    pub before_panic: Option<Mode>,
    /// Seconds since 1970 when the rules were loaded.
    pub applied_at: u64,
    /// Direct mode loosens the wired interface's reverse-path filter while
    /// it runs; this is the value to put back.
    #[serde(default)]
    pub saved_rp_filter: Option<(String, String)>,
}

impl State {
    pub fn read_from(p: &Path) -> Option<State> {
        let text = crate::read_host(p)?;
        let s: State = serde_json::from_str(&text).ok()?;
        // Never trust the file further than a plan that still validates.
        s.plan.checked().ok()?;
        Some(s)
    }

    pub fn read() -> Option<State> {
        State::read_from(&path())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("state serializes")
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects_tampering() {
        let dir = std::env::temp_dir().join(format!("pn-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("state.json");
        let s = State {
            plan: Plan {
                mode: Mode::VpnRequired,
                hotspot: "wlan0".into(),
                vpn: Some("wg0".into()),
                uplink: Some("eno1".into()),
                dns: Some("10.2.0.1".into()),
                blocked: vec!["aa:bb:cc:dd:ee:ff".into()],
                isolate_host: true,
                block_dot: true,
            },
            before_panic: None,
            applied_at: 1_797_000_000,
            saved_rp_filter: None,
        };
        std::fs::write(&p, s.to_json()).unwrap();
        assert_eq!(State::read_from(&p), Some(s.clone()));

        let bad = s.to_json().replace("wlan0", "wlan0\\\" accept");
        std::fs::write(&p, bad).unwrap();
        assert_eq!(State::read_from(&p), None);
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(State::read_from(&p), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
