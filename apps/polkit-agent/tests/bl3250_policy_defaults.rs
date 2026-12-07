//! BL3250: the 5-minute grace is polkit's own (`auth_admin_keep`), never the agent's (it may not hold or replay a password).
//! This pins the `allow_any` / `allow_inactive` / `allow_active` defaults of every polkit action Sankasi ships: the ones whose grace is
//! wanted are `*_keep` for the active local session; the destructive or system-wide ones stay on plain `auth_admin`; nothing is `yes`.
//! A rule that has changed one of them fails here with the action's name, so the change is a decision, not an accident.
use std::collections::BTreeMap;
use std::path::PathBuf;

fn policy_files() -> Vec<PathBuf> {
    let image = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../image");
    let mut v: Vec<PathBuf> = ["polkit", "usr/share/polkit-1/actions"]
        .iter()
        .flat_map(|d| std::fs::read_dir(image.join(d)).into_iter().flatten().flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "policy"))
        .collect();
    v.sort();
    v
}

/// action id -> (allow_any, allow_inactive, allow_active)
fn defaults() -> BTreeMap<String, (String, String, String)> {
    let mut out = BTreeMap::new();
    for f in policy_files() {
        let text = std::fs::read_to_string(&f).unwrap();
        for chunk in text.split("<action id=\"").skip(1) {
            let id = chunk.split('"').next().unwrap().to_string();
            let body = chunk.split("</action>").next().unwrap();
            let get = |tag: &str| -> String {
                let open = format!("<{tag}>");
                body.split(&open).nth(1).and_then(|r| r.split('<').next()).unwrap_or_else(|| panic!("{id}: no {tag}")).trim().to_string()
            };
            assert!(out.insert(id.clone(), (get("allow_any"), get("allow_inactive"), get("allow_active"))).is_none(), "{id} is defined twice");
        }
    }
    out
}

#[test]
fn bl3250_every_shipped_polkit_action_has_the_pinned_defaults() {
    // (action, allow_active): outside an active local session every action is plain auth_admin
    let want: &[(&str, &str)] = &[
        // grace wanted: settings changes, software changes, Files ownership and permissions
        ("org.sankasi.bootmenu.set", "auth_admin_keep"),
        ("org.sankasi.power.set", "auth_admin_keep"),
        // BL4661: charge threshold is a power settings change, same grace as power.set
        ("org.sankasi.power.set-charge-threshold", "auth_admin_keep"),
        ("com.sankasi.accessibility.set", "auth_admin_keep"),
        ("org.sankasi.repositories.change", "auth_admin_keep"),
        ("org.sankasi.files.change-owner", "auth_admin_keep"),
        ("org.sankasi.files.change-group", "auth_admin_keep"),
        ("org.sankasi.files.change-owner-and-group", "auth_admin_keep"),
        ("org.sankasi.files.change-permissions", "auth_admin_keep"),
        ("org.sankasi.files.browse-root", "auth_admin_keep"),
        // system-wide or destructive: asked every time
        ("com.sankasi.autologin.set", "auth_admin"),
        ("org.sankasi.files.manage-policy", "auth_admin"),
        ("org.sankasi.files.edit-mount-config", "auth_admin"),
    ];
    let got = defaults();
    let ids: Vec<&str> = want.iter().map(|w| w.0).collect();
    for id in got.keys() {
        assert!(ids.contains(&id.as_str()), "{id} is shipped but not in the pinned table: decide its grace and add it");
    }
    for (id, active) in want {
        let (any, inactive, act) = got.get(*id).unwrap_or_else(|| panic!("{id} is pinned but no .policy defines it"));
        assert_eq!((any.as_str(), inactive.as_str()), ("auth_admin", "auth_admin"), "{id}: outside the active session it is plain auth_admin");
        assert_eq!(act, active, "{id}: allow_active");
    }
}

#[test]
fn bl3250_the_actions_the_code_asks_for_are_all_defined() {
    // an action polkit does not know is refused: the Files services and the mount editor name theirs in code
    let got = defaults();
    for (file, constant) in [("../files-services/src/lib.rs", "POLICY_ACTION"), ("../files/src/mountcfg.rs", "ACTION")] {
        let src = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
        let line = src.lines().find(|l| l.contains(&format!("pub const {constant}: &str"))).unwrap_or_else(|| panic!("{file}: no {constant}"));
        let id = line.split('"').nth(1).unwrap();
        assert!(got.contains_key(id), "{file} asks polkit for {id}, which no shipped .policy defines");
    }
}
