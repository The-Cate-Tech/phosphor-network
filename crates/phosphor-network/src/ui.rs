// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The window: Hotspot, Devices, Adapters.
//!
//! The GUI never runs as root. Reading is unprivileged; every change to
//! the firewall goes through the helper via polkit.

use crate::helper::{self, Installed};
use crate::settings::Settings;
use crate::snapshot::{self, Snapshot};
use crate::theme::{Look, Themer};
use adw::prelude::*;
use gtk::{gio, glib};
use phosphor_netcore::adapters::{self, Adapter};
use phosphor_netcore::devices::{self, Device};
use phosphor_netcore::hotspot::{self, Band, Config, Security};
use phosphor_netcore::ifaces;
use phosphor_netcore::quirks::Tier;
use phosphor_netcore::rules::{self, Mode, Plan};
use phosphor_netcore::status::Status;
use phosphor_netcore::validate;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const APP_ID: &str = "io.github.the_cate_tech.PhosphorNetwork";

pub struct Ui {
    win: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    status_box: gtk::Box,
    status_title: gtk::Label,
    status_text: gtk::Label,
    radio: adw::ComboRow,
    ssid: adw::EntryRow,
    pass: adw::PasswordEntryRow,
    band: adw::ComboRow,
    security: adw::ComboRow,
    mode: adw::ComboRow,
    vpn: adw::ComboRow,
    dns: adw::EntryRow,
    uplink: adw::ComboRow,
    isolate: adw::SwitchRow,
    dot: adw::SwitchRow,
    form: Vec<gtk::Widget>,
    start: gtk::Button,
    panic: gtk::Button,
    dev_group: adw::PreferencesGroup,
    dev_rows: RefCell<Vec<DevRow>>,
    adapters_page: adw::PreferencesPage,
    adapter_groups: RefCell<Vec<adw::PreferencesGroup>>,
    snap: RefCell<Option<Snapshot>>,
    settings: RefCell<Settings>,
    radios: RefCell<Vec<String>>,
    vpns: RefCell<Vec<String>>,
    uplinks: RefCell<Vec<String>>,
    busy: Cell<bool>,
    refreshing: Cell<bool>,
    filling: Cell<bool>,
    demo: bool,
    /// What the person picked by hand in this run. Automatic choices
    /// never count, so a better automatic choice can still replace them.
    pick_radio: RefCell<Option<String>>,
    pick_vpn: RefCell<Option<String>>,
    pick_uplink: RefCell<Option<String>>,
    themer: Themer,
}

/// One line in the device list. Kept and updated in place, so a click is
/// never lost to a refresh.
struct DevRow {
    key: (String, String, bool),
    row: adw::ActionRow,
}

fn combo(title: &str, subtitle: &str) -> adw::ComboRow {
    adw::ComboRow::builder()
        .title(title)
        .subtitle(subtitle)
        .model(&gtk::StringList::new(&[]))
        .build()
}

