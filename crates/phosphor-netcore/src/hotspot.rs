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

/// What NetworkManager says about one Wi-Fi adapter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NmDevice {
    /// 10 = unmanaged, 20 = unavailable, 30 and up = usable.
    pub state: u32,
    /// NetworkManager's own Wi-Fi support isn't installed.
    pub plugin_missing: bool,
    pub ap: Option<bool>,
}

/// Parse `nmcli -t -e no -f GENERAL.STATE,GENERAL.NM-PLUGIN-MISSING,WIFI-PROPERTIES.AP device show X`.
pub fn parse_nm_device(text: &str) -> NmDevice {
    let mut d = NmDevice::default();
    for (key, value) in text.lines().filter_map(|l| l.split_once(':')) {
        let value = value.trim();
        match key {
            "GENERAL.STATE" => {
                d.state = value
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0)
            }
            "GENERAL.NM-PLUGIN-MISSING" => d.plugin_missing = value == "yes",
            "WIFI-PROPERTIES.AP" => d.ap = Some(value == "yes"),
            _ => {}
        }
    }
    d
}

pub fn nm_device(iface: &str) -> Option<NmDevice> {
    crate::validate::iface(iface).ok()?;
    // An adapter without the Wi-Fi plugin has no WIFI-PROPERTIES; asking
    // for them there is an error, so they're asked for separately.
    let show = |fields: &str| {
        crate::run(
            "nmcli",
            &["-t", "-e", "no", "-f", fields, "device", "show", iface],
        )
    };
    let mut text = show("GENERAL.STATE,GENERAL.NM-PLUGIN-MISSING").ok()?;
    text.push_str(&show("WIFI-PROPERTIES").unwrap_or_default());
    Some(parse_nm_device(&text))
}

/// `nmcli -t -f WIFI-HW,WIFI radio` as (hardware switch on, Wi-Fi on).
/// A missing hardware switch counts as on.
pub fn parse_radio(text: &str) -> (bool, bool) {
    let mut f = text.trim().split(':');
    let hw = f.next() != Some("disabled");
    (hw, f.next() != Some("disabled"))
}

pub const PLUGIN_MISSING: &str = "Your Wi-Fi adapter is fine, but NetworkManager's Wi-Fi support isn't installed, so it can't start a hotspot. On Rocky, RHEL and Fedora, install the package \"NetworkManager-wifi\", restart the PC, then start again.";
const SWITCHED_OFF: &str = "Wi-Fi is blocked by a hardware switch, a keyboard airplane-mode key or the BIOS. Turn it on there, then start again.";

/// A reason this adapter can't host that the app can't fix by itself.
pub fn blocker(iface: &str) -> Option<&'static str> {
    if nm_device(iface).is_some_and(|d| d.plugin_missing) {
        return Some(PLUGIN_MISSING);
    }
    let radio = crate::run("nmcli", &["-t", "-f", "WIFI-HW,WIFI", "radio"]).ok()?;
    (!parse_radio(&radio).0).then_some(SWITCHED_OFF)
}

