//! S3 (SEC1): the consent book knows an app by its verified install: signer plus signed app id, never a folder, a
//! record read unchecked, or an id that looks first-party. Own test binary: it sets HOME and the trust.
mod signed_fixture;
use signed_fixture::testing;
use sankasi_permissions::consent::*;
use serde_json::json;

#[test]
fn installed_apps_prove_the_signer() {
    let d = tempfile::tempdir().unwrap();
    let (pkgs, bundled, home) = (
        d.path().join("packages"),
        d.path().join("apps"),
        d.path().join("home"),
    );
    // Point trust at a nonexistent dir so builtin_rules() reads SANKASI_TRUSTED_SIGNING_KEY
    // instead of /etc/sankasi/trust/rules.json (which has production anchors).
    std::env::set_var("SANKASI_TRUST_DIR", d.path().join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", testing::platform_key_hex());
    std::env::set_var("HOME", &home);
    // SAFETY: geteuid has no preconditions
    let me = unsafe { libc::geteuid() };
    let dev_seed = [7u8; 32];
    let dev = testing::public_hex(dev_seed);
    std::fs::create_dir_all(home.join(".local/share/sankasi/keys")).unwrap();
    std::fs::write(
        home.join(".local/share/sankasi/keys/developer-signing.pub"),
        &dev,
    )
    .unwrap();

    testing::install(
        &pkgs,
        &json!({"id": "org.sankasi.files", "name": "Files", "permissions": ["files"]}),
        &[],
    );
    testing::install_at_with_seed(
        &pkgs.join(format!("users/{me}/com.acme.crm")),
        &json!({"id": "com.acme.crm", "name": "Acme", "permissions": ["files.read"]}),
        &[],
        dev_seed,
    );
    // the old ways to be somebody: a bundled folder, an unsigned platform folder, a record naming a key
    for (dir, id) in [
        (bundled.join("org.sankasi.mail"), "org.sankasi.mail"),
        (pkgs.join("org.sankasi.notes"), "org.sankasi.notes"),
        (
            pkgs.join(format!("users/{me}/com.acme.forged")),
            "com.acme.forged",
        ),
    ] {
        std::fs::create_dir_all(dir.join("META-INF")).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            json!({"id": id, "name": id, "permissions": ["files.read"]}).to_string(),
        )
        .unwrap();
        std::fs::write(
            dir.join("META-INF/signature.json"),
            json!({"public_key": dev}).to_string(),
        )
        .unwrap();
    }
    let r = InstalledApps {
        packages_dir: pkgs.clone(),
        apps_dir: bundled,
    };
    let who = |signer: &str, app_id: &str| Who {
        signer: signer.into(),
        app_id: app_id.into(),
    };
    assert_eq!(
        r.facts(me, &who(PLATFORM_SIGNER, "org.sankasi.files"))
            .unwrap()
            .publisher,
        "Sankasi OS"
    );
    assert!(r
        .facts(me, &who(&dev, "com.acme.crm"))
        .unwrap()
        .publisher
        .contains(&dev[..8]));
    assert!(
        r.facts(me + 1, &who(&dev, "com.acme.crm")).is_none(),
        "another person's app"
    );
    assert!(
        r.facts(me, &who(PLATFORM_SIGNER, "com.acme.crm")).is_none(),
        "a claimed signer"
    );
    assert!(r.facts(me, &who("x", "org.sankasi.files")).is_none());
    assert!(r
        .facts(me, &who(PLATFORM_SIGNER, "../apps/org.sankasi.files"))
        .is_none());
    for id in ["org.sankasi.mail", "org.sankasi.notes"] {
        assert!(
            r.facts(me, &who(PLATFORM_SIGNER, id)).is_none(),
            "{id}: a folder that does not verify is nobody"
        );
    }
    assert!(
        r.facts(me, &who(&dev, "com.acme.forged")).is_none(),
        "a record that names a key proves nothing"
    );
    // a file of Files changed after signing: not Files any more
    std::fs::write(pkgs.join("org.sankasi.files/extra.txt"), "x").unwrap();
    assert!(r
        .facts(me, &who(PLATFORM_SIGNER, "org.sankasi.files"))
        .is_none());
}