fn set_items(row: &adw::ComboRow, labels: &[String], select: Option<usize>) {
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    row.set_model(Some(&gtk::StringList::new(&refs)));
    row.set_selected(select.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
}

fn esc(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

fn badge(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("pn-badge");
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l.set_valign(gtk::Align::Center);
    l
}

pub fn build(app: &adw::Application, demo: bool, page: Option<String>) {
    let settings = Settings::load();
    let themer = Themer::install();
    themer.apply(Look::from_id(&settings.look));

    // ---- status card -------------------------------------------------
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("pn-dot");
    dot.set_valign(gtk::Align::Center);
    let status_title = gtk::Label::new(Some("Off"));
    status_title.add_css_class("pn-title");
    status_title.set_xalign(0.0);
    let status_text = gtk::Label::new(None);
    status_text.set_wrap(true);
    status_text.set_xalign(0.0);
    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    text_col.append(&status_title);
    text_col.append(&status_text);
    text_col.set_hexpand(true);
    let status_box = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    status_box.add_css_class("pn-status");
    status_box.add_css_class("pn-off");
    status_box.append(&dot);
    status_box.append(&text_col);

    let start = gtk::Button::with_label("Start hotspot");
    start.add_css_class("pill");
    start.add_css_class("suggested-action");
    let panic = gtk::Button::with_label("Panic: cut everything");
    panic.add_css_class("pill");
    panic.add_css_class("destructive-action");
    panic.set_tooltip_text(Some(
        "Cuts all hotspot traffic at once. Devices stay connected to the Wi-Fi network and get nothing.",
    ));
    panic.set_visible(false);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::Center);
    buttons.set_margin_top(14);
    buttons.append(&start);
    buttons.append(&panic);

    let top = adw::PreferencesGroup::new();
    top.add(&status_box);
    top.add(&buttons);

    // ---- hotspot form ------------------------------------------------
    let radio = combo("Wi-Fi adapter", "The radio that hosts the hotspot");
    let ssid = adw::EntryRow::builder()
        .title("Network name")
        .text(&settings.ssid)
        .build();
    let pass = adw::PasswordEntryRow::builder().title("Password").build();
    let band = combo("Band", "");
    let security = combo(
        "Security",
        "WPA3 is stronger, but some older devices can't join",
    );
    set_items(
        &security,
        &[
            Security::Wpa2.label().to_string(),
            Security::Wpa3.label().to_string(),
        ],
        Some(if settings.security == Security::Wpa3 {
            1
        } else {
            0
        }),
    );
    let g_hotspot = adw::PreferencesGroup::builder().title("Hotspot").build();
    g_hotspot.add(&radio);
    g_hotspot.add(&ssid);
    g_hotspot.add(&pass);
    g_hotspot.add(&band);
    g_hotspot.add(&security);

    let mode = combo("Mode", "");
    set_items(
        &mode,
        &["VPN required".to_string(), "Direct".to_string()],
        Some(0),
    );
    let vpn = combo(
        "VPN interface",
        "Hotspot traffic may only leave through this",
    );
    let dns = adw::EntryRow::builder()
        .title("DNS server for hotspot devices (found automatically if left empty)")
        .text(&settings.dns)
        .build();
    let uplink = combo(
        "Wired connection",
        "Your Ethernet connection to the internet",
    );
    let isolate = adw::SwitchRow::builder()
        .title("Keep hotspot devices away from this PC")
        .subtitle("They can't reach SSH, file shares or media servers running here")
        .active(settings.isolate_host)
        .build();
    let dot_row = adw::SwitchRow::builder()
        .title("Refuse encrypted DNS on port 853")
        .subtitle("Devices fall back to normal DNS, which is sent to the server above")
        .active(settings.block_dot)
        .build();
    let g_protect = adw::PreferencesGroup::builder().title("Protection").build();
    g_protect.add(&mode);
    g_protect.add(&vpn);
    g_protect.add(&dns);
    g_protect.add(&uplink);
    g_protect.add(&isolate);
    g_protect.add(&dot_row);

    let page_hotspot = adw::PreferencesPage::new();
    page_hotspot.add(&top);
    page_hotspot.add(&g_hotspot);
    page_hotspot.add(&g_protect);

    // ---- devices -----------------------------------------------------
    let dev_group = adw::PreferencesGroup::builder()
        .title("Connected devices")
        .description("Names, addresses and data used. Nothing here looks inside the traffic.")
        .build();
    let page_devices = adw::PreferencesPage::new();
    page_devices.add(&dev_group);

    // ---- adapters ----------------------------------------------------
    let adapters_page = adw::PreferencesPage::new();
    let g_report = adw::PreferencesGroup::builder()
        .title("Wi-Fi adapters")
        .description(
            "Every radio is asked what it supports; there is no list of approved cards. \
             An adapter report helps add your card to the known list. It contains no MAC \
             addresses, serial numbers or network names, and it is only saved where you choose.",
        )
        .build();
    let report_btn = gtk::Button::with_label("Save adapter report…");
    report_btn.set_valign(gtk::Align::Center);
    g_report.set_header_suffix(Some(&report_btn));
    adapters_page.add(&g_report);

    // ---- window ------------------------------------------------------
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &page_hotspot,
        Some("hotspot"),
        "Hotspot",
        "network-wireless-hotspot-symbolic",
    );
    stack.add_titled_with_icon(
        &page_devices,
        Some("devices"),
        "Devices",
        "computer-symbolic",
    );
    stack.add_titled_with_icon(
        &adapters_page,
        Some("adapters"),
        "Adapters",
        "network-wireless-symbolic",
    );
    if let Some(p) = &page {
        stack.set_visible_child_name(p);
    }
    let switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&switcher));
    let menu = gio::Menu::new();
    menu.append(Some("Show the firewall rules"), Some("win.rules"));
    menu.append(
        Some("Switch look (Phosphor Modern / System)"),
        Some("win.look"),
    );
    menu.append(Some("About Phosphor Network"), Some("win.about"));
    let menu_btn = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .build();
    header.pack_end(&menu_btn);

    let byline = gtk::Label::new(Some(crate::BYLINE));
    byline.add_css_class("pn-byline");
    byline.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let banner = adw::Banner::new("");
    banner.set_use_markup(false);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stack));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.add_top_bar(&banner);
    view.set_content(Some(&toasts));
    view.add_bottom_bar(&byline);

    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("Phosphor Network")
        .default_width(760)
        .default_height(880)
        .content(&view)
        .build();
    win.set_icon_name(Some(APP_ID));

    let form: Vec<gtk::Widget> = vec![
        radio.clone().upcast(),
        ssid.clone().upcast(),
        pass.clone().upcast(),
        band.clone().upcast(),
        security.clone().upcast(),
        mode.clone().upcast(),
        vpn.clone().upcast(),
        dns.clone().upcast(),
        uplink.clone().upcast(),
        isolate.clone().upcast(),
        dot_row.clone().upcast(),
    ];

    let ui = Rc::new(Ui {
        win: win.clone(),
        toasts,
        banner,
        status_box,
        status_title,
        status_text,
        radio,
        ssid,
        pass,
        band,
        security,
        mode,
        vpn,
        dns,
        uplink,
        isolate,
        dot: dot_row,
        form,
        start,
        panic,
        dev_group,
        dev_rows: RefCell::new(Vec::new()),
        adapters_page,
        adapter_groups: RefCell::new(Vec::new()),
        snap: RefCell::new(None),
        settings: RefCell::new(settings),
        radios: RefCell::new(Vec::new()),
        vpns: RefCell::new(Vec::new()),
        uplinks: RefCell::new(Vec::new()),
        busy: Cell::new(false),
        refreshing: Cell::new(false),
        filling: Cell::new(false),
        demo,
        pick_radio: RefCell::new(None),
        pick_vpn: RefCell::new(None),
        pick_uplink: RefCell::new(None),
        themer,
    });

    // The saved password (kept by NetworkManager), or a fresh random one.
    // Off the UI thread: some distros ask for permission here.
    if demo {
        ui.pass.set_text("k7fm-x2pd-9hqa-tw4c");
    } else {
        glib::spawn_future_local(glib::clone!(
            #[strong]
            ui,
            async move {
                let p = gio::spawn_blocking(|| {
                    hotspot::exists()
                        .then(hotspot::saved_passphrase)
                        .flatten()
                        .or_else(|| hotspot::random_passphrase().ok())
                })
                .await;
                if ui.pass.text().is_empty() {
                    ui.pass.set_text(&p.ok().flatten().unwrap_or_default());
                }
            }
        ));
    }

    // ---- signals -----------------------------------------------------
    ui.start.connect_clicked(glib::clone!(
        #[strong]
        ui,
        move |_| ui.start_or_stop()
    ));
    ui.panic.connect_clicked(glib::clone!(
        #[strong]
        ui,
        move |_| ui.panic_or_restore()
    ));
    ui.mode.connect_selected_notify(glib::clone!(
        #[strong]
        ui,
        move |row| {
            if ui.filling.get() {
                return;
            }
            if row.selected() == 1 {
                ui.confirm_direct();
            }
            ui.update_form_visibility();
        }
    ));
    ui.radio.connect_selected_notify(glib::clone!(
        #[strong]
        ui,
        move |row| {
            if !ui.filling.get() {
                *ui.pick_radio.borrow_mut() = Ui::selected(row, &ui.radios);
                ui.fill_bands();
            }
        }
    ));
    ui.vpn.connect_selected_notify(glib::clone!(
        #[strong]
        ui,
        move |row| {
            if !ui.filling.get() {
                *ui.pick_vpn.borrow_mut() = Ui::selected(row, &ui.vpns);
            }
        }
    ));
    ui.uplink.connect_selected_notify(glib::clone!(
        #[strong]
        ui,
        move |row| {
            if !ui.filling.get() {
                *ui.pick_uplink.borrow_mut() = Ui::selected(row, &ui.uplinks);
            }
        }
    ));
    ui.banner.connect_button_clicked(glib::clone!(
        #[strong]
        ui,
        move |_| ui.job(
            || helper::setup().inspect(|_| snapshot::forget_slow_facts()),
            "The helper is set up."
        )
    ));
    report_btn.connect_clicked(glib::clone!(
        #[strong]
        ui,
        move |_| ui.save_report()
    ));

    let act = gio::SimpleAction::new("rules", None);
    act.connect_activate(glib::clone!(
        #[strong]
        ui,
        move |_, _| ui.show_rules()
    ));
    win.add_action(&act);
    let act = gio::SimpleAction::new("look", None);
    act.connect_activate(glib::clone!(
        #[strong]
        ui,
        move |_, _| {
            let mut s = ui.settings.borrow_mut();
            let next = if Look::from_id(&s.look) == Look::PhosphorModern {
                Look::System
            } else {
                Look::PhosphorModern
            };
            s.look = next.id().into();
            s.save();
            ui.themer.apply(next);
        }
    ));
    win.add_action(&act);
    let act = gio::SimpleAction::new("about", None);
    act.connect_activate(glib::clone!(
        #[strong]
        ui,
        move |_, _| {
            adw::AboutDialog::builder()
                .application_name("Phosphor Network")
                .application_icon(APP_ID)
                .version(env!("CARGO_PKG_VERSION"))
                .developer_name("Dennis Godowsky, a.k.a. Cate-Tech")
                .copyright("© 2026 Dennis Walter Godowsky")
                .license_type(gtk::License::Gpl30)
                .website("https://github.com/The-Cate-Tech/phosphor-network")
                .issue_url("https://github.com/The-Cate-Tech/phosphor-network/issues")
                .comments(
                    "Share your wired connection as a Wi-Fi hotspot that can only leave \
                     through your VPN. No telemetry. This app makes no network connections \
                     of its own.",
                )
                .build()
                .present(Some(&ui.win));
        }
    ));
    win.add_action(&act);

    ui.refresh();
    glib::timeout_add_seconds_local(
        3,
        glib::clone!(
            #[strong]
            ui,
            move || {
                ui.refresh();
                glib::ControlFlow::Continue
            }
        ),
    );
    win.present();
}