/// Get the adapter ready to host: switch Wi-Fi on if it's off (common on a
/// wired PC), hand the adapter to NetworkManager if it isn't managing it,
/// and wait until it's usable. Without this NetworkManager only says "no
/// suitable device found".
pub fn prepare(iface: &str) -> Result<(), String> {
    crate::validate::iface(iface)?;
    if !nm_running() {
        return Err("NetworkManager isn't running. The hotspot needs it.".into());
    }
    if let Some(why) = blocker(iface) {
        return Err(why.into());
    }
    let radio = crate::run("nmcli", &["-t", "-f", "WIFI-HW,WIFI", "radio"])?;
    if !parse_radio(&radio).1 {
        crate::run("nmcli", &["radio", "wifi", "on"]).map_err(|e| {
            format!("Wi-Fi is switched off on this PC and couldn't be switched on. {e}")
        })?;
    }
    let mut asked = false;
    for _ in 0..60 {
        let d = nm_device(iface).ok_or(format!(
            "NetworkManager doesn't know the adapter {iface}. Unplug it and plug it back in, or restart the PC."
        ))?;
        match d.state {
            30.. => {
                return if d.ap == Some(false) {
                    Err(format!("NetworkManager says {iface} can't host a hotspot (no access-point support in its driver)."))
                } else {
                    Ok(())
                };
            }
            // Someone told NetworkManager to leave this adapter alone.
            0..=10 if !asked => {
                asked = true;
                crate::run("nmcli", &["device", "set", iface, "managed", "yes"]).map_err(|e| {
                    format!("NetworkManager is set to leave {iface} alone, and that couldn't be changed. {e}")
                })?;
            }
            _ => {}
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err(
        if !crate::has_program("wpa_supplicant") && !crate::has_program("iwd") {
            "wpa_supplicant isn't installed. NetworkManager needs it for Wi-Fi. Install the package \"wpa_supplicant\", then start again.".into()
        } else {
            format!("NetworkManager reports the adapter {iface} as unavailable. The driver or its firmware may not have loaded; \"journalctl -b -k\" shows why.")
        },
    )
}

/// Every interface that is hosting a Wi-Fi network right now, from the
/// text of `iw dev`. This sees hotspots started from the system settings
/// or by other tools, not only this app's.
pub fn parse_ap_ifaces(iw_dev: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in iw_dev.lines().map(str::trim) {
        if let Some(n) = line.strip_prefix("Interface ") {
            current = Some(n.trim().to_string());
        } else if line == "type AP" {
            out.extend(current.take());
        }
    }
    out
}

/// The interface a hotspot is running on. If there are several, the one
/// this app's rules are for (`prefer`) comes first.
pub fn active_iface(prefer: Option<&str>) -> Option<String> {
    let list = parse_ap_ifaces(&crate::run("iw", &["dev"]).ok()?);
    prefer
        .and_then(|p| list.iter().find(|i| *i == p).cloned())
        .or(list.into_iter().next())
}

/// Stop whatever hotspot runs on `iface`, and make sure it really stopped.
pub fn stop(iface: &str) -> Result<(), String> {
    crate::validate::iface(iface)?;
    let _ = down();
    let on = || active_iface(Some(iface)).as_deref() == Some(iface);
    if on() {
        // Not this app's connection (started from system settings).
        let _ = crate::run("nmcli", &["device", "disconnect", iface]);
    }
    for _ in 0..20 {
        if !on() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err(format!(
        "The hotspot on {iface} didn't stop, so its firewall rules were left in place. Try again, or stop it where it was started."
    ))
}

/// May this user save system-wide connections without a password? Yes on
/// Rocky, RHEL, Fedora and Arch; no on Debian.
pub fn may_save_for_everyone() -> bool {
    crate::run(
        "nmcli",
        &["-t", "-f", "PERMISSION,VALUE", "general", "permissions"],
    )
    .is_ok_and(|o| {
        o.lines()
            .any(|l| l == "org.freedesktop.NetworkManager.settings.modify.system:yes")
    })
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
            // Without this, ':' and '\\' in a password come back escaped.
            "-e",
            "no",
            "-g",
            "802-11-wireless-security.psk",
            "connection",
            "show",
            "id",
            CONNECTION_ID,
        ],
    )
    .ok()?;
    // Only the line end: a password may begin or end with a space.
    let p = out.trim_end_matches(['\n', '\r']).to_string();
    (!p.is_empty()).then_some(p)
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
    fn finds_any_access_point() {
        let t = "phy#1\n\tInterface wlp9s0\n\t\tifindex 5\n\t\ttype managed\nphy#0\n\tUnnamed/non-netdev interface\n\t\ttype P2P-device\n\tInterface wlp5s0\n\t\tssid Hotspot\n\t\ttype AP\n\t\tchannel 6 (2437 MHz)\n";
        assert_eq!(parse_ap_ifaces(t), vec!["wlp5s0"]);
        assert!(parse_ap_ifaces("phy#0\n\tInterface wlan0\n\t\ttype managed\n").is_empty());
    }

    #[test]
    fn reads_what_networkmanager_says() {
        let d = parse_nm_device(
            "GENERAL.STATE:20 (unavailable)\nGENERAL.NM-PLUGIN-MISSING:no\nWIFI-PROPERTIES.WEP:yes\nWIFI-PROPERTIES.AP:yes\n",
        );
        assert_eq!((d.state, d.plugin_missing, d.ap), (20, false, Some(true)));
        let d = parse_nm_device("GENERAL.STATE:10 (unmanaged)\nGENERAL.NM-PLUGIN-MISSING:yes\n");
        assert_eq!((d.state, d.plugin_missing, d.ap), (10, true, None));
        assert_eq!(parse_radio("enabled:disabled\n"), (true, false));
        assert_eq!(parse_radio("disabled:enabled\n"), (false, true));
        assert_eq!(parse_radio("missing:enabled\n"), (true, true));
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
