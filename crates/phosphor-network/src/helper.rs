// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Talking to the privileged helper, and installing it when the app runs
//! from an AppImage or Flatpak (which can't install a root helper or a
//! polkit policy by themselves).

use gtk::glib;
use phosphor_netcore::rules::Plan;
use phosphor_netcore::{host_command, run, sandboxed};
use std::path::PathBuf;

/// Where the privileged helper is installed. Packagers set
/// PHOSPHOR_NETWORK_HELPER at build time if their libexec differs (the
/// polkit policy must name the same path).
pub const HELPER: &str = match option_env!("PHOSPHOR_NETWORK_HELPER") {
    Some(p) => p,
    None => "/usr/libexec/phosphor-network-helper",
};
const POLICY_NAME: &str = "io.github.the_cate_tech.PhosphorNetwork.policy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    Yes,
    Missing,
    /// A helper from another version of the app.
    OtherVersion,
}

/// Is a helper of this app's own version installed? Needs no root.
pub fn installed() -> Installed {
    match run(HELPER, &["version"]) {
        Ok(v) if v.trim() == env!("CARGO_PKG_VERSION") => Installed::Yes,
        Ok(_) => Installed::OtherVersion,
        // 0.1.x helpers before 0.1.2 refuse to answer without root.
        Err(e) if e.contains("must be started by the app") => Installed::OtherVersion,
        Err(_) => Installed::Missing,
    }
}

/// Run one helper job through polkit. Blocking; call off the UI thread.
pub fn call(args: &[String]) -> Result<String, String> {
    match installed() {
        Installed::Yes => {}
        Installed::Missing => return Err(missing_text()),
        Installed::OtherVersion => return Err(outdated_text()),
    }
    let out = host_command("pkexec")
        .arg(HELPER)
        .args(args)
        .output()
        .map_err(|e| format!("pkexec: {e} (polkit is needed for this step)"))?;
    finish(out)
}

/// A read-only job that must never show a prompt. `None` = not allowed
/// here (for example over SSH), or it failed.
pub fn quiet(job: &str) -> Option<String> {
    let out = host_command("pkexec")
        .args(["--disable-internal-agent", HELPER, job])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn finish(out: std::process::Output) -> Result<String, String> {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    match out.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        Some(126) => Err("Cancelled. Nothing was changed.".into()),
        Some(127) => Err(format!(
            "Permission wasn't given, so nothing was changed. If no password window appeared, \
             your desktop has no polkit agent running.\n\n{err}"
        )),
        _ => Err(err
            .trim_start_matches("phosphor-network-helper: ")
            .to_string()),
    }
}

pub fn missing_text() -> String {
    if bundle_dir().is_some() {
        "The helper that loads firewall rules isn't set up on this system yet.".into()
    } else {
        format!(
            "The helper isn't installed ({HELPER}). Install the app with a package or install.sh."
        )
    }
}

pub fn outdated_text() -> String {
    if bundle_dir().is_some() {
        "The helper on this system is from another version of the app and needs an update.".into()
    } else {
        "The installed helper is from another version of the app. Reinstall the app so both match."
            .into()
    }
}

/// The folder with our own copy of the helper and its polkit policy, when
/// running from an AppImage or Flatpak.
pub fn bundle_dir() -> Option<PathBuf> {
    if sandboxed() {
        return Some(PathBuf::from("/app/libexec/phosphor-network"));
    }
    std::env::var_os("PHOSPHOR_NETWORK_BUNDLE")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
}

/// Runs as root. Copies both files to a private folder first and checks
/// them there against the sums the app computed, so a file swapped in the
/// meantime is refused.
const SETUP: &str = r#"set -eu
umask 022
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
base64 -d > "$t/helper" < "$1"; base64 -d > "$t/policy" < "$2"
echo "$3  $t/helper" | sha256sum -c --quiet -
echo "$4  $t/policy" | sha256sum -c --quiet -
install -Dm755 "$t/helper" "$5"
install -Dm644 "$t/policy" "$6"
if command -v restorecon >/dev/null; then restorecon "$5" "$6" || true; fi
"#;

fn policy_path() -> String {
    format!("/usr/share/polkit-1/actions/{POLICY_NAME}")
}

/// Install (or update) the helper on the real system. Asks for an
/// administrator password through polkit.
pub fn setup() -> Result<(), String> {
    let dir = bundle_dir()
        .ok_or("This copy of the app was installed with its helper; there is nothing to set up.")?;
    let read =
        |n: &str| std::fs::read(dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()));
    let (helper, policy) = (read("phosphor-network-helper")?, read(POLICY_NAME)?);
    let sum = |b: &[u8]| {
        glib::compute_checksum_for_data(glib::ChecksumType::Sha256, b)
            .map(|s| s.to_string())
            .ok_or("couldn't compute a checksum".to_string())
    };
    // An AppImage's mount and Flatpak's /app are invisible to root on the
    // host, so hand the files over through the user's runtime folder.
    let run_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or("XDG_RUNTIME_DIR isn't set")?;
    let drop_dir = if sandboxed() {
        run_dir.join("app").join(crate::ui::APP_ID)
    } else {
        run_dir
    };
    let put = |name: &str, b: &[u8]| -> Result<String, String> {
        let p = drop_dir.join(format!("phosphor-network-{name}.b64"));
        std::fs::write(&p, glib::base64_encode(b).as_str())
            .map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(p.to_string_lossy().into_owned())
    };
    let (h, p) = (put("helper", &helper)?, put("policy", &policy)?);
    let out = host_command("pkexec")
        .args(["/bin/sh", "-c", SETUP, "sh", &h, &p])
        .args([sum(&helper)?, sum(&policy)?])
        .args([HELPER, &policy_path()])
        .output();
    let _ = std::fs::remove_file(&h);
    let _ = std::fs::remove_file(&p);
    finish(out.map_err(|e| format!("pkexec: {e}"))?)?;
    match installed() {
        Installed::Yes => Ok(()),
        _ => Err(format!(
            "The helper was copied to {HELPER} but doesn't run there."
        )),
    }
}

/// Take the helper out again (AppImage/Flatpak only).
pub fn remove() -> Result<(), String> {
    bundle_dir().ok_or("Remove the app with your package manager or install.sh --uninstall.")?;
    let out = host_command("pkexec")
        .args([
            "/bin/sh",
            "-c",
            r#""$1" clear || true; rm -f "$1" "$2""#,
            "sh",
        ])
        .args([HELPER, &policy_path()])
        .output()
        .map_err(|e| format!("pkexec: {e}"))?;
    finish(out).map(|_| ())
}

pub fn apply_args(plan: &Plan) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "apply".into(),
        "--mode".into(),
        plan.mode.id().into(),
        "--hotspot".into(),
        plan.hotspot.clone(),
    ];
    for (flag, v) in [
        ("--vpn", &plan.vpn),
        ("--uplink", &plan.uplink),
        ("--dns", &plan.dns),
    ] {
        if let Some(v) = v {
            a.push(flag.into());
            a.push(v.clone());
        }
    }
    for m in &plan.blocked {
        a.push("--block".into());
        a.push(m.clone());
    }
    if !plan.isolate_host {
        a.push("--no-isolate".into());
    }
    if !plan.block_dot {
        a.push("--allow-dot".into());
    }
    a
}
