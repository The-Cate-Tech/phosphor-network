// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Strict checks on every value that ends up inside a firewall rule or a
//! command line. The helper runs as root, so nothing reaches `nft` or `iw`
//! without passing through here first.

/// A Linux interface name: 1 to 15 characters from a small safe set.
pub fn iface(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= 15
        && name != "."
        && name != ".."
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.=+".contains(&b));
    if ok {
        Ok(name)
    } else {
        Err(format!("not a valid interface name: {name:?}"))
    }
}

/// A MAC address, returned in lower case (`aa:bb:cc:dd:ee:ff`).
pub fn mac(addr: &str) -> Result<String, String> {
    let parts: Vec<&str> = addr.split(':').collect();
    let ok = parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    if ok {
        Ok(addr.to_ascii_lowercase())
    } else {
        Err(format!("not a valid MAC address: {addr:?}"))
    }
}

/// A Wi-Fi network name: 1 to 32 bytes.
pub fn ssid(name: &str) -> Result<&str, String> {
    if name.is_empty() || name.len() > 32 {
        Err("the network name must be 1 to 32 bytes long".into())
    } else {
        Ok(name)
    }
}

/// A WPA passphrase: 8 to 63 printable ASCII characters.
pub fn passphrase(p: &str) -> Result<&str, String> {
    let ok = (8..=63).contains(&p.len()) && p.bytes().all(|b| (0x20..=0x7e).contains(&b));
    if ok {
        Ok(p)
    } else {
        Err("the password must be 8 to 63 plain characters".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iface_names() {
        assert!(iface("wlan0").is_ok());
        assert!(iface("wlp4s0").is_ok());
        assert!(iface("proton0").is_ok());
        // wg-quick allows these two; a leading dash would look like an option.
        assert!(iface("wg-US+1=a").is_ok());
        assert!(iface("-rf").is_err());
        assert!(iface("").is_err());
        assert!(iface("..").is_err());
        assert!(iface("a234567890123456").is_err());
        assert!(iface("wlan0\"; drop").is_err());
        assert!(iface("wl an").is_err());
        assert!(iface("wlan0\n").is_err());
    }

    #[test]
    fn macs() {
        assert_eq!(mac("AA:bb:0C:dd:EE:ff").unwrap(), "aa:bb:0c:dd:ee:ff");
        assert!(mac("aa:bb:cc:dd:ee").is_err());
        assert!(mac("aa:bb:cc:dd:ee:fg").is_err());
        assert!(mac("aa:bb:cc:dd:ee:ff }").is_err());
    }

    #[test]
    fn wifi_names_and_passwords() {
        assert!(ssid("Phosphor").is_ok());
        assert!(ssid("").is_err());
        assert!(ssid(&"x".repeat(33)).is_err());
        assert!(passphrase("12345678").is_ok());
        assert!(passphrase("short").is_err());
        assert!(passphrase(&"x".repeat(64)).is_err());
        assert!(passphrase("pässword1").is_err());
    }
}
