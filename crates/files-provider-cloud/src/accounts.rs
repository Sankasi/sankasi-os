//! Online accounts for cloud storage: the server URL, the user and an app password. The password is kept only in the secret
//! service (never in the config file, the cache or a log); the config holds the URL and the user.

use crate::dav::{Client, DavError};
use crate::provider::{Account, CloudProvider};
use std::path::{Path, PathBuf};

pub trait SecretStore {
    fn store(&self, account_id: &str, user: &str, secret: &str) -> Result<(), String>;
    fn lookup(&self, account_id: &str, user: &str) -> Option<String>;
    fn delete(&self, account_id: &str, user: &str);
}

/// libsecret through `secret-tool`: the secret goes in on stdin, never on the command line.
pub struct SecretTool;

impl SecretStore for SecretTool {
    fn store(&self, id: &str, user: &str, secret: &str) -> Result<(), String> {
        use std::io::Write;
        let mut c = std::process::Command::new("secret-tool")
            .args(["store", "--label", &format!("Cloud account {user} ({id})"), "application", "sankasi-cloud", "account", id, "user", user])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("The secret service is not available: {e}"))?;
        c.stdin.take().ok_or("no stdin")?.write_all(secret.as_bytes()).map_err(|e| e.to_string())?;
        if c.wait().map_err(|e| e.to_string())?.success() { Ok(()) } else { Err("The secret service refused to store the password.".into()) }
    }
    fn lookup(&self, id: &str, user: &str) -> Option<String> {
        let o = std::process::Command::new("secret-tool").args(["lookup", "application", "sankasi-cloud", "account", id, "user", user]).output().ok()?;
        (o.status.success() && !o.stdout.is_empty()).then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    }
    fn delete(&self, id: &str, user: &str) {
        let _ = std::process::Command::new("secret-tool").args(["clear", "application", "sankasi-cloud", "account", id, "user", user]).status();
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    InvalidUrl,
    /// The server did not accept the user name or password.
    Auth,
    Unreachable(String),
    Duplicate,
    Secret(String),
}

impl AddError {
    /// The named error the form shows.
    pub fn message(&self) -> String {
        match self {
            AddError::InvalidUrl => "Enter the server address, for example https://cloud.example.org/remote.php/dav/files/you".into(),
            AddError::Auth => "The server did not accept the user name or app password.".into(),
            AddError::Unreachable(e) => format!("Could not reach the server: {e}"),
            AddError::Duplicate => "This account is already added.".into(),
            AddError::Secret(e) => e.clone(),
        }
    }
}

pub struct Accounts {
    pub config: PathBuf,
    pub cache_root: PathBuf,
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var(var).ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(fallback))
}

pub fn account_id(url: &str, user: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").replace(':', "-");
    format!("{user}@{host}")
}

impl Accounts {
    /// The user's config and cache: `~/.config/sankasi/cloud-accounts.json` and `~/.cache/sankasi/cloud`.
    pub fn standard(config_dir: Option<&Path>, cache_dir: Option<&Path>) -> Accounts {
        let config = config_dir.map(Path::to_path_buf).unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config")).join("sankasi/cloud-accounts.json");
        let cache_root = cache_dir.map(Path::to_path_buf).unwrap_or_else(|| xdg("XDG_CACHE_HOME", ".cache")).join("sankasi/cloud");
        Accounts { config, cache_root }
    }

    pub fn list(&self) -> Vec<Account> {
        let v: serde_json::Value = std::fs::read_to_string(&self.config).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
        v["accounts"].as_array().map(|a| a.iter().filter_map(|x| Some(Account { id: x["id"].as_str()?.into(), url: x["url"].as_str()?.into(), user: x["user"].as_str()?.into() })).collect()).unwrap_or_default()
    }

    fn write(&self, list: &[Account]) -> std::io::Result<()> {
        if let Some(d) = self.config.parent() { std::fs::create_dir_all(d)?; }
        let v = serde_json::json!({"accounts": list.iter().map(|a| serde_json::json!({"id": a.id, "url": a.url, "user": a.user})).collect::<Vec<_>>()});
        std::fs::write(&self.config, serde_json::to_string_pretty(&v).unwrap_or_default())
    }

    pub fn cache_dir(&self, id: &str) -> PathBuf { self.cache_root.join(id) }

    /// Add an account: the server must accept the credentials (a PROPFIND on the root); only then are the secret stored in the
    /// secret service and the account written. A refusal saves nothing.
    pub fn add(&self, url: &str, user: &str, password: &str, secrets: &dyn SecretStore) -> Result<Account, AddError> {
        let url = url.trim().trim_end_matches('/').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) || user.trim().is_empty() {
            return Err(AddError::InvalidUrl);
        }
        let user = user.trim().to_string();
        let id = account_id(&url, &user);
        if self.list().iter().any(|a| a.id == id) { return Err(AddError::Duplicate); }
        match Client::new(&url, &user, password).propfind("", 0, None) {
            Ok(_) => {}
            Err(DavError::Auth) => return Err(AddError::Auth),
            Err(e) => return Err(AddError::Unreachable(e.message())),
        }
        secrets.store(&id, &user, password).map_err(AddError::Secret)?;
        let account = Account { id, url, user };
        let mut all = self.list();
        all.push(account.clone());
        if let Err(e) = self.write(&all) {
            secrets.delete(&account.id, &account.user);
            return Err(AddError::Secret(e.to_string()));
        }
        Ok(account)
    }

    /// Remove an account and its secret. The local cache goes only when `delete_cache` (the caller has asked the person).
    pub fn remove(&self, id: &str, delete_cache: bool, secrets: &dyn SecretStore) -> std::io::Result<()> {
        let all = self.list();
        if let Some(a) = all.iter().find(|a| a.id == id) {
            secrets.delete(&a.id, &a.user);
        }
        let rest: Vec<Account> = all.into_iter().filter(|a| a.id != id).collect();
        self.write(&rest)?;
        if delete_cache {
            let _ = std::fs::remove_dir_all(self.cache_dir(id));
        }
        Ok(())
    }

    /// The provider of a saved account, with its secret fetched from the secret service.
    pub fn provider(&self, a: &Account, secrets: &dyn SecretStore) -> Option<CloudProvider> {
        let pw = secrets.lookup(&a.id, &a.user)?;
        Some(CloudProvider::new(a.clone(), pw.trim_end_matches('\n'), self.cache_dir(&a.id)))
    }
}
