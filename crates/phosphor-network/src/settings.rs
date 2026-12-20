// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! What the app remembers between runs: ~/.config/phosphor-network/settings.json.
//! The Wi-Fi password is NOT stored here. It lives only in NetworkManager,
//! which keeps it in a root-only file.

use phosphor_netcore::hotspot::{Band, Security};
use phosphor_netcore::rules::Mode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: String,
    pub radio: String,
    pub ssid: String,
    pub band: Band,
    pub security: Security,
    pub mode: Mode,
    pub vpn: String,
    pub dns: String,
    pub uplink: String,
    pub isolate_host: bool,
    pub block_dot: bool,
    pub blocked: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            look: "modern".into(),
            radio: String::new(),
            ssid: "Phosphor".into(),
            band: Band::Ghz24,
            security: Security::Wpa2,
            mode: Mode::VpnRequired,
            vpn: String::new(),
            dns: String::new(),
            uplink: String::new(),
            isolate_host: true,
            block_dot: true,
            blocked: Vec::new(),
        }
    }
}

pub fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("phosphor-network")
        .join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s: Settings = std::fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        // Direct mode and Panic are never restored from disk: every run
        // starts from "VPN required", and Direct takes a deliberate click.
        s.mode = Mode::VpnRequired;
        s
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, text);
        }
    }
}
