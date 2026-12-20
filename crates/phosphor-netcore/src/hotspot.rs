// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The hotspot itself, hosted by NetworkManager in "shared" mode (which
//! brings NAT and a DHCP server). NetworkManager is driven through
//! `nmcli` as a separate program for everything that carries no secret.
//! The one call that carries the Wi-Fi password (creating the
//! connection) goes over D-Bus from the app, so the password never
//! appears on a command line.

use serde::{Deserialize, Serialize};

/// The NetworkManager connection this app owns. Only ever this one.
pub const CONNECTION_ID: &str = "Phosphor Hotspot";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    #[default]
    Ghz24,
    Ghz5,
}

impl Band {
    /// NetworkManager's name for the band.
    pub fn nm(self) -> &'static str {
        match self {
            Band::Ghz24 => "bg",
            Band::Ghz5 => "a",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Band::Ghz24 => "2.4 GHz",
            Band::Ghz5 => "5 GHz",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Band::Ghz24 => "2.4",
            Band::Ghz5 => "5",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    /// WPA2 (AES). Works with every device.
    #[default]
    Wpa2,
    /// WPA3 (SAE). Stronger; some older devices can't join.
    Wpa3,
}

impl Security {
    pub fn key_mgmt(self) -> &'static str {
        match self {
            Security::Wpa2 => "wpa-psk",
            Security::Wpa3 => "sae",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Security::Wpa2 => "WPA2",
            Security::Wpa3 => "WPA3",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub iface: String,
    pub ssid: String,
    pub passphrase: String,
    pub band: Band,
    pub security: Security,
}

impl Config {
    pub fn check(&self) -> Result<(), String> {
        crate::validate::iface(&self.iface)?;
        crate::validate::ssid(&self.ssid)?;
        crate::validate::passphrase(&self.passphrase)?;
        Ok(())
    }
}

/// A fresh random password: four groups of four characters from an
/// alphabet without look-alikes (no 0/o, 1/l/i). About 79 bits.
pub fn random_passphrase() -> Result<String, String> {
    use std::io::Read;
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut f = std::fs::File::open("/dev/urandom").map_err(|e| format!("/dev/urandom: {e}"))?;
    let mut out = String::new();
    let mut buf = [0u8; 1];
    while out.len() < 19 {
        f.read_exact(&mut buf)
            .map_err(|e| format!("/dev/urandom: {e}"))?;
        // Rejection sampling: no bias toward the start of the alphabet.
        let limit = 256 - (256 % ALPHABET.len());
        if (buf[0] as usize) < limit {
            if out.len() % 5 == 4 {
                out.push('-');
            }
            out.push(ALPHABET[buf[0] as usize % ALPHABET.len()] as char);
        }
    }
    Ok(out)
}

pub fn nm_running() -> bool {
    crate::run("nmcli", &["-t", "-f", "RUNNING", "general"])
        .map(|o| o.trim() == "running")
        .unwrap_or(false)
}

/// Parse `nmcli -t -f NAME,DEVICE connection show --active` and return
/// the interface the hotspot connection is active on.
pub fn parse_active(text: &str) -> Option<String> {
    for line in text.lines() {
        // Terse output escapes ':' inside values as '\:'. Our name has none.
        if let Some(dev) = line.strip_prefix(&format!("{CONNECTION_ID}:")) {
            if !dev.is_empty() {
                return Some(dev.to_string());
            }
        }
    }
    None
}

/// The interface the hotspot is running on, if it is running.
pub fn active_iface() -> Option<String> {
    let out = crate::run(
        "nmcli",
        &["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"],
    )
    .ok()?;
    parse_active(&out)
}

pub fn exists() -> bool {
    crate::run("nmcli", &["-t", "-f", "NAME", "connection", "show"])
        .map(|o| o.lines().any(|l| l == CONNECTION_ID))
        .unwrap_or(false)
}

pub fn up() -> Result<(), String> {
    crate::run("nmcli", &["connection", "up", "id", CONNECTION_ID]).map(|_| ())
}

pub fn down() -> Result<(), String> {
    crate::run("nmcli", &["connection", "down", "id", CONNECTION_ID]).map(|_| ())
}

pub fn delete() -> Result<(), String> {
    if exists() {
        crate::run("nmcli", &["connection", "delete", "id", CONNECTION_ID]).map(|_| ())
    } else {
        Ok(())
    }
}

/// The saved password, read back from NetworkManager (it prints to its
/// output, not to a command line).
pub fn saved_passphrase() -> Option<String> {
    let out = crate::run(
        "nmcli",
        &[
            "-s",
            "-g",
            "802-11-wireless-security.psk",
            "connection",
            "show",
            "id",
            CONNECTION_ID,
        ],
    )
    .ok()?;
    let p = out.trim().to_string();
    (!p.is_empty()).then_some(p)
}

/// The saved network name.
pub fn saved_ssid() -> Option<String> {
    let out = crate::run(
        "nmcli",
        &[
            "-g",
            "802-11-wireless.ssid",
            "connection",
            "show",
            "id",
            CONNECTION_ID,
        ],
    )
    .ok()?;
    let s = out.trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passphrases_are_valid_and_differ() {
        let a = random_passphrase().unwrap();
        let b = random_passphrase().unwrap();
        assert_eq!(a.len(), 19);
        assert_eq!(a.matches('-').count(), 3);
        assert!(crate::validate::passphrase(&a).is_ok());
        assert!(!a.contains(['0', 'o', '1', 'l', 'i']));
        assert_ne!(a, b);
    }

    #[test]
    fn finds_the_active_hotspot() {
        let t = "Wired connection 1:eno1\nPhosphor Hotspot:wlp5s0\nproton:proton0\n";
        assert_eq!(parse_active(t).as_deref(), Some("wlp5s0"));
        assert_eq!(parse_active("Wired connection 1:eno1\n"), None);
        assert_eq!(parse_active("Phosphor Hotspot:\n"), None);
        assert_eq!(parse_active("Not Phosphor Hotspot:wlan0\n"), None);
    }

    #[test]
    fn config_checks() {
        let mut c = Config {
            iface: "wlan0".into(),
            ssid: "Phosphor".into(),
            passphrase: "abcd-efgh-jkmn-pqrs".into(),
            band: Band::Ghz24,
            security: Security::Wpa2,
        };
        assert!(c.check().is_ok());
        c.passphrase = "short".into();
        assert!(c.check().is_err());
    }
}
