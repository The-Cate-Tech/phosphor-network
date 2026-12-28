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
    let out = host_command(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("{program}: {}", err.trim()))
    }
}

pub const SAFE_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

/// Running inside the Flatpak sandbox?
pub fn sandboxed() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// A command that runs on the real system. Inside Flatpak the sandbox has
/// no nmcli, iw or pkexec, so it goes through `flatpak-spawn --host`.
pub fn host_command(program: &str) -> std::process::Command {
    if sandboxed() {
        let mut c = std::process::Command::new("flatpak-spawn");
        c.arg("--host")
            .arg(format!("--env=PATH={SAFE_PATH}"))
            .arg("--env=LC_ALL=C")
            .arg(program);
        c
    } else {
        let mut c = std::process::Command::new(program);
        c.env("PATH", SAFE_PATH).env("LC_ALL", "C");
        c
    }
}

/// Read a small text file from the real system (the sandbox hides /run,
/// /etc and parts of /sys).
pub fn read_host(path: &std::path::Path) -> Option<String> {
    if sandboxed() {
        run("cat", &["--", &path.to_string_lossy()]).ok()
    } else {
        std::fs::read_to_string(path).ok()
    }
}

/// Is this program installed on the real system?
pub fn has_program(name: &str) -> bool {
    if sandboxed() {
        run("which", &[name]).is_ok()
    } else {
        SAFE_PATH
            .split(':')
            .any(|d| std::path::Path::new(d).join(name).is_file())
    }
}
