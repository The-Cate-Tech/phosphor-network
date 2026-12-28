// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Looks (same file as Phosphor Fi, apart from this app's own classes).
//! "Phosphor Modern" (the default) is the MODERN look from Phosphor,
//! carried over token for token so the Cate-Tech apps match: flat, dark,
//! calm colors, Inter-first sans text, no screen effects.
//! "System" follows the desktop's own light/dark libadwaita colors.

use gtk::gdk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    PhosphorModern,
    System,
}

impl Look {
    pub fn id(self) -> &'static str {
        match self {
            Look::PhosphorModern => "modern",
            Look::System => "system",
        }
    }

    pub fn from_id(id: &str) -> Look {
        match id {
            "system" => Look::System,
            _ => Look::PhosphorModern,
        }
    }
}

/// Phosphor MODERN tokens (phosphor/ui/theme.py, `_MODERN`), carried over
/// from Phosphor Mic unchanged so the suite matches.
pub mod modern {
    pub const DEFAULT_BG: &str = "#111318"; // window
    pub const DEFAULT_FG: &str = "#e3e6ec";
    pub const PANEL_BG: &str = "#0d0f13"; // header bar
    pub const PANEL_FACE: &str = "#171a21"; // cards / rows
    pub const PANEL_EDGE: &str = "#262b35";
    pub const LABEL: &str = "#c4c9d4";
    pub const DIM: &str = "#737b8a";
    pub const ACCENT: &str = "#8ab4ff";
    pub const SELECT_BG: &str = "#24314a";
    pub const BTN: &str = "#1b1f27";
    pub const INPUT_BG: &str = "#14171d";
    pub const STATUS_BG: &str = "#0b0d10";
    pub const GREEN: &str = "#4ade80";
    pub const AMBER: &str = "#f2b25c";
    pub const RED: &str = "#f26b6b";
    pub const FONT: &str = r#""Inter", "Noto Sans", "Cantarell", "DejaVu Sans", sans-serif"#;
}

/// Widget styling shared by every look: the status light, badges, readouts.
/// Colour carries meaning here and nothing else: green = protected,
/// blue = held safely (nothing leaks, nothing flows), amber = running
/// without protection, red = danger.
fn base_css(look: Look) -> String {
    let (ok, warn, danger, info, dim, edge, face) = match look {
        Look::PhosphorModern => (
            modern::GREEN,
            modern::AMBER,
            modern::RED,
            modern::ACCENT,
            modern::DIM,
            modern::PANEL_EDGE,
            modern::PANEL_FACE,
        ),
        Look::System => (
            "#2ec27e",
            "#e5a50a",
            "#e01b24",
            "@accent_color",
            "alpha(currentColor, 0.55)",
            "alpha(currentColor, 0.15)",
            "@card_bg_color",
        ),
    };
    format!(
        r#"
.pn-readout {{ font-family: monospace; font-feature-settings: "tnum"; }}
.pn-status {{ padding: 20px 22px; border-radius: 12px; background-color: {face}; border: 1px solid {edge}; }}
.pn-dot {{ min-width: 16px; min-height: 16px; border-radius: 8px; background-color: {dim}; }}
.pn-title {{ font-size: 1.55em; font-weight: 700; }}
.pn-status.pn-off .pn-title {{ color: {dim}; }}
.pn-status.pn-protected {{ border-color: alpha({ok}, 0.55); }}
.pn-status.pn-protected .pn-dot {{ background-color: {ok}; }}
.pn-status.pn-protected .pn-title {{ color: {ok}; }}
.pn-status.pn-blocked {{ border-color: alpha({info}, 0.55); }}
.pn-status.pn-blocked .pn-dot {{ background-color: {info}; }}
.pn-status.pn-blocked .pn-title {{ color: {info}; }}
.pn-status.pn-direct {{ border-color: alpha({warn}, 0.6); }}
.pn-status.pn-direct .pn-dot {{ background-color: {warn}; }}
.pn-status.pn-direct .pn-title {{ color: {warn}; }}
.pn-status.pn-danger {{ border-color: alpha({danger}, 0.7); }}
.pn-status.pn-danger .pn-dot {{ background-color: {danger}; }}
.pn-status.pn-danger .pn-title {{ color: {danger}; }}
.pn-badge {{ border-radius: 5px; padding: 1px 8px; font-size: 0.8em; font-weight: 700; border: 1px solid {dim}; color: {dim}; }}
.pn-badge.pn-verified {{ color: {ok}; border-color: {ok}; }}
.pn-badge.pn-reported {{ color: {info}; border-color: {info}; }}
.pn-badge.pn-problem {{ color: {danger}; border-color: {danger}; }}
.pn-badge.pn-blockedbadge {{ color: {danger}; border-color: {danger}; }}
.pn-warn {{ color: {warn}; }}
.pn-byline {{ font-size: 0.72em; color: {dim}; padding: 3px 12px; }}
.pn-dim {{ color: {dim}; }}
"#
    )
}

