//! Test fixture (a module of the permissions integration tests, not a crate): installs a package folder with a signed record so the
//! consent, denial and installed-apps tests have an identity to ask about.
//! SB7 (26 Nov): this used to be the stub crate `sankasi-installed` in tests/stubs, which kept a registry-named package in Cargo.lock.
//! Recreates the pre-SB7 signing helpers using ed25519-dalek and sha2 directly, since the
//! original sankasi-signing-core crate was removed when apps moved to .deb-based discovery.

pub mod testing {
    use ed25519_dalek::{Signature, Signer, SigningKey};
    use serde_json::{json, Map, Value};
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;
    use std::path::Path;

    const SEED: [u8; 32] = [4; 32];
    const FORMAT: u64 = 4;
    pub const RECORD_PATH: &str = "META-INF/signature.json";

    pub fn platform_key_hex() -> String {
        hex_of(ed25519_public(&SEED))
    }

    pub fn ed25519_public(seed: &[u8; 32]) -> [u8; 32] {
        SigningKey::from_bytes(seed).verifying_key().to_bytes()
    }

    fn hex_of(b: [u8; 32]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// `manifest` (and `files`, path to text) written under `packages/<id>`, signed for its id.
    pub fn install(packages: &Path, manifest: &Value, files: &[(&str, &str)]) {
        let id = manifest["id"].as_str().expect("an id");
        install_at(&packages.join(id), manifest, files);
    }

    /// The same, in the folder `d`, whatever it is called.
    pub fn install_at(d: &Path, manifest: &Value, files: &[(&str, &str)]) {
        let mut all = BTreeMap::new();
        all.insert(
            "manifest.json".to_string(),
            manifest.to_string().into_bytes(),
        );
        for (p, t) in files {
            all.insert(p.to_string(), t.as_bytes().to_vec());
        }
        write_signed(d, &all);
    }

    #[allow(dead_code)]
    /// As [`install_at`], signed by the key made from `seed` (a developer's, in tests) instead of the platform's.
    pub fn install_at_with_seed(
        d: &Path,
        manifest: &Value,
        files: &[(&str, &str)],
        seed: [u8; 32],
    ) {
        let mut all = BTreeMap::new();
        all.insert(
            "manifest.json".to_string(),
            manifest.to_string().into_bytes(),
        );
        for (p, t) in files {
            all.insert(p.to_string(), t.as_bytes().to_vec());
        }
        write_signed_with(d, &all, &seed);
    }

    /// The public key (hex) of the test key made from `seed`.
 #[allow(dead_code)]
    pub fn public_hex(seed: [u8; 32]) -> String {
        hex_of(ed25519_public(&seed))
    }

    fn write_signed(d: &Path, all: &BTreeMap<String, Vec<u8>>) {
        write_signed_with(d, all, &SEED)
    }

    fn write_signed_with(
        d: &Path,
        all: &BTreeMap<String, Vec<u8>>,
        seed: &[u8; 32],
    ) {
        let manifest: Value = serde_json::from_slice(&all["manifest.json"]).expect("a manifest");
        let id = manifest["id"].as_str().expect("an id");
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d.join("META-INF")).unwrap();
        for (p, b) in all {
            let f = d.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        }
        let kind = manifest["kind"]
            .as_str()
            .or_else(|| manifest["type"].as_str())
            .unwrap_or("app")
            .to_string();
        let version = manifest["version"]
            .as_str()
            .unwrap_or("1.0.0")
            .to_string();

        let digests: Vec<(String, String)> = all
            .iter()
            .map(|(p, b)| (p.clone(), hex::encode(Sha256::digest(b))))
            .collect();

        let body = canonical(&json!({
            "format": FORMAT,
            "subject": {"app_id": id, "kind": kind, "version": version},
            "signed_at": 1,
            "digests": {"alg": "sha256", "files": digests.iter().map(|(p, d)| json!({"path": p, "digest": d})).collect::<Vec<_>>()},
        }));

        let key = SigningKey::from_bytes(seed);
        let sig: Signature = key.sign(&body);

        let record = json!({
            "format": FORMAT,
            "subject": {"app_id": id, "kind": kind, "version": version},
            "signed_at": 1,
            "digests": {
                "alg": "sha256",
                "files": digests.iter().map(|(p, d)| json!({"path": p, "digest": d})).collect::<Vec<_>>()
            },
            "signatures": [{
                "alg": "ed25519",
                "public_key": hex::encode(key.verifying_key().as_bytes()),
                "value": hex::encode(sig.to_bytes()),
            }],
        });

        std::fs::write(d.join(RECORD_PATH), record.to_string()).unwrap();
    }

    fn canonical(v: &Value) -> Vec<u8> {
        fn sorted(v: &Value) -> Value {
            match v {
                Value::Object(m) => {
                    let mut keys: Vec<&String> = m.keys().collect();
                    keys.sort();
                    let mut out = Map::new();
                    for k in keys {
                        out.insert(k.clone(), sorted(&m[k]));
                    }
                    Value::Object(out)
                }
                Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
                o => o.clone(),
            }
        }
        serde_json::to_vec(&sorted(v)).expect("JSON")
    }
}