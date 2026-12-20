// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! phosphor-netcore: the network engine shared by Phosphor Network (and,
//! later, Phosphor Shield and Phosphor's own network-activity view).
//!
//! Everything here is plain Rust with no GUI and no root: it reads sysfs,
//! parses the output of `iw`/`ip`, and *generates* firewall rules as text.
//! Only the privileged helper ever loads those rules into the kernel.
//!
//! No network calls. Nothing here opens a socket.

pub mod adapters;
pub mod devices;
pub mod hotspot;
pub mod ifaces;
pub mod quirks;
pub mod rules;
pub mod state;
pub mod status;
pub mod validate;

/// Run a program with a fixed, safe search path and return its stdout.
/// `Err` carries a short human-readable reason.
pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(program)
        .args(args)
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("{program}: {}", err.trim()))
    }
}
