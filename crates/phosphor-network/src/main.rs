// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! phosphor-network — Phosphor Network & Hotspot Manager.
//!
//!   phosphor-network                    open the window
//!   phosphor-network --demo [PAGE]      sample data, changes nothing (PAGE: hotspot, devices, adapters)
//!   phosphor-network --status [--json]  the status light, in words
//!   phosphor-network --adapters [--json] what each Wi-Fi adapter can do as a hotspot
//!   phosphor-network --adapter-report   print the adapter report (no MACs, no serials)
//!   phosphor-network --devices [--json] devices on the hotspot right now
//!   phosphor-network --rules MODE HOTSPOT [VPN] [WIRED] [DNS]
//!                                       print the firewall rules for a plan
//!                                       (MODE: vpn, direct or panic); loads nothing
//!   phosphor-network --selftest         check the rule builder and the built-in adapter list
//!   phosphor-network --setup-helper     AppImage/Flatpak only: install the root helper (asks for a password)
//!   phosphor-network --remove-helper    AppImage/Flatpak only: take it out again
//!   phosphor-network --version
//!
//! Nothing here needs root, and nothing here opens a network connection.

mod helper;
mod nm;
mod settings;
mod snapshot;
mod theme;
mod ui;

use gtk::prelude::*;
use phosphor_netcore::adapters;
use phosphor_netcore::quirks::Quirks;
use phosphor_netcore::rules::{self, Mode, Plan};
use std::process::ExitCode;

/// The name, version and maker, shown at the bottom of the window.
pub const BYLINE: &str = concat!(
    "Phosphor Network ",
    env!("CARGO_PKG_VERSION"),
    "  ·  By Dennis Godowsky, a.k.a. Cate-Tech"
);

fn help() -> String {
    include_str!("main.rs")
        .lines()
        .skip(2)
        .take(17)
        .map(|l| l.trim_start_matches("//!").trim_start_matches(' '))
        .collect::<Vec<_>>()
        .join("\n")
}

fn selftest() -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let q = Quirks::parse(phosphor_netcore::quirks::BUILTIN)?;
    if q.is_empty() {
        return Err("the built-in adapter list is empty".into());
    }
    done.push(format!("built-in adapter list: {} entries", q.len()));

    let plan = Plan {
        mode: Mode::VpnRequired,
        hotspot: "wlan0".into(),
        vpn: Some("wg0".into()),
        uplink: Some("eno1".into()),
        dns: Some("10.2.0.1".into()),
        blocked: vec![],
        isolate_host: true,
        block_dot: true,
    };
    let r = rules::ruleset(&plan)?;
    if r.lines()
        .any(|l| l.contains("accept") && l.contains("eno1"))
    {
        return Err("VPN mode opened the wired path".into());
    }
    if !r.contains("kill switch") || !r.contains("meta nfproto ipv6 drop") {
        return Err("VPN mode is missing the kill switch or the IPv6 block".into());
    }
    done.push(
        "VPN required: only the VPN path is open; IPv6 closed; DNS through the tunnel".into(),
    );
    let mut bad = plan.clone();
    bad.hotspot = "wlan0\"; accept".into();
    if rules::ruleset(&bad).is_ok() {
        return Err("a hostile interface name was accepted".into());
    }
    done.push("hostile input is refused".into());
    let mut p = plan.clone();
    p.mode = Mode::Panic;
    if rules::ruleset(&p)?.contains("masquerade") {
        return Err("panic mode still forwards".into());
    }
    done.push("panic: nothing forwards".into());
    let pass = phosphor_netcore::hotspot::random_passphrase()?;
    phosphor_netcore::validate::passphrase(&pass)?;
    done.push("random password generator works".into());
    Ok(done)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a != "--demo") {
        // Command-line use: end quietly when the reader goes away
        // (phosphor-network --status | head -1).
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    }
    let json = args.iter().any(|a| a == "--json");
    let fail = |m: String| {
        eprintln!("phosphor-network: {m}");
        ExitCode::FAILURE
    };
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("{BYLINE}");
            ExitCode::SUCCESS
        }
        Some("--help") | Some("-h") => {
            println!("{}", help());
            ExitCode::SUCCESS
        }
        Some("--selftest") => match selftest() {
            Ok(lines) => {
                for l in lines {
                    println!("ok  {l}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => fail(format!("selftest failed: {e}")),
        },
        Some(a @ ("--setup-helper" | "--remove-helper")) => {
            let done = if a == "--setup-helper" {
                helper::setup()
            } else {
                helper::remove()
            };
            match done {
                Ok(()) => {
                    println!("Done.");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        Some("--rules") => {
            let get = |i: usize| args.get(i).filter(|s| !s.is_empty() && *s != "-").cloned();
            let Some(mode) = get(1).and_then(|m| Mode::from_id(&m)) else {
                return fail("--rules needs a mode: vpn, direct or panic".into());
            };
            let Some(hotspot) = get(2) else {
                return fail("--rules needs the hotspot interface name".into());
            };
            let plan = Plan {
                mode,
                hotspot,
                vpn: get(3),
                uplink: get(4),
                dns: get(5),
                blocked: vec![],
                isolate_host: true,
                block_dot: true,
            };
            match rules::ruleset(&plan) {
                Ok(r) => {
                    print!("{r}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        Some("--status") => {
            let s = snapshot::gather(&[], true);
            if json {
                println!("{}", serde_json::to_string_pretty(&s.status).unwrap());
            } else {
                println!("{}\n{}", s.status.title(), s.status.explanation());
            }
            ExitCode::SUCCESS
        }
        Some("--devices") => {
            let s = snapshot::gather(&settings::Settings::load().blocked, false);
            if json {
                println!("{}", serde_json::to_string_pretty(&s.devices).unwrap());
            } else if s.devices.is_empty() {
                println!(
                    "No devices (hotspot {}).",
                    if s.hotspot_iface.is_some() {
                        "on"
                    } else {
                        "off"
                    }
                );
            } else {
                for d in s.devices {
                    println!(
                        "{:<24} {:<15} {}  down {}  up {}{}",
                        d.display_name(),
                        d.ip.clone().unwrap_or_default(),
                        d.mac,
                        phosphor_netcore::devices::human_bytes(d.tx_bytes),
                        phosphor_netcore::devices::human_bytes(d.rx_bytes),
                        if d.blocked { "  BLOCKED" } else { "" }
                    );
                }
            }
            ExitCode::SUCCESS
        }
        Some("--adapters") | Some("--adapter-report") => {
            let (quirks, problems) = Quirks::load(&snapshot::quirk_files());
            for p in problems {
                eprintln!("phosphor-network: {p}");
            }
            let list = match adapters::detect(&quirks) {
                Ok(l) => l,
                Err(e) => return fail(e),
            };
            if args[0] == "--adapter-report" {
                let raw = phosphor_netcore::run("iw", &["phy"]).unwrap_or_default();
                println!("{}", adapters::report(&list, &raw));
            } else if json {
                println!("{}", serde_json::to_string_pretty(&list).unwrap());
            } else if list.is_empty() {
                println!("No Wi-Fi adapter found.");
            } else {
                for a in list {
                    println!(
                        "{} ({}, {}, {})\n  {}\n  {}{}",
                        a.iface().unwrap_or(&a.phy.name),
                        if a.hw.driver.is_empty() {
                            "unknown driver"
                        } else {
                            &a.hw.driver
                        },
                        a.phy.generation(),
                        if a.hw.id.is_empty() {
                            "no id"
                        } else {
                            &a.hw.id
                        },
                        a.summary(),
                        a.tier.label(),
                        if a.note.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", a.note)
                        },
                    );
                    for w in &a.warnings {
                        println!("  ! {w}");
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Some(other) if other != "--demo" => fail(format!("unknown option {other} (try --help)")),
        demo => {
            let demo = demo.is_some();
            let page = demo.then(|| args.get(1).cloned()).flatten();
            let app = adw::Application::builder()
                .application_id(ui::APP_ID)
                .build();
            app.connect_activate(move |app| {
                if let Some(w) = app.active_window() {
                    w.present();
                } else {
                    ui::build(app, demo, page.clone());
                }
            });
            // GTK must not see our own options.
            let code = app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
            if code == gtk::glib::ExitCode::SUCCESS {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
