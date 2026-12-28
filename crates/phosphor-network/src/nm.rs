// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Creating the hotspot connection in NetworkManager, over D-Bus.
//!
//! This is the one NetworkManager call that carries the Wi-Fi password.
//! It goes over the system bus so the password never appears on a
//! command line (where other local programs could read it).

use glib::prelude::*;
use gtk::{gio, glib};
use phosphor_netcore::hotspot::{self, Config, Security, CONNECTION_ID};
use std::collections::HashMap;

type Section = HashMap<String, glib::Variant>;

fn random_uuid() -> Result<String, String> {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| format!("/dev/urandom: {e}"))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// The NetworkManager settings for the hotspot, as `a{sa{sv}}`.
/// `owner`: save it as this user's own connection instead of a system-wide
/// one (no password needed on Debian; the hotspot then stops at logout).
pub fn connection_settings(cfg: &Config, uuid: &str, owner: Option<&str>) -> glib::Variant {
    let s = |v: &str| v.to_variant();
    let mut con = Section::new();
    con.insert("id".into(), s(CONNECTION_ID));
    con.insert("uuid".into(), s(uuid));
    con.insert("type".into(), s("802-11-wireless"));
    con.insert("interface-name".into(), s(&cfg.iface));
    // Never start by itself (at boot, on resume). The hotspot only comes
    // up from this app, after the firewall rules are loaded.
    con.insert("autoconnect".into(), false.to_variant());

    if let Some(user) = owner {
        con.insert(
            "permissions".into(),
            vec![format!("user:{user}:")].to_variant(),
        );
    }

    let mut wifi = Section::new();
    wifi.insert(
        "ssid".into(),
        glib::Variant::array_from_fixed_array(cfg.ssid.as_bytes()),
    );
    wifi.insert("mode".into(), s("ap"));
    wifi.insert("band".into(), s(cfg.band.nm()));

    let mut sec = Section::new();
    sec.insert("key-mgmt".into(), s(cfg.security.key_mgmt()));
    sec.insert("psk".into(), s(&cfg.passphrase));
    if cfg.security == Security::Wpa3 {
        // WPA3 requires protected management frames.
        sec.insert("pmf".into(), 3i32.to_variant());
    }
    // AES only: no WPA1, no TKIP. WPA3 needs this spelled out too: without
    // it wpa_supplicant tries WPA1 as well and refuses to start.
    sec.insert("proto".into(), vec!["rsn"].to_variant());
    sec.insert("pairwise".into(), vec!["ccmp"].to_variant());
    sec.insert("group".into(), vec!["ccmp"].to_variant());

    let mut ipv4 = Section::new();
    ipv4.insert("method".into(), s("shared"));
    let mut ipv6 = Section::new();
    ipv6.insert("method".into(), s("disabled"));

    let mut all: HashMap<String, Section> = HashMap::new();
    all.insert("connection".into(), con);
    all.insert("802-11-wireless".into(), wifi);
    all.insert("802-11-wireless-security".into(), sec);
    all.insert("ipv4".into(), ipv4);
    all.insert("ipv6".into(), ipv6);
    all.to_variant()
}

/// Save the hotspot connection in NetworkManager (does not start it).
pub fn add_connection(cfg: &Config) -> Result<(), String> {
    cfg.check()?;
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
        .map_err(|e| format!("system bus: {}", e.message()))?;
    let owner = (!hotspot::may_save_for_everyone())
        .then(|| glib::user_name().to_string_lossy().into_owned());
    let params = glib::Variant::tuple_from_iter([connection_settings(
        cfg,
        &random_uuid()?,
        owner.as_deref(),
    )]);
    bus.call_sync(
        Some("org.freedesktop.NetworkManager"),
        "/org/freedesktop/NetworkManager/Settings",
        "org.freedesktop.NetworkManager.Settings",
        "AddConnection",
        Some(&params),
        None,
        // Some distros (Debian) ask for a password here: allow the prompt,
        // and allow time to answer it.
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        180_000,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|mut e| {
        gio::DBusError::strip_remote_error(&mut e);
        format!(
            "NetworkManager refused the hotspot settings: {}",
            e.message()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_netcore::hotspot::Band;

    #[test]
    fn settings_have_the_shape_networkmanager_expects() {
        let cfg = Config {
            iface: "wlp5s0".into(),
            ssid: "Phosphor".into(),
            passphrase: "abcd-efgh-jkmn-pqrs".into(),
            band: Band::Ghz5,
            security: Security::Wpa2,
        };
        let uuid = random_uuid().unwrap();
        assert_eq!(uuid.len(), 36);
        let v = connection_settings(&cfg, &uuid, Some("dennis"));
        assert_eq!(v.type_().as_str(), "a{sa{sv}}");
        let all: HashMap<String, HashMap<String, glib::Variant>> = v.get().unwrap();
        assert_eq!(all["connection"]["autoconnect"].get::<bool>(), Some(false));
        assert_eq!(
            all["connection"]["permissions"].get::<Vec<String>>(),
            Some(vec!["user:dennis:".to_string()])
        );
        assert_eq!(all["connection"]["id"].str(), Some(CONNECTION_ID));
        assert_eq!(all["802-11-wireless"]["ssid"].type_().as_str(), "ay");
        assert_eq!(all["802-11-wireless"]["mode"].str(), Some("ap"));
        assert_eq!(all["802-11-wireless"]["band"].str(), Some("a"));
        assert_eq!(
            all["802-11-wireless-security"]["key-mgmt"].str(),
            Some("wpa-psk")
        );
        assert_eq!(
            all["802-11-wireless-security"]["proto"].type_().as_str(),
            "as"
        );
        assert_eq!(all["ipv4"]["method"].str(), Some("shared"));
        assert_eq!(all["ipv6"]["method"].str(), Some("disabled"));
    }
}
