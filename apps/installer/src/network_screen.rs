//! BL1217: network controls share the installer's real painter and hit dispatch.
use crate::{
    interact::{self, Hit},
    look,
    network_setup::{Security, Target},
    state::InstallerState,
};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;

fn text(
    buf: &mut Renderer,
    font: &mut FontCache,
    x: i32,
    y: i32,
    width: i32,
    value: &str,
    color: [u8; 3],
) {
    let mut shown = value.to_string();
    while !shown.is_empty() && font.measure(&shown) > width.max(0) as f32 {
        shown.pop();
    }
    if shown != value && shown.chars().count() > 1 {
        shown.pop();
        shown.push('…');
    }
    draw_text_baseline(
        buf,
        font,
        x,
        y + font.ascent().round() as i32,
        &shown,
        color,
    );
}

pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    state: &InstallerState,
) {
    let (cx, cy, cw, ch) = look::glass_card(
        buf,
        theme,
        font,
        x,
        y,
        w.max(1) as u32,
        h.max(1) as u32,
        None,
    );
    // BL4325: the connection check is still pending after Time zone: a spinner for up to two seconds, then the screen (or the Summary when a connection is seen)
    if state.network_probing() {
        let (rcx, rcy) = (cx + cw as i32 / 2, cy + ch as i32 / 2 - 14);
        let phase = state.network_probe_since.map(|t| (t.elapsed().as_millis() % 1000) as f32 / 1000.0).unwrap_or(0.0);
        look::ring(buf, rcx, rcy, 26, 5, 0.12 + 0.76 * phase, look::mix_rgb(theme.line, theme.bg, 0.4), theme.accent);
        look::text_centered(buf, font, rcx, rcy + 44, "Checking the connection…", theme.mut_);
        return;
    }
    let model = &state.network;
    // BL4813 (design loop 8, the test machine): connection progress is visible — a spinner and
    // a plain-language status while a scan or a connection is pending, not only
    // during the initial probe. The card replaces its list while busy; the
    // footer (Continue offline / Back) keeps its position, so navigation does
    // not jump between states.
    if model.busy || model.connecting {
        let (rcx, rcy) = (cx + cw as i32 / 2, cy + ch as i32 / 2 - 14);
        let phase = model
            .busy_since
            .map(|t| (t.elapsed().as_millis() % 1000) as f32 / 1000.0)
            .unwrap_or(0.0);
        look::ring(buf, rcx, rcy, 26, 5, 0.12 + 0.76 * phase, look::mix_rgb(theme.line, theme.bg, 0.4), theme.accent);
        let status = if model.connecting { "Connecting…" } else { "Scanning networks…" };
        look::text_centered(buf, font, rcx, rcy + 44, status, theme.mut_);
        interact::record_label(status);
        return;
    }
    // BL4335 / BL4472: connected: one compact card naming the actual network
    // (SSID for Wi-Fi, interface label for Ethernet), no list, no hints.
    if model.snapshot.connected() && !model.busy && !model.connecting {
        let dev = model.snapshot.devices.iter().find(|d| d.connected);
        // BL4472: name the network the user selected, not the kernel interface.
        // For Wi-Fi the active access point's SSID is the meaningful name;
        // for Ethernet the interface label ("Ethernet · eth0") is already clear.
        let name = dev.map(|d| {
            if d.wifi {
                let ssid = model.snapshot.access_points.iter()
                    .find(|a| a.interface == d.interface && a.active)
                    .map(|a| a.ssid.as_str())
                    .unwrap_or(&d.interface);
                format!("Wi-Fi \u{b7} {ssid}")
            } else {
                format!("Ethernet \u{b7} {}", d.interface)
            }
        }).unwrap_or_default();
        look::with_fonts(|f| {
            let base = cy + 8 + f.headline.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.headline, cx, base, "You're connected", theme.ok);
        });
        interact::record_label("You're connected");
        text(buf, font, cx, cy + 42, cw as i32, &name, theme.fg);
        interact::record_label(&name);
        return;
    }
    let model = &state.network;
    let status = if model.connecting {
        "Connecting…"
    } else if model.busy {
        "Scanning networks…"
    } else if model.snapshot.connected() {
        "Connected"
    } else {
        "Choose Ethernet or Wi-Fi"
    };
    text(
        buf,
        font,
        cx,
        cy,
        cw as i32,
        status,
        if model.snapshot.connected() {
            theme.ok
        } else {
            theme.fg
        },
    );
    let targets = model.snapshot.targets();
    let visible = ((ch as i32 - 140) / 32).clamp(1, 6) as usize;
    let selected = model
        .selected
        .as_ref()
        .and_then(|s| targets.iter().position(|t| t == s));
    let first = selected.unwrap_or(0).saturating_sub(visible - 1);
    let list_y = cy + 28;
    if targets.is_empty() {
        let hint = if model.snapshot.devices.iter().any(|d| d.wifi) && !model.snapshot.wifi_enabled
        {
            "Wi-Fi is switched off."
        } else {
            "No available connection. Refresh or continue offline."
        };
        text(buf, font, cx, list_y + 6, cw as i32, hint, theme.mut_);
    }
    for (row, (index, target)) in targets
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .enumerate()
    {
        let ry = list_y + row as i32 * 32;
        let chosen = selected == Some(index);
        if chosen {
            sankasi_toolkit::controls::draw_selected_row_surface(
                buf, theme, cx, ry, cw as i32, 30, 6.0,
            );
        }
        let connected = model.snapshot.target_connected(target);
        let (label, detail) = match target {
            Target::Wired(interface) => (
                format!("Ethernet · {interface}"),
                if connected {
                    "Connected".into()
                } else {
                    "Automatic IP".into()
                },
            ),
            Target::Wifi {
                interface,
                ssid,
                security,
            } => {
                let signal = model
                    .snapshot
                    .access_points
                    .iter()
                    .find(|a| &a.interface == interface && &a.ssid == ssid)
                    .map(|a| a.signal)
                    .unwrap_or(0);
                (
                    ssid.clone(),
                    if connected {
                        "Connected".into()
                    } else {
                        format!(
                            "{signal}% · {}",
                            match security {
                                Security::Open => "Open",
                                Security::Enterprise => "Enterprise",
                                _ => "Secured",
                            }
                        )
                    },
                )
            }
        };
        text(
            buf,
            font,
            cx + 10,
            ry + 5,
            cw as i32 - 166,
            &label,
            theme.fg,
        );
        text(
            buf,
            font,
            cx + cw as i32 - 148,
            ry + 5,
            138,
            &detail,
            theme.mut_,
        );
        if !model.busy {
            interact::add_hit((cx, ry, cw, 30), Hit::NetworkSelect(index));
        }
    }
    // BL4738: the password sits directly below the selected network (the last
    // drawn row), not below the reserved slot count, so no large blank area
    // separates them; with no networks listed keep the hint below the empty line.
    let shown = targets.iter().skip(first).take(visible).count();
    let password_y = list_y + shown.max(if targets.is_empty() { 2 } else { 0 }) as i32 * 32 + 8;
    if model.selected.as_ref().is_some_and(Target::needs_password) {
        text(
            buf,
            font,
            cx,
            password_y + 9,
            144,
            "Wi-Fi password",
            theme.mut_,
        );
        // BL4472: password visibility toggle — the eye icon inside the field
        // switches between masked and plain text; the field respects the state.
        let field_w = cw.saturating_sub(148);
        look::Field::new("", cx + 148, password_y, field_w)
            .with_mask(!model.show_password)
            .with_value(&model.password)
            .with_placeholder("Password")
            .with_focus(!model.busy && state.content_focused(0))
            .with_index(0)
            .draw(buf, theme, font);
        // The toggle sits inside the field's right edge; only active when a
        // password-requiring target is selected and the screen is not busy.
        if !model.busy {
            let toggle_x = cx + 148 + field_w as i32 - 28;
            interact::add_hit((toggle_x, password_y, 28, 30), Hit::NetworkTogglePassword);
        }
    } else {
        text(
            buf,
            font,
            cx,
            password_y + 9,
            cw as i32,
            if model.selected.is_some() {
                "No password required for this connection."
            } else {
                "Choose a network, then enter its password."
            },
            theme.mut_,
        );
    }
    let buttons_y = password_y + 42;
    let enable = !model.snapshot.wifi_enabled && model.snapshot.devices.iter().any(|d| d.wifi);
    look::button(
        buf,
        theme,
        font,
        cx,
        buttons_y,
        104,
        32,
        if enable { "Enable Wi-Fi" } else { "Refresh" },
        false,
        !model.busy,
    );
    if !model.busy {
        interact::add_hit((cx, buttons_y, 104, 32), Hit::NetworkRefresh(enable));
    }
    // BL4472: Connect requires a non-empty password when the selected target
    // needs one; otherwise it stays disabled with no hit region so the user
    // cannot trigger a connection without credentials.
    let needs_pw = model.selected.as_ref().is_some_and(|t| t.needs_password());
    let can_connect = !model.busy
        && model.selected.is_some()
        && (!needs_pw || !model.password.is_empty());
    look::button(
        buf,
        theme,
        font,
        cx + 116,
        buttons_y,
        112,
        32,
        "Connect",
        true,
        can_connect,
    );
    if can_connect {
        interact::add_hit((cx + 116, buttons_y, 112, 32), Hit::NetworkConnect);
    }
    // BL4738: the offline route is the footer's quiet "Continue offline" link
    // (one offline route); the card keeps Refresh and the gated Connect only.
    if let Some(message) = &model.message {
        text(
            buf,
            font,
            cx,
            buttons_y + 38,
            cw as i32,
            message,
            theme.mut_,
        );
    }
}