/// Phosphor Modern as libadwaita colors. libadwaita 1.6+ reads CSS
/// variables; 1.5 reads `@define-color`. Each version gets only the syntax it
/// understands, so neither logs parse warnings.
fn modern_css() -> String {
    use modern::*;
    let pairs: [(&str, &str); 26] = [
        ("window_bg_color", DEFAULT_BG),
        ("window_fg_color", DEFAULT_FG),
        ("view_bg_color", DEFAULT_BG),
        ("view_fg_color", DEFAULT_FG),
        ("headerbar_bg_color", PANEL_BG),
        ("headerbar_fg_color", DEFAULT_FG),
        ("headerbar_border_color", PANEL_EDGE),
        ("headerbar_backdrop_color", PANEL_BG),
        ("headerbar_shade_color", "rgba(0,0,0,0.6)"),
        ("card_bg_color", PANEL_FACE),
        ("card_fg_color", DEFAULT_FG),
        ("card_shade_color", "rgba(0,0,0,0.5)"),
        ("popover_bg_color", PANEL_FACE),
        ("popover_fg_color", DEFAULT_FG),
        ("dialog_bg_color", PANEL_FACE),
        ("dialog_fg_color", DEFAULT_FG),
        ("accent_bg_color", SELECT_BG),
        ("accent_fg_color", "#ffffff"),
        ("accent_color", ACCENT),
        ("success_color", GREEN),
        ("success_bg_color", "#1f6b3d"),
        ("warning_color", AMBER),
        ("warning_bg_color", "#7a5520"),
        ("error_color", RED),
        ("destructive_bg_color", "#a63a3a"),
        ("borders", PANEL_EDGE),
    ];
    let new_syntax = adw::major_version() > 1 || adw::minor_version() >= 6;
    let mut css = String::new();
    if new_syntax {
        css.push_str(":root {\n");
        for (k, v) in pairs {
            css.push_str(&format!("  --{}: {v};\n", k.replace('_', "-")));
        }
        css.push_str("}\n");
    } else {
        for (k, v) in pairs {
            css.push_str(&format!("@define-color {k} {v};\n"));
        }
    }
    css.push_str(&format!(
        r#"
window, .background {{ font-family: {FONT}; }}
.dim-label, row .subtitle, preferencesgroup .description {{ color: {DIM}; opacity: 1; }}
row .title {{ color: {LABEL}; }}
headerbar {{ box-shadow: inset 0 -1px {PANEL_EDGE}; }}
.boxed-list, list.boxed-list {{ box-shadow: 0 0 0 1px {PANEL_EDGE}; }}
banner > revealer > widget {{ background-color: {STATUS_BG}; }}
button.flat:hover, menubutton > button:hover {{ background-color: {BTN}; }}
dropdown > button, entry {{ background-color: {INPUT_BG}; }}
scale trough {{ background-color: {PANEL_EDGE}; }}
scale highlight {{ background-color: {ACCENT}; }}
levelbar trough {{ background-color: {STATUS_BG}; }}
"#
    ));
    css
}

/// Keeps the providers so looks can be switched live.
pub struct Themer {
    base: gtk::CssProvider,
    look: gtk::CssProvider,
}

impl Themer {
    pub fn install() -> Themer {
        let t = Themer {
            base: gtk::CssProvider::new(),
            look: gtk::CssProvider::new(),
        };
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &t.look,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            gtk::style_context_add_provider_for_display(
                &display,
                &t.base,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        t
    }

    pub fn apply(&self, look: Look) {
        let sm = adw::StyleManager::default();
        match look {
            Look::PhosphorModern => {
                // Modern is a dark look regardless of the desktop setting.
                sm.set_color_scheme(adw::ColorScheme::ForceDark);
                self.look.load_from_string(&modern_css());
            }
            Look::System => {
                sm.set_color_scheme(adw::ColorScheme::Default);
                self.look.load_from_string("");
            }
        }
        self.base.load_from_string(&base_css(look));
    }
}
