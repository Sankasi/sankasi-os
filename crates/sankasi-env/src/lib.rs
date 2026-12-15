//! Sankasi OS reads its environment variables as `SANKASI_*`. Until every installed system, script and unit has moved
//! over, the legacy `CIYORA_*` spelling of the same variable is still honoured as a fallback: `SANKASI_X` wins when set,
//! else `CIYORA_X` is used. Any other name is read unchanged, so this is a drop-in for `std::env::var`/`var_os`.

use std::ffi::OsString;

pub mod keylog;
pub mod legacy;
pub mod migrate;
pub use migrate::migrate_user_dirs;

/// Current prefix of the project's variables.
pub const PREFIX: &str = "SANKASI_";
/// Legacy prefix still accepted as a fallback.
pub const LEGACY_PREFIX: &str = legacy::ENV_PREFIX;

/// `SANKASI_X` -> `Some("CIYORA_X")`; any other name -> `None`.
pub fn legacy_name(name: &str) -> Option<String> {
    name.strip_prefix(PREFIX).filter(|rest| !rest.is_empty()).map(|rest| format!("{LEGACY_PREFIX}{rest}"))
}

/// Like `std::env::var_os`, with the legacy fallback for `SANKASI_*` names.
pub fn var_os(name: &str) -> Option<OsString> {
    std::env::var_os(name).or_else(|| legacy_name(name).and_then(std::env::var_os))
}

/// Like `std::env::var`, with the legacy fallback for `SANKASI_*` names. A set but non-Unicode `SANKASI_X` is an error,
/// as with `std::env::var`; only an unset one falls back.
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    match std::env::var(name) {
        Err(std::env::VarError::NotPresent) => match legacy_name(name) {
            Some(old) => std::env::var(old),
            None => Err(std::env::VarError::NotPresent),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // the process environment is global: these tests take turns
    static ENV: Mutex<()> = Mutex::new(());

    #[test]
    fn the_legacy_name_of_a_sankasi_variable() {
        assert_eq!(legacy_name("SANKASI_GPU").as_deref(), Some("CIYORA_GPU"));
        assert_eq!(legacy_name("SANKASI_"), None);
        assert_eq!(legacy_name("HOME"), None);
        assert_eq!(legacy_name("CIYORA_GPU"), None);
    }

    #[test]
    fn the_new_name_is_read() {
        let _g = ENV.lock().unwrap();
        std::env::remove_var("CIYORA_ENVTEST_A");
        std::env::set_var("SANKASI_ENVTEST_A", "new");
        assert_eq!(var("SANKASI_ENVTEST_A").unwrap(), "new");
        assert_eq!(var_os("SANKASI_ENVTEST_A").unwrap(), "new");
        std::env::remove_var("SANKASI_ENVTEST_A");
    }

    #[test]
    fn the_old_name_still_works_when_the_new_one_is_unset() {
        let _g = ENV.lock().unwrap();
        std::env::remove_var("SANKASI_ENVTEST_B");
        std::env::set_var("CIYORA_ENVTEST_B", "old");
        assert_eq!(var("SANKASI_ENVTEST_B").unwrap(), "old");
        assert_eq!(var_os("SANKASI_ENVTEST_B").unwrap(), "old");
        std::env::remove_var("CIYORA_ENVTEST_B");
    }

    #[test]
    fn the_new_name_wins_over_the_old_one() {
        let _g = ENV.lock().unwrap();
        std::env::set_var("SANKASI_ENVTEST_C", "new");
        std::env::set_var("CIYORA_ENVTEST_C", "old");
        assert_eq!(var("SANKASI_ENVTEST_C").unwrap(), "new");
        assert_eq!(var_os("SANKASI_ENVTEST_C").unwrap(), "new");
        // an empty new value is still "set" and wins, as with std::env
        std::env::set_var("SANKASI_ENVTEST_C", "");
        assert_eq!(var("SANKASI_ENVTEST_C").unwrap(), "");
        std::env::remove_var("SANKASI_ENVTEST_C");
        std::env::remove_var("CIYORA_ENVTEST_C");
    }

    #[test]
    fn neither_name_set_is_not_present() {
        let _g = ENV.lock().unwrap();
        std::env::remove_var("SANKASI_ENVTEST_D");
        std::env::remove_var("CIYORA_ENVTEST_D");
        assert_eq!(var("SANKASI_ENVTEST_D"), Err(std::env::VarError::NotPresent));
        assert!(var_os("SANKASI_ENVTEST_D").is_none());
    }

    #[test]
    fn other_names_pass_through_unchanged() {
        let _g = ENV.lock().unwrap();
        std::env::set_var("ENVTEST_PLAIN_E", "x");
        assert_eq!(var("ENVTEST_PLAIN_E").unwrap(), "x");
        std::env::remove_var("ENVTEST_PLAIN_E");
        assert!(var_os("ENVTEST_PLAIN_E").is_none());
        // a legacy name asked for directly is read as it is, with no reverse mapping
        std::env::set_var("CIYORA_ENVTEST_F", "old");
        assert_eq!(var("CIYORA_ENVTEST_F").unwrap(), "old");
        std::env::remove_var("CIYORA_ENVTEST_F");
    }
}
