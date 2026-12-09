//! BL4863 (loop9/core-bar-popovers, P1): all 9 top-bar popover captures of the
//! loop 9 review showed the plain desktop, and 20-settings-focus-ring.png was
//! byte-identical to the Display capture. The live click opened the calendar on
//! both PCs, so the popover code was not regressed: the tour trigger path was —
//! the shared /tmp/pc3-input.lock was left root-owned, the injector's os.open
//! failed with EACCES for the session user, and every click/Tab was silently
//! dropped. These tests pin the real wiring: every bar item maps to the
//! compositor inspect namespace the tour waits for, every bar popover AND the
//! focus-ring shot are in the shell-proof self-check, and the input lock is
//! per-user with a loud fallback instead of a silent failure.

/// BL4863: every manifest bar item maps to the popover's real layer-shell
/// namespace (popup.rs name()) — the map the tour uses to verify the right
/// surface is mapped before grim.
#[test]
fn bl4863_every_bar_popover_namespace_is_mapped_in_the_tour_trigger() {
    // (tour bar item arg, PopupKind) pairs; the namespace comes from the shipped name().
    let pairs = [
        ("datetime", crate::popup::PopupKind::Calendar),
        ("notifications", crate::popup::PopupKind::Notifications),
        ("wifi", crate::popup::PopupKind::WifiMenu),
        ("volume", crate::popup::PopupKind::VolumeMenu),
        ("power", crate::popup::PopupKind::BatteryMenu),
        ("user", crate::popup::PopupKind::UserMenu),
        ("controlcenter", crate::popup::PopupKind::ControlCentre),
        ("keyboard", crate::popup::PopupKind::KeyboardSwitcher),
    ];
    let src = include_str!("../../../tools/pc3/screen-tour.sh");
    // extract the tour's bar-item -> namespace case block
    let start = src.find("case \"$arg\" in").expect("the bar step maps items to namespaces");
    let block = &src[start..src[start..].find("esac").map(|i| start + i).unwrap()];
    for (item, kind) in pairs {
        let ns = kind.name();
        assert!(
            block.contains(&format!("{}) ns={}", item, ns)),
            "BL4863: bar item {} must map to its popover namespace {} so wait_for_popup verifies the right surface before grim",
            item,
            ns
        );
    }
}

/// BL4863: the shell-proof self-check must demand a distinct capture for EVERY
/// bar popover plus the focus-ring shot — loop 9 shipped 9 bare-desktop bar
/// captures because only two popovers were in the list.
#[test]
fn bl4863_shell_proof_covers_every_bar_popover_and_the_focus_ring() {
    let src = include_str!("../../../tools/pc3/tour_shell_proof.py");
    for step in [
        "04-bar-notifications",
        "04-bar-notifications-list",
        "04-bar-wifi",
        "04-bar-volume",
        "04-bar-power",
        "04-bar-user",
        "04-bar-datetime",
        "04-bar-controlcenter",
        "04-bar-keyboard",
        "20-settings-focus-ring",
    ] {
        assert!(
            src.contains(&format!("\"{}\",", step)),
            "BL4863: {} must be a shell-proof step so a bare-desktop capture fails the tour",
            step
        );
    }
    assert!(
        src.contains("20-settings-focus-ring",) && src.contains("20-settings-display"),
        "BL4863: the focus-ring capture must be checked distinct from the Display pane"
    );
}

/// BL4863: the injector's input lock is per-user with a loud fallback — a
/// foreign-owned lock file must never silently silence clicks again.
#[test]
fn bl4863_input_lock_is_per_user_and_falls_back_loudly() {
    let src = include_str!("../../../tools/pc3/sk-click.py");
    assert!(
        src.contains("os.getuid()"),
        "BL4863: the lock path must be per-uid so another account's stale file cannot block injection"
    );
    assert!(
        src.contains("except PermissionError"),
        "BL4863: a PermissionError on the lock must be caught, not propagated as a silent injector death"
    );
    assert!(
        src.contains("falling back"),
        "BL4863: the fallback must say so on stderr — silence is what made loop 9's captures bare"
    );
}

/// BL4863: the lock helper (pc3-input-lock.sh) shares the same guard: when the
/// configured path is not writable it falls back to a per-uid lock and says so.
#[test]
fn bl4863_lock_helper_falls_back_when_the_path_is_foreign_owned() {
    let src = include_str!("../../../tools/pc3/pc3-input-lock.sh");
    assert!(
        src.contains("is not writable (foreign owner); falling back"),
        "BL4863: pc3-input-lock.sh must detect a foreign-owned lock and fall back loudly"
    );
    assert!(
        src.contains("/tmp/pc3-input.$(id -u).lock"),
        "BL4863: the fallback lock must be per-uid"
    );
}

/// BL4863: the appkeys focus-ring step really sends Tab into the Display pane
/// (a distinct keyboard-focus state), not a bare re-open of the app.
#[test]
fn bl4863_focus_ring_step_presses_tab_into_the_pane() {
    let src = include_str!("../../../tools/pc3/screen-tour.sh");
    // the appkeys handler injects each named key through sk-click seq tap:<key>
    let start = src.find("    appkeys)").expect("the appkeys action exists");
    let block = &src[start..src[start..].find("    tabs)").map(|i| start + i).unwrap()];
    assert!(
        block.contains("tap:$k"),
        "BL4863: appkeys must inject the manifest's keys (Tab taps make the focus ring a distinct state)"
    );
}