impl Ui {
    fn toast(&self, msg: &str) {
        let t = adw::Toast::new(msg);
        t.set_use_markup(false);
        self.toasts.add_toast(t);
    }

    /// Something went wrong: a dialog that stays until it's read. (A toast
    /// cuts long text to one line and is gone in five seconds.)
    fn problem(&self, msg: &str) {
        if msg.starts_with("Cancelled") {
            return self.toast(msg);
        }
        let d = adw::AlertDialog::new(Some("That didn't work"), Some(msg));
        d.add_responses(&[("close", "Close")]);
        d.present(Some(&self.win));
    }

    fn selected(row: &adw::ComboRow, names: &RefCell<Vec<String>>) -> Option<String> {
        names.borrow().get(row.selected() as usize).cloned()
    }

    // ---- refresh -----------------------------------------------------

    fn refresh(self: &Rc<Self>) {
        if self.demo {
            if self.snap.borrow().is_none() {
                self.apply(snapshot::demo());
            }
            return;
        }
        if self.refreshing.replace(true) {
            return;
        }
        let blocked = self.settings.borrow().blocked.clone();
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || snapshot::gather(&blocked, true)).await;
            ui.refreshing.set(false);
            if let Ok(snap) = result {
                ui.apply(snap);
            }
        });
    }

    fn apply(self: &Rc<Self>, snap: Snapshot) {
        let prev = self.snap.replace(Some(snap.clone()));
        let first = prev.is_none();

        // Status card.
        for c in [
            "pn-off",
            "pn-protected",
            "pn-blocked",
            "pn-direct",
            "pn-danger",
        ] {
            self.status_box.remove_css_class(c);
        }
        self.status_box.add_css_class(snap.status.class());
        self.status_title.set_text(snap.status.title());
        self.status_text.set_text(&snap.status.explanation());

        // Banner: what stops the app from working at all.
        let can_setup = helper::bundle_dir().is_some();
        let mut button = None;
        let problem = if !snap.nm_running {
            Some("NetworkManager isn't running. The hotspot needs it.".to_string())
        } else if let Some(e) = &snap.adapter_error {
            Some(e.clone())
        } else if let Some(e) = snap.wifi_blocker {
            Some(e.to_string())
        } else if !snap.has_dnsmasq {
            Some("dnsmasq isn't installed. NetworkManager needs it to give hotspot devices an address.".into())
        } else if snap.helper != Installed::Yes {
            button = can_setup.then_some("Set Up…");
            Some(if snap.helper == Installed::Missing {
                helper::missing_text()
            } else {
                helper::outdated_text()
            })
        } else {
            None
        };
        self.banner.set_title(problem.as_deref().unwrap_or(""));
        self.banner.set_button_label(button);
        self.banner.set_revealed(problem.is_some() && !self.demo);

        // Lists that feed the combo rows.
        if first
            || prev
                .as_ref()
                .map(|p| p.adapters != snap.adapters || p.ifaces != snap.ifaces)
                .unwrap_or(true)
        {
            self.fill_choices(&snap);
            self.rebuild_adapters(&snap.adapters);
        }
        if first
            || prev
                .as_ref()
                .map(|p| {
                    p.devices != snap.devices
                        || p.hotspot_iface.is_some() != snap.hotspot_iface.is_some()
                })
                .unwrap_or(true)
        {
            self.rebuild_devices(&snap.devices, snap.hotspot_iface.is_some());
        }

        // Buttons and form.
        let running = snap.hotspot_iface.is_some();
        let was_running = prev.as_ref().is_some_and(|p| p.hotspot_iface.is_some());
        self.sync_mode(&snap, running, was_running);
        let busy = self.busy.get();
        self.start.set_label(if running {
            "Stop hotspot"
        } else {
            "Start hotspot"
        });
        if running {
            self.start.remove_css_class("suggested-action");
        } else {
            self.start.add_css_class("suggested-action");
        }
        let can_start = running || !self.radios.borrow().is_empty();
        self.start.set_sensitive(!busy && can_start);
        self.start.set_tooltip_text(if can_start {
            None
        } else {
            Some("No Wi-Fi adapter here can host a hotspot. See the Adapters page.")
        });
        let in_panic = snap.status == Status::Panic;
        let leftover = matches!(snap.status, Status::Leftover(_));
        self.panic
            .set_visible((running && snap.state.is_some()) || (leftover && !busy));
        self.panic.set_sensitive(!busy);
        self.panic.set_label(if leftover {
            "Remove leftover rules"
        } else if in_panic {
            "Restore traffic"
        } else {
            "Panic: cut everything"
        });
        if in_panic || leftover {
            self.panic.remove_css_class("destructive-action");
        } else {
            self.panic.add_css_class("destructive-action");
        }
        for w in &self.form {
            w.set_sensitive(!running && !busy);
        }
        self.update_form_visibility();
    }

    /// While the hotspot runs, the form shows the mode that is really
    /// loaded. Once it stops, the form goes back to VPN required: Direct
    /// takes a deliberate click every time.
    fn sync_mode(&self, snap: &Snapshot, running: bool, was_running: bool) {
        let want = match &snap.state {
            Some(s) if running => {
                let m = match s.plan.mode {
                    Mode::Panic => s.before_panic.unwrap_or(Mode::VpnRequired),
                    m => m,
                };
                u32::from(m == Mode::Direct)
            }
            _ if was_running && !running => 0,
            _ => return,
        };
        self.filling.set(true);
        self.mode.set_selected(want);
        self.filling.set(false);
    }

    /// The first of these wishes that is really available.
    fn choose(names: &[String], wishes: &[Option<String>]) -> Option<usize> {
        wishes
            .iter()
            .flatten()
            .find_map(|w| names.iter().position(|n| n == w))
    }

    fn fill_choices(self: &Rc<Self>, snap: &Snapshot) {
        self.filling.set(true);
        let s = self.settings.borrow().clone();

        let hosts: Vec<&Adapter> = snap.adapters.iter().filter(|a| a.can_host()).collect();
        let names: Vec<String> = hosts
            .iter()
            .map(|a| a.iface().unwrap().to_string())
            .collect();
        let labels: Vec<String> = hosts
            .iter()
            .map(|a| {
                format!(
                    "{} — {} ({})",
                    a.iface().unwrap(),
                    a.hw.driver,
                    a.phy.generation()
                )
            })
            .collect();
        let pick = self.pick_radio.borrow().clone();
        let sel = Self::choose(&names, &[pick, Some(s.radio.clone())])
            .or((!names.is_empty()).then_some(0));
        *self.radios.borrow_mut() = names;
        set_items(&self.radio, &labels, sel);

        let vpns: Vec<&ifaces::Iface> = snap.ifaces.iter().filter(|i| i.is_vpn()).collect();
        let names: Vec<String> = vpns.iter().map(|i| i.name.clone()).collect();
        let labels: Vec<String> = vpns
            .iter()
            .map(|i| {
                let kind = if i.is_tailscale() {
                    "Tailscale: a mesh, not a privacy VPN"
                } else if i.kind == ifaces::Kind::WireGuard {
                    "WireGuard"
                } else {
                    "VPN tunnel"
                };
                format!(
                    "{} — {}{}",
                    i.name,
                    kind,
                    if i.is_up() { "" } else { ", down" }
                )
            })
            .collect();
        let pick = self.pick_vpn.borrow().clone();
        let guess = ifaces::guess_vpn(&snap.ifaces, snap.internet_dev.as_deref());
        // No match means no selection: Tailscale is never chosen for you.
        let sel = Self::choose(&names, &[pick, Some(s.vpn.clone()), guess]);
        *self.vpns.borrow_mut() = names;
        set_items(&self.vpn, &labels, sel);
        self.vpn.set_subtitle(if sel.is_none() {
            "No VPN found. Connect your VPN and it appears here."
        } else {
            "Hotspot traffic may only leave through this"
        });

        let names: Vec<String> = snap
            .ifaces
            .iter()
            .filter(|i| i.kind == ifaces::Kind::Ethernet)
            .map(|i| i.name.clone())
            .collect();
        let pick = self.pick_uplink.borrow().clone();
        let guess = if self.demo {
            None
        } else {
            ifaces::guess_uplink(&snap.ifaces)
        };
        let sel = Self::choose(&names, &[pick, Some(s.uplink.clone()), guess])
            .or((!names.is_empty()).then_some(0));
        set_items(&self.uplink, &names, sel);
        *self.uplinks.borrow_mut() = names;

        self.filling.set(false);
        self.fill_bands();
    }

    /// Offer only the bands the selected radio may host on.
    fn fill_bands(&self) {
        let snap = self.snap.borrow();
        let Some(snap) = snap.as_ref() else { return };
        let iface = Self::selected(&self.radio, &self.radios);
        let adapter = snap
            .adapters
            .iter()
            .find(|a| a.iface().map(str::to_string) == iface);
        let mut labels = vec![Band::Ghz24.label().to_string()];
        let has5 = adapter
            .map(|a| a.ap_bands.iter().any(|b| b == "5"))
            .unwrap_or(false);
        if has5 {
            labels.push(Band::Ghz5.label().to_string());
        }
        // Keep what's selected now; the saved choice only counts at first.
        let wanted = if self.band.model().is_none_or(|m| m.n_items() == 0) {
            self.settings.borrow().band == Band::Ghz5
        } else {
            self.band.selected() == 1
        };
        let want5 = wanted && has5;
        let in_use = snap.hotspot_iface.is_none()
            && iface
                .as_ref()
                .is_some_and(|n| snap.ifaces.iter().any(|i| i.name == *n && i.is_up()));
        self.radio.set_subtitle(if in_use {
            "In use: starting the hotspot takes this PC off its Wi-Fi network"
        } else {
            "The radio that hosts the hotspot"
        });
        self.filling.set(true);
        set_items(&self.band, &labels, Some(if want5 { 1 } else { 0 }));
        self.filling.set(false);
        self.band.set_subtitle(if has5 {
            "2.4 GHz reaches further, 5 GHz is faster"
        } else {
            "Only 2.4 GHz here (see the Adapters page)"
        });
    }

    fn update_form_visibility(&self) {
        let direct = self.mode.selected() == 1;
        self.vpn.set_visible(!direct);
        self.dns.set_visible(!direct);
        self.mode.set_subtitle(if direct {
            "Not protected: your VPN is not involved"
        } else {
            "If the VPN drops, devices lose internet"
        });
    }

    // ---- devices and adapters lists ------------------------------------

    fn device_line(d: &Device) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ip) = &d.ip {
            parts.push(ip.clone());
        }
        if d.hostname.is_some() {
            parts.push(d.mac.clone());
        }
        if d.connected_secs.is_some() || d.rx_bytes + d.tx_bytes > 0 {
            parts.push(format!(
                "↓ {}  ↑ {}",
                devices::human_bytes(d.tx_bytes),
                devices::human_bytes(d.rx_bytes)
            ));
        }
        if let Some(s) = d.connected_secs {
            parts.push(devices::human_duration(s));
        }
        parts.join("  ·  ")
    }

    fn rebuild_devices(self: &Rc<Self>, devs: &[Device], running: bool) {
        let key = |d: &Device| (d.mac.clone(), d.display_name(), d.blocked);
        // Same devices as before: only update the numbers, in place.
        {
            let rows = self.dev_rows.borrow();
            if !devs.is_empty()
                && rows.len() == devs.len()
                && rows.iter().zip(devs).all(|(r, d)| r.key == key(d))
            {
                for (r, d) in rows.iter().zip(devs) {
                    r.row.set_subtitle(&esc(&Self::device_line(d)));
                }
                return;
            }
        }
        for r in self.dev_rows.borrow_mut().drain(..) {
            self.dev_group.remove(&r.row);
        }
        let mut rows = Vec::new();
        if devs.is_empty() {
            let row = adw::ActionRow::builder()
                .title(if running {
                    "No devices connected"
                } else {
                    "The hotspot is off"
                })
                .build();
            row.add_css_class("pn-dim");
            self.dev_group.add(&row);
            rows.push(DevRow {
                key: Default::default(),
                row,
            });
        }
        for d in devs {
            // Names come from the devices themselves: always escaped.
            let row = adw::ActionRow::builder()
                .title(esc(&d.display_name()))
                .subtitle(esc(&Self::device_line(d)))
                .build();
            row.add_css_class("pn-readout");
            if d.blocked {
                row.add_suffix(&badge("Blocked", "pn-blockedbadge"));
            }
            let btn = gtk::Button::with_label(if d.blocked { "Unblock" } else { "Block" });
            btn.set_valign(gtk::Align::Center);
            btn.add_css_class("flat");
            let mac = d.mac.clone();
            let block = !d.blocked;
            btn.connect_clicked(glib::clone!(
                #[strong(rename_to = ui)]
                self,
                move |_| ui.set_blocked(&mac, block)
            ));
            row.add_suffix(&btn);
            self.dev_group.add(&row);
            rows.push(DevRow { key: key(d), row });
        }
        *self.dev_rows.borrow_mut() = rows;
    }

    fn rebuild_adapters(&self, list: &[Adapter]) {
        for g in self.adapter_groups.borrow_mut().drain(..) {
            self.adapters_page.remove(&g);
        }
        let mut groups = Vec::new();
        if list.is_empty() {
            let g = adw::PreferencesGroup::new();
            g.add(&adw::ActionRow::builder()
                .title("No Wi-Fi adapter found")
                .subtitle("Plug one in or check that its driver is loaded. This page updates by itself.")
                .build());
            self.adapters_page.add(&g);
            groups.push(g);
        }
        for a in list {
            let name = a.iface().unwrap_or(&a.phy.name);
            let g = adw::PreferencesGroup::builder()
                .title(esc(&format!(
                    "{name} — {}",
                    if a.hw.driver.is_empty() {
                        "unknown driver"
                    } else {
                        &a.hw.driver
                    }
                )))
                .build();
            let (tier_class, tier_text) = match a.tier {
                Tier::Verified => ("pn-verified", a.tier.label()),
                Tier::Reported => ("pn-reported", a.tier.label()),
                Tier::Problem => ("pn-problem", a.tier.label()),
                Tier::DetectedOnly => ("", a.tier.label()),
            };
            let head = adw::ActionRow::builder()
                .title(esc(&a.summary()))
                .subtitle(esc(&a.note))
                .build();
            head.add_suffix(&badge(tier_text, tier_class));
            g.add(&head);
            let fact = |title: &str, value: String| {
                let r = adw::ActionRow::builder().title(title).build();
                let l = gtk::Label::new(Some(&value));
                l.add_css_class("pn-readout");
                l.add_css_class("pn-dim");
                r.add_suffix(&l);
                g.add(&r);
            };
            fact("Generation", a.phy.generation().to_string());
            fact(
                "Channels a hotspot may start on",
                format!(
                    "2.4 GHz: {}   5 GHz: {}   6 GHz: {}",
                    a.phy.ap_channels("2.4"),
                    a.phy.ap_channels("5"),
                    a.phy.ap_channels("6")
                ),
            );
            fact(
                "Host a hotspot and stay on Wi-Fi at once",
                match a.phy.ap_plus_client() {
                    Some(1) => "Yes, on the same channel".into(),
                    Some(n) => format!("Yes, on {n} channels"),
                    None => "No".into(),
                },
            );
            if !a.hw.id.is_empty() {
                fact("Device ID", a.hw.id.clone());
            }
            for w in &a.warnings {
                let r = adw::ActionRow::builder().title(esc(w)).build();
                r.add_css_class("pn-warn");
                r.set_title_lines(0);
                g.add(&r);
            }
            self.adapters_page.add(&g);
            groups.push(g);
        }
        *self.adapter_groups.borrow_mut() = groups;
    }

    // ---- reading the form ----------------------------------------------

    fn form_plan(&self) -> Result<Plan, String> {
        let hotspot = Self::selected(&self.radio, &self.radios)
            .ok_or("No Wi-Fi adapter here can host a hotspot.")?;
        let direct = self.mode.selected() == 1;
        let dns = self.dns.text().trim().to_string();
        let plan = Plan {
            mode: if direct {
                Mode::Direct
            } else {
                Mode::VpnRequired
            },
            hotspot,
            vpn: if direct {
                None
            } else {
                Self::selected(&self.vpn, &self.vpns)
            },
            uplink: Self::selected(&self.uplink, &self.uplinks),
            dns: (!direct && !dns.is_empty()).then_some(dns),
            blocked: self.settings.borrow().blocked.clone(),
            isolate_host: self.isolate.is_active(),
            block_dot: self.dot.is_active(),
        };
        if !direct && plan.vpn.is_none() {
            return Err("No VPN interface found. Connect your VPN, then start the hotspot.".into());
        }
        if direct && plan.uplink.is_none() {
            return Err("No wired connection found to share.".into());
        }
        Ok(plan)
    }

    fn form_config(&self, iface: &str) -> Result<Config, String> {
        let cfg = Config {
            iface: iface.to_string(),
            ssid: self.ssid.text().to_string(),
            passphrase: self.pass.text().to_string(),
            band: if self.band.selected() == 1 {
                Band::Ghz5
            } else {
                Band::Ghz24
            },
            security: if self.security.selected() == 1 {
                Security::Wpa3
            } else {
                Security::Wpa2
            },
        };
        cfg.check()?;
        Ok(cfg)
    }

    fn remember(&self, plan: &Plan, cfg: &Config) {
        let mut s = self.settings.borrow_mut();
        s.radio = plan.hotspot.clone();
        s.ssid = cfg.ssid.clone();
        s.band = cfg.band;
        s.security = cfg.security;
        s.vpn = plan.vpn.clone().unwrap_or(s.vpn.clone());
        s.dns = self.dns.text().trim().to_string();
        s.uplink = plan.uplink.clone().unwrap_or_default();
        s.isolate_host = plan.isolate_host;
        s.block_dot = plan.block_dot;
        s.save();
    }

    // ---- actions ---------------------------------------------------------

    /// Run a blocking job off the UI thread, then show its result.
    fn job<F>(self: &Rc<Self>, work: F, done_msg: &'static str)
    where
        F: FnOnce() -> Result<(), String> + Send + 'static,
    {
        if self.demo {
            self.toast("Demo: sample data only. Nothing on this system is changed.");
            return;
        }
        if self.busy.replace(true) {
            return;
        }
        self.start.set_sensitive(false);
        self.panic.set_sensitive(false);
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(work).await;
            ui.busy.set(false);
            ui.settings.borrow_mut().blocked = Settings::load().blocked;
            match result {
                Ok(Ok(())) => {
                    if !done_msg.is_empty() {
                        ui.toast(done_msg);
                    }
                }
                Ok(Err(e)) => ui.problem(&e),
                Err(_) => ui.problem("That step failed unexpectedly."),
            }
            ui.refresh();
        });
    }

    fn start_or_stop(self: &Rc<Self>) {
        let running = self
            .snap
            .borrow()
            .as_ref()
            .and_then(|s| s.hotspot_iface.clone().map(|i| (i, s.state.is_some())));
        if let Some((iface, ours)) = running {
            self.job(
                move || {
                    // The rules go last, and only once the hotspot is really
                    // off, so it never runs without them.
                    hotspot::stop(&iface)?;
                    if ours {
                        helper::call(&["clear".to_string()])?;
                    }
                    Ok(())
                },
                "Hotspot stopped.",
            );
            return;
        }
        let (mut plan, cfg) = match self.form_plan().and_then(|p| {
            let c = self.form_config(&p.hotspot)?;
            Ok((p, c))
        }) {
            Ok(v) => v,
            Err(e) => return self.problem(&e),
        };
        self.remember(&plan, &cfg);
        self.job(
            move || {
                if !phosphor_netcore::has_program("dnsmasq") {
                    return Err("dnsmasq isn't installed. NetworkManager needs it to give hotspot devices an address. Install the \"dnsmasq\" package (\"dnsmasq-base\" on Debian), then start again.".into());
                }
                let vpn = plan.vpn.clone().unwrap_or_default();
                if let (Mode::VpnRequired, Some(dns)) = (plan.mode, &plan.dns) {
                    let ip: std::net::Ipv4Addr = dns.parse().map_err(|_| {
                        format!("\"{dns}\" isn't an IPv4 address. Use something like 10.2.0.1, or leave the DNS field empty.")
                    })?;
                    if !ifaces::routed_through(&ip.to_string(), &vpn) {
                        return Err(format!("The DNS server {ip} isn't reached through {vpn}, so the kill switch would block it and hotspot devices couldn't open any site. Leave the DNS field empty to use the VPN's own server."));
                    }
                }
                if plan.mode == Mode::VpnRequired && plan.dns.is_none() {
                    plan.dns = Some(ifaces::guess_vpn_dns(&vpn).ok_or(
                        "Couldn't find the DNS server your VPN uses. Enter it in the DNS field (your VPN provider lists it), then start again.",
                    )?);
                }
                // 0. Is the adapter free and ready? Wi-Fi is often switched
                //    off on a wired PC; this switches it on.
                hotspot::prepare(&plan.hotspot)?;
                // 1. Rules first. If this is cancelled, nothing starts.
                if let Err(e) = helper::call(&helper::apply_args(&plan.checked()?)) {
                    if phosphor_netcore::state::State::read().is_some() {
                        let _ = helper::call(&["clear".to_string()]);
                    }
                    return Err(e);
                }
                // 2. Then the hotspot. If it fails, take the rules back out.
                let started = hotspot::delete()
                    .and_then(|_| crate::nm::add_connection(&cfg))
                    .and_then(|_| hotspot::up());
                if let Err(e) = started {
                    if hotspot::stop(&plan.hotspot).is_ok() {
                        let _ = helper::call(&["clear".to_string()]);
                    }
                    // NetworkManager's own words, without its log-reading hint.
                    let e = e
                        .lines()
                        .filter(|l| !l.starts_with("Hint:"))
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace("nmcli: Error: ", "");
                    let tip = if cfg.security == Security::Wpa3 {
                        " Not every adapter can host WPA3. Try WPA2."
                    } else if cfg.band == Band::Ghz5 {
                        " Not every adapter can host on 5 GHz. Try 2.4 GHz."
                    } else {
                        ""
                    };
                    return Err(format!("The hotspot didn't start. {e}{tip}"));
                }
                Ok(())
            },
            "Hotspot started.",
        );
    }

    fn panic_or_restore(self: &Rc<Self>) {
        let state = self.snap.borrow().as_ref().and_then(|s| s.state.clone());
        let Some(state) = state else { return };
        let leftover = matches!(
            self.snap.borrow().as_ref().map(|s| &s.status),
            Some(Status::Leftover(_))
        );
        if leftover {
            self.job(
                || helper::call(&["clear".to_string()]).map(|_| ()),
                "Leftover rules removed.",
            );
        } else if state.plan.mode == Mode::Panic {
            let mut plan = state.plan.clone();
            plan.mode = state.before_panic.unwrap_or(Mode::VpnRequired);
            self.job(
                move || helper::call(&helper::apply_args(&plan.checked()?)).map(|_| ()),
                "Traffic restored.",
            );
        } else {
            self.job(
                || helper::call(&["panic".to_string()]).map(|_| ()),
                "All hotspot traffic is cut.",
            );
        }
    }

    fn set_blocked(self: &Rc<Self>, mac: &str, block: bool) {
        let Ok(mac) = validate::mac(mac) else { return };
        if self.demo {
            return self.toast("Demo: sample data only. Nothing on this system is changed.");
        }
        let state = self.snap.borrow().as_ref().and_then(|s| s.state.clone());
        let mut list = match &state {
            Some(s) => s.plan.blocked.clone(),
            None => self.settings.borrow().blocked.clone(),
        };
        list.retain(|m| *m != mac);
        if block {
            list.push(mac);
        }
        let Some(state) = state else {
            {
                let mut s = self.settings.borrow_mut();
                s.blocked = list;
                s.save();
            }
            return self.refresh();
        };
        let mut plan = state.plan;
        plan.blocked = list.clone();
        // Remembered only once the rule is really loaded: a cancelled
        // password must not leave a "Blocked" badge on an unblocked device.
        self.job(
            move || {
                helper::call(&helper::apply_args(&plan.checked()?))?;
                let mut s = Settings::load();
                s.blocked = list;
                s.save();
                Ok(())
            },
            if block {
                "Device blocked."
            } else {
                "Device unblocked."
            },
        );
    }

    fn confirm_direct(self: &Rc<Self>) {
        let d = adw::AlertDialog::new(
            Some("Use Direct mode?"),
            Some(
                "Devices on the hotspot will use your plain wired connection. Your VPN will not \
                 be involved, and websites will see your real IP address.\n\nUse this for a guest \
                 who only needs internet, or when your VPN provider is down.",
            ),
        );
        d.add_responses(&[
            ("cancel", "Keep VPN required"),
            ("direct", "Use Direct mode"),
        ]);
        d.set_response_appearance("direct", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        d.set_close_response("cancel");
        d.connect_response(
            None,
            glib::clone!(
                #[strong(rename_to = ui)]
                self,
                move |_, response| {
                    if response != "direct" {
                        ui.filling.set(true);
                        ui.mode.set_selected(0);
                        ui.filling.set(false);
                        ui.update_form_visibility();
                    }
                }
            ),
        );
        d.present(Some(&self.win));
    }

    /// Show exactly what would be loaded into the firewall for the form
    /// as it stands (or what is loaded now, while the hotspot runs).
    fn show_rules(self: &Rc<Self>) {
        let loaded = self.snap.borrow().as_ref().and_then(|s| s.state.clone());
        let (heading, text) = match loaded {
            Some(s) => (
                "Rules loaded right now",
                rules::ruleset(&s.plan).unwrap_or_else(|e| e),
            ),
            None => {
                let mut plan = self.form_plan();
                if let Ok(p) = &mut plan {
                    if p.mode == Mode::VpnRequired && p.dns.is_none() {
                        p.dns = Some("10.2.0.1".into());
                    }
                }
                (
                    "Rules that Start would load",
                    plan.and_then(|p| rules::ruleset(&p)).unwrap_or_else(|e| e),
                )
            }
        };
        let label = gtk::Label::new(Some(&text));
        label.add_css_class("pn-readout");
        label.set_selectable(true);
        label.set_xalign(0.0);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&label)
            .min_content_width(640)
            .min_content_height(420)
            .build();
        let d = adw::AlertDialog::new(
            Some(heading),
            Some("One nftables table, inet phosphor_network. A drop here is final: no other firewall on this PC can undo it."),
        );
        d.set_extra_child(Some(&scroll));
        d.add_responses(&[("close", "Close")]);
        d.present(Some(&self.win));
    }

    fn save_report(self: &Rc<Self>) {
        let list = self
            .snap
            .borrow()
            .as_ref()
            .map(|s| s.adapters.clone())
            .unwrap_or_default();
        let raw = if self.demo {
            String::new()
        } else {
            phosphor_netcore::run("iw", &["phy"]).unwrap_or_default()
        };
        let text = adapters::report(&list, &raw);
        let dialog = gtk::FileDialog::builder()
            .title("Save adapter report")
            .initial_name("phosphor-network-adapter-report.json")
            .build();
        let ui = self.clone();
        dialog.save(Some(&self.win), gio::Cancellable::NONE, move |res| {
            if let Some(path) = res.ok().and_then(|f| f.path()) {
                match std::fs::write(&path, &text) {
                    Ok(()) => ui.toast("Adapter report saved. Nothing was sent anywhere."),
                    Err(e) => ui.problem(&format!("Couldn't save the report: {e}")),
                }
            }
        });
    }
}
