use sankasi_store::repos::{list_sources, request_at, SourceKind};
use sankasi_store::ui_repos::{Action, Settings};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn bl503_lists_image_signed_source_debian_disabled_and_legacy_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let apt = tmp.path();
    fs::create_dir(apt.join("sources.list.d")).unwrap();
    fs::write(
        apt.join("sources.list.d/sankasi.sources"),
        include_str!("../../../image/sankasi-sources/etc/apt/sources.list.d/sankasi.sources"),
    )
    .unwrap();
    fs::write(apt.join("sources.list.d/debian.sources"), "Types: deb deb-src\nURIs: https://deb.debian.org/debian\nSuites: trixie\nComponents: main\n\nTypes: deb\nEnabled: no\nURIs: https://security.debian.org/debian-security\nSuites: trixie-security\nComponents: main\n").unwrap();
    fs::write(
        apt.join("sources.list"),
        "# comment\n# deb https://vendor.example stable main\n",
    )
    .unwrap();
    fs::write(
        apt.join("sources.list.d/ignored.save"),
        "deb https://ignored.example stable main",
    )
    .unwrap();
    let sources = list_sources(apt).unwrap();
    assert_eq!(sources.len(), 4);
    let ours = sources
        .iter()
        .find(|s| s.kind == SourceKind::Sankasi)
        .unwrap();
    assert!(ours.enabled);
    assert!(ours
        .raw_line
        .contains("Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg"));
    let debian: Vec<_> = sources
        .iter()
        .filter(|s| s.kind == SourceKind::Debian)
        .collect();
    assert_eq!(debian.len(), 2);
    assert!(debian[0].enabled);
    assert!(!debian[1].enabled);
    assert_eq!(debian[1].line_number, 6);
    assert!(
        !sources
            .iter()
            .find(|s| s.file == "sources.list")
            .unwrap()
            .enabled
    );
}

#[test]
fn bl503_painted_controls_use_same_hits_and_invalidate_old_confirmation() {
    let mut model = Settings {
        sources: vec![sankasi_store::repos::parse_source_line(
            "sources.list",
            3,
            "deb https://deb.debian.org/debian trixie main",
        )
        .unwrap()],
        ..Default::default()
    };
    let mut r = Renderer::new(920, 720);
    let mut font = FontCache::new(13.0);
    model.draw(&mut r, &mut font, &Theme::dark());
    assert_eq!(model.hit(920, 810, 102), Some(Action::Toggle(0)));
    assert_eq!(
        model.toggle(0),
        json!({"op":"toggle","file":"sources.list","line_number":3,"raw":"deb https://deb.debian.org/debian trixie main","enabled":false})
    );
    assert_eq!(model.hit(920, 30, 615), None);
    assert!(model.add().is_err());
    model.fingerprint = Some("AB".repeat(20));
    model.key = Some("reviewed key".into());
    model.draw(&mut r, &mut font, &Theme::dark());
    assert_eq!(model.hit(920, 30, 615), Some(Action::Add));
    assert_eq!(model.add().unwrap()["confirmed"], "AB".repeat(20));
    let background = r.pixels()[700 * 920 + 10];
    assert!(
        (605..632).any(|y| (26..280).any(|x| r.pixels()[y * 920 + x] != background)),
        "confirmation control actually painted"
    );
    model.edit("deb https://different.example stable main", false);
    assert!(model.fingerprint.is_none());
    assert!(model.key.is_none());
    assert!(model.add().is_err());
    model.busy = true;
    let before = model.fields.clone();
    model.edit("ignored", false);
    assert_eq!(model.fields, before);
    assert!(
        model.hits(920).is_empty(),
        "no concurrent mutations during authentication"
    );
}

#[test]
fn bl503_pkexec_boundary_uses_fixed_helper_argument_and_json_stdin() {
    let temp = tempfile::tempdir().unwrap();
    let pkexec = temp.path().join("pkexec");
    let helper = temp.path().join("helper");
    let argv = temp.path().join("argv");
    let stdin = temp.path().join("stdin");
    fs::write(&pkexec,format!("#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" > '{}'\ncat > '{}'\nprintf '%s' '{{\"ok\":\"Repository disabled\"}}'\n",argv.display(),stdin.display())).unwrap();
    fs::set_permissions(&pkexec, fs::Permissions::from_mode(0o755)).unwrap();
    let request = json!({"op":"toggle","file":"debian.sources","raw":"Types: deb\nURIs: https://example/$(touch nope)","line_number":1,"enabled":false});
    assert_eq!(
        request_at(&helper, &pkexec, &request).unwrap(),
        "Repository disabled"
    );
    assert_eq!(
        fs::read_to_string(argv).unwrap(),
        format!("1\n{}\n", helper.display())
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(stdin).unwrap()).unwrap(),
        request
    );
    fs::write(&pkexec, "#!/bin/sh\nexit 126\n").unwrap();
    assert!(request_at(&helper, &pkexec, &request)
        .unwrap_err()
        .contains("cancelled"));
}

#[test]
fn bl503_origin_labels_reject_lookalike_hosts_and_names_in_comments() {
    for uri in [
        "https://deb.debian.org.evil.example/",
        "https://evil.example/sankasi",
        "https://evil.example/deb.debian.org",
        "https://repo.sankasi.org@evil.example/",
    ] {
        let source = sankasi_store::repos::parse_source_line(
            "sources.list",
            1,
            &format!("deb {uri} stable main # Debian Sankasi"),
        )
        .unwrap();
        assert_eq!(source.kind, SourceKind::ThirdParty);
    }
}

#[test]
fn bl503_deb822_blank_separators_keep_exact_stanza_line_numbers() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("sources.list.d")).unwrap();
    let stanza =
        "Types: deb\nURIs: https://deb.debian.org/debian\nSuites: trixie\nComponents: main";
    fs::write(
        tmp.path().join("sources.list.d/debian.sources"),
        format!("\n\n{stanza}\n\n\n{stanza}\n"),
    )
    .unwrap();
    let sources = list_sources(tmp.path()).unwrap();
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].line_number, 3);
    assert_eq!(sources[1].line_number, 9);
    assert_eq!(sources[1].raw_line, stanza);
}
