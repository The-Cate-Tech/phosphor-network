// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Known adapter behaviour, kept as data (data/quirks.toml), not code.
//!
//! The kernel reports what a radio *says* it can do. This file records
//! what people have *seen* it do. A fix is a small pull request to the
//! TOML file. See docs/ADAPTERS.md for the format.

use serde::{Deserialize, Serialize};

/// The quirks that ship with this build.
pub const BUILTIN: &str = include_str!("../../../data/quirks.toml");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Tested as a hotspot by the maintainer with this app.
    Verified,
    /// Reported working by users or by the driver's own documentation.
    Reported,
    /// Nothing known: the kernel says it supports AP mode, nobody has
    /// confirmed it here.
    #[default]
    DetectedOnly,
    /// Known to be unreliable or broken as a hotspot.
    Problem,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Verified => "Verified",
            Tier::Reported => "Reported working",
            Tier::DetectedOnly => "Detected only",
            Tier::Problem => "Known problems",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quirk {
    /// Kernel driver name, e.g. "iwlwifi".
    pub driver: String,
    /// Optional device IDs ("pci:8086:2725", "usb:0bda:c811"). Empty
    /// means "every device on this driver".
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub tier: Tier,
    /// If set, the hotspot is only offered on these bands ("2.4", "5",
    /// "6") even when the kernel reports more.
    #[serde(default)]
    pub ap_bands: Option<Vec<String>>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    quirk: Vec<Quirk>,
}

#[derive(Clone, Debug, Default)]
pub struct Quirks(Vec<Quirk>);

impl Quirks {
    pub fn parse(text: &str) -> Result<Quirks, String> {
        let f: File = toml::from_str(text).map_err(|e| format!("quirks file: {e}"))?;
        for q in &f.quirk {
            for id in &q.ids {
                if !valid_id(id) {
                    return Err(format!("quirks file: bad id {id:?} (driver {})", q.driver));
                }
            }
            if let Some(b) = &q.ap_bands {
                for band in b {
                    if !["2.4", "5", "6"].contains(&band.as_str()) {
                        return Err(format!(
                            "quirks file: bad band {band:?} (driver {})",
                            q.driver
                        ));
                    }
                }
            }
        }
        Ok(Quirks(f.quirk))
    }

    /// The built-in list, then any extra files (later files win ties).
    /// A broken extra file is skipped and reported, never fatal.
    pub fn load(extra_files: &[std::path::PathBuf]) -> (Quirks, Vec<String>) {
        let mut all = Quirks::parse(BUILTIN).expect("built-in quirks.toml is valid");
        let mut problems = Vec::new();
        for path in extra_files {
            match std::fs::read_to_string(path) {
                Ok(text) => match Quirks::parse(&text) {
                    Ok(q) => all.0.extend(q.0),
                    Err(e) => problems.push(format!("{}: {e}", path.display())),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => problems.push(format!("{}: {e}", path.display())),
            }
        }
        (all, problems)
    }

    /// The best match: an entry naming this exact device beats an entry
    /// for the whole driver; among equals the later entry wins.
    pub fn find(&self, driver: &str, id: &str) -> Option<&Quirk> {
        let id = id.to_ascii_lowercase();
        let exact = self
            .0
            .iter()
            .rev()
            .find(|q| q.driver == driver && q.ids.iter().any(|i| i.eq_ignore_ascii_case(&id)));
        exact.or_else(|| {
            self.0
                .iter()
                .rev()
                .find(|q| q.driver == driver && q.ids.is_empty())
        })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn valid_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split(':').collect();
    parts.len() == 3
        && ["pci", "usb", "sdio"].contains(&parts[0])
        && parts[1..]
            .iter()
            .all(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_file_parses_and_covers_the_main_families() {
        let q = Quirks::parse(BUILTIN).unwrap();
        for driver in ["iwlwifi", "mt7921e", "ath9k", "ath10k_pci", "rtw89_8852ce"] {
            assert!(
                q.find(driver, "pci:0000:0000").is_some(),
                "{driver} missing"
            );
        }
        let intel = q.find("iwlwifi", "pci:8086:2725").unwrap();
        assert_eq!(intel.ap_bands.as_deref(), Some(&["2.4".to_string()][..]));
    }

    #[test]
    fn exact_device_beats_driver_wide_entry() {
        let q = Quirks::parse(
            r#"
[[quirk]]
driver = "rtw89_8852ce"
tier = "detected_only"
note = "whole driver"

[[quirk]]
driver = "rtw89_8852ce"
ids = ["pci:10ec:c852"]
tier = "verified"
note = "this card"
"#,
        )
        .unwrap();
        assert_eq!(
            q.find("rtw89_8852ce", "PCI:10EC:C852").unwrap().note,
            "this card"
        );
        assert_eq!(
            q.find("rtw89_8852ce", "pci:10ec:ffff").unwrap().note,
            "whole driver"
        );
        assert!(q.find("nope", "pci:10ec:c852").is_none());
    }

    #[test]
    fn bad_files_are_refused() {
        assert!(Quirks::parse("[[quirk]]\ndriver = \"x\"\nids = [\"pci:zz\"]\n").is_err());
        assert!(Quirks::parse("[[quirk]]\ndriver = \"x\"\nap_bands = [\"7\"]\n").is_err());
        assert!(Quirks::parse("[[quirk]]\ntier = \"verified\"\n").is_err());
    }
}
