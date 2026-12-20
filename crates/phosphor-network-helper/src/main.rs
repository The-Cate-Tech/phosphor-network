// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! phosphor-network-helper: the only part of Phosphor Network that runs
//! as root. The app starts it through polkit (pkexec); each job is its
//! own polkit action (see data/*.policy).
//!
//!   apply  --mode vpn|direct|panic --hotspot IF [--vpn IF] [--uplink IF]
//!          [--dns IPV4] [--block MAC]... [--no-isolate] [--allow-dot]
//!            load the firewall rules for that plan
//!   panic    cut all hotspot traffic now (keeps the current plan to return to)
//!   clear    remove the rules
//!   leases   print "mac ip hostname" for devices on the hotspot
//!
//! What it will and won't do:
//! * It never accepts firewall rules from the caller. It accepts a few
//!   checked values (interface names, MAC addresses, one IPv4 address)
//!   and builds the rules itself with phosphor-netcore.
//! * It only ever touches one nftables table, `inet phosphor_network`.
//! * Every change is written to the system journal.
//! * It runs `nft` and `iw` from fixed system paths with a clean
//!   environment.

use phosphor_netcore::rules::{self, Mode, Plan};
use phosphor_netcore::state::{self, State};
use phosphor_netcore::{devices, validate};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, ExitCode, Stdio};

const SAFE_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

fn journal(msg: &str) {
    // Best effort: a missing logger must not stop a firewall change.
    let _ = Command::new("logger")
        .env_clear()
        .env("PATH", SAFE_PATH)
        .args(["-t", "phosphor-network", "-p", "auth.notice", "--", msg])
        .status();
}

fn nft_load(ruleset: &str) -> Result<(), String> {
    let mut child = Command::new("nft")
        .env_clear()
        .env("PATH", SAFE_PATH)
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("nft: {e}"))?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(ruleset.as_bytes())
        .map_err(|e| format!("nft: {e}"))?;
    let out = child.wait_with_output().map_err(|e| format!("nft: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "nft: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn write_state(s: &State) -> Result<(), String> {
    let dir = std::path::Path::new(state::DIR);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
    let tmp = dir.join("state.json.tmp");
    std::fs::write(&tmp, s.to_json()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644));
    std::fs::rename(&tmp, state::path()).map_err(|e| format!("state file: {e}"))
}

/// Load the rules for `plan`, record them, and disconnect blocked devices.
fn apply(plan: &Plan, before_panic: Option<Mode>) -> Result<(), String> {
    let plan = plan.checked()?;
    let text = rules::ruleset(&plan)?;
    nft_load(&text)?;
    write_state(&State {
        plan: plan.clone(),
        before_panic,
        applied_at: state::now(),
    })?;
    for mac in &plan.blocked {
        // Kick the device off the Wi-Fi network; the rules keep it out.
        let _ = Command::new("iw")
            .env_clear()
            .env("PATH", SAFE_PATH)
            .args(["dev", &plan.hotspot, "station", "del", mac])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    journal(&format!(
        "rules loaded: mode={} hotspot={} vpn={} uplink={} dns={} blocked={} isolate_host={} block_dot={}",
        plan.mode.id(),
        plan.hotspot,
        plan.vpn.as_deref().unwrap_or("-"),
        plan.uplink.as_deref().unwrap_or("-"),
        plan.dns.as_deref().unwrap_or("-"),
        plan.blocked.len(),
        plan.isolate_host,
        plan.block_dot,
    ));
    Ok(())
}

fn parse_apply(args: &[String]) -> Result<Plan, String> {
    let mut plan = Plan {
        mode: Mode::Panic,
        hotspot: String::new(),
        vpn: None,
        uplink: None,
        dns: None,
        blocked: Vec::new(),
        isolate_host: true,
        block_dot: true,
    };
    let mut mode = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| -> Result<String, String> {
            it.next().cloned().ok_or(format!("{name} needs a value"))
        };
        match a.as_str() {
            "--mode" => {
                let v = value("--mode")?;
                mode = Some(Mode::from_id(&v).ok_or(format!("unknown mode {v:?}"))?);
            }
            "--hotspot" => plan.hotspot = value("--hotspot")?,
            "--vpn" => plan.vpn = Some(value("--vpn")?),
            "--uplink" => plan.uplink = Some(value("--uplink")?),
            "--dns" => plan.dns = Some(value("--dns")?),
            "--block" => plan.blocked.push(value("--block")?),
            "--no-isolate" => plan.isolate_host = false,
            "--allow-dot" => plan.block_dot = false,
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    plan.mode = mode.ok_or("--mode is required")?;
    if plan.hotspot.is_empty() {
        return Err("--hotspot is required".into());
    }
    plan.checked()
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("apply") => {
            let plan = parse_apply(&args[1..])?;
            apply(&plan, None)
        }
        Some("panic") => {
            if args.len() != 1 {
                return Err("panic takes no options".into());
            }
            let current = State::read().ok_or(
                "no rules are loaded, so there is no hotspot to cut (stop the hotspot instead)",
            )?;
            if current.plan.mode == Mode::Panic {
                return Ok(());
            }
            let mut plan = current.plan.clone();
            plan.mode = Mode::Panic;
            apply(&plan, Some(current.plan.mode))?;
            journal("PANIC: all hotspot traffic cut");
            Ok(())
        }
        Some("clear") => {
            if args.len() != 1 {
                return Err("clear takes no options".into());
            }
            nft_load(&rules::clear_ruleset())?;
            let _ = std::fs::remove_file(state::path());
            journal("rules removed");
            Ok(())
        }
        Some("leases") => {
            if args.len() != 1 {
                return Err("leases takes no options".into());
            }
            // Only for the hotspot interface recorded in the state file,
            // and only the three plain fields. Nothing else is readable
            // through this action.
            let Some(current) = State::read() else {
                return Ok(());
            };
            validate::iface(&current.plan.hotspot)?;
            let text = std::fs::read_to_string(devices::leases_path(&current.plan.hotspot))
                .unwrap_or_default();
            for (mac, (ip, host)) in devices::parse_leases(&text) {
                println!(
                    "0 {mac} {ip} {} *",
                    host.as_deref().unwrap_or("*").replace(' ', "-")
                );
            }
            Ok(())
        }
        _ => Err(
            "usage: phosphor-network-helper apply|panic|clear|leases (see the top of main.rs)"
                .into(),
        ),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("phosphor-network-helper: this helper must be started by the app through polkit (it needs root)");
        return ExitCode::from(126);
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("phosphor-network-helper: {e}");
            ExitCode::FAILURE
        }
    }
}
