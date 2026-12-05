//! BL2559: WPA-Enterprise (802.1X) connection settings.
//!
//! The dialog shows an EAP method dropdown (PEAP, TLS, TTLS) and only the fields the chosen method uses; [`visible_fields`] says which.
//! [`EapConfig::nm_settings`] is what is handed to NetworkManager (`AddAndActivateConnection`), and [`failure_message`] maps the
//! device state reason of a failed attempt to the text shown inline under the password field.
use std::{collections::BTreeMap, path::PathBuf};

/// Height of every field of the dialog, in logical pixels (the standard input height).
pub const FIELD_HEIGHT_PX: u32 = 36;
/// Shown in `danger` below the password field when the credentials were refused; the dialog stays open.
pub const AUTH_FAILED_MESSAGE: &str = "Authentication failed: invalid credentials";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EapMethod {
    Peap,
    Tls,
    Ttls,
}

impl EapMethod {
    /// The order of the dropdown.
    pub const ALL: [EapMethod; 3] = [EapMethod::Peap, EapMethod::Tls, EapMethod::Ttls];
    pub fn label(self) -> &'static str {
        match self {
            Self::Peap => "PEAP",
            Self::Tls => "TLS",
            Self::Ttls => "TTLS",
        }
    }
    /// The name wpa_supplicant and NetworkManager use.
    pub fn nm_name(self) -> &'static str {
        match self {
            Self::Peap => "peap",
            Self::Tls => "tls",
            Self::Ttls => "ttls",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Identity,
    AnonymousIdentity,
    Password,
    /// TTLS: the inner authentication (PAP, CHAP, MSCHAPv2).
    InnerAuthentication,
    CaCertificate,
    ClientCertificate,
    PrivateKey,
    PrivateKeyPassword,
}

/// TTLS: how the password is sent inside the tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InnerAuth {
    Pap,
    Chap,
    Mschapv2,
}

impl InnerAuth {
    pub const ALL: [InnerAuth; 3] = [InnerAuth::Pap, InnerAuth::Chap, InnerAuth::Mschapv2];
    pub fn label(self) -> &'static str {
        match self {
            Self::Pap => "PAP",
            Self::Chap => "CHAP",
            Self::Mschapv2 => "MSCHAPv2",
        }
    }
    pub fn nm_name(self) -> &'static str {
        match self {
            Self::Pap => "pap",
            Self::Chap => "chap",
            Self::Mschapv2 => "mschapv2",
        }
    }
}

/// The fields a method shows, top to bottom (network-flows.md 2.4, which is also the keyboard order after the method dropdown). PEAP and
/// TTLS log in with a password inside the tunnel (and may hide the real name in an anonymous outer identity); TLS authenticates with a
/// user certificate and key instead.
pub fn visible_fields(method: EapMethod) -> &'static [Field] {
    match method {
        EapMethod::Peap => &[Field::Identity, Field::Password, Field::AnonymousIdentity, Field::CaCertificate],
        EapMethod::Ttls => &[Field::Identity, Field::Password, Field::AnonymousIdentity, Field::InnerAuthentication, Field::CaCertificate],
        EapMethod::Tls => &[
            Field::Identity,
            Field::ClientCertificate,
            Field::PrivateKey,
            Field::PrivateKeyPassword,
            Field::CaCertificate,
        ],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingValue {
    Str(String),
    StrList(Vec<String>),
    Bytes(Vec<u8>),
}

pub type Settings = BTreeMap<&'static str, BTreeMap<&'static str, SettingValue>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EapConfig {
    pub method: EapMethod,
    pub identity: String,
    pub anonymous_identity: String,
    pub password: String,
    /// TTLS only.
    pub inner_auth: InnerAuth,
    pub ca_certificate: Option<PathBuf>,
    pub client_certificate: Option<PathBuf>,
    pub private_key: Option<PathBuf>,
    pub private_key_password: String,
}

impl EapConfig {
    pub fn new(method: EapMethod) -> Self {
        Self {
            method,
            identity: String::new(),
            anonymous_identity: String::new(),
            password: String::new(),
            inner_auth: InnerAuth::Mschapv2,
            ca_certificate: None,
            client_certificate: None,
            private_key: None,
            private_key_password: String::new(),
        }
    }

    /// What is missing or wrong, one entry per field, for the visible fields only. Empty means the form can be submitted.
    pub fn problems(&self) -> Vec<(Field, &'static str)> {
        let mut out = Vec::new();
        for f in visible_fields(self.method) {
            let problem = match f {
                Field::Identity if self.identity.trim().is_empty() => Some("Enter your identity"),
                Field::Password if self.password.is_empty() => Some("Enter your password"),
                Field::ClientCertificate if self.client_certificate.is_none() => Some("Choose a client certificate"),
                Field::PrivateKey if self.private_key.is_none() => Some("Choose a private key"),
                Field::CaCertificate if self.ca_certificate.as_ref().is_some_and(|p| !p.is_file()) => Some("The certificate file was not found"),
                Field::ClientCertificate if self.client_certificate.as_ref().is_some_and(|p| !p.is_file()) => {
                    Some("The certificate file was not found")
                }
                Field::PrivateKey if self.private_key.as_ref().is_some_and(|p| !p.is_file()) => Some("The key file was not found"),
                _ => None,
            };
            if let Some(p) = problem {
                out.push((*f, p));
            }
        }
        out
    }

    /// The NetworkManager connection settings for a Wi-Fi network of this name.
    pub fn nm_settings(&self, ssid: &str) -> Settings {
        let s = |v: &str| SettingValue::Str(v.to_string());
        let path = |p: &PathBuf| {
            // NetworkManager's path scheme: "file://" + the path + a terminating NUL.
            let mut b = format!("file://{}", p.display()).into_bytes();
            b.push(0);
            SettingValue::Bytes(b)
        };
        let mut connection = BTreeMap::new();
        connection.insert("id", s(ssid));
        connection.insert("type", s("802-11-wireless"));
        let mut wireless = BTreeMap::new();
        wireless.insert("ssid", SettingValue::Bytes(ssid.as_bytes().to_vec()));
        wireless.insert("mode", s("infrastructure"));
        let mut security = BTreeMap::new();
        security.insert("key-mgmt", s("wpa-eap"));
        let mut x = BTreeMap::new();
        x.insert("eap", SettingValue::StrList(vec![self.method.nm_name().to_string()]));
        x.insert("identity", s(self.identity.trim()));
        for f in visible_fields(self.method) {
            match f {
                Field::AnonymousIdentity if !self.anonymous_identity.trim().is_empty() => {
                    x.insert("anonymous-identity", s(self.anonymous_identity.trim()));
                }
                Field::Password => {
                    x.insert("password", s(&self.password));
                }
                Field::CaCertificate => {
                    if let Some(p) = &self.ca_certificate {
                        x.insert("ca-cert", path(p));
                    }
                }
                Field::ClientCertificate => {
                    if let Some(p) = &self.client_certificate {
                        x.insert("client-cert", path(p));
                    }
                }
                Field::PrivateKey => {
                    if let Some(p) = &self.private_key {
                        x.insert("private-key", path(p));
                    }
                }
                Field::PrivateKeyPassword => {
                    x.insert("private-key-password", s(&self.private_key_password));
                }
                _ => {}
            }
        }
        match self.method {
            EapMethod::Peap => {
                x.insert("phase2-auth", s("mschapv2"));
            }
            EapMethod::Ttls => {
                x.insert("phase2-auth", s(self.inner_auth.nm_name()));
            }
            EapMethod::Tls => {}
        }
        let mut all = Settings::new();
        all.insert("connection", connection);
        all.insert("802-11-wireless", wireless);
        all.insert("802-11-wireless-security", security);
        all.insert("802-1x", x);
        all
    }
}

/// The text for a failed attempt, from NetworkManager's device state reason: NO_SECRETS (7), SUPPLICANT_DISCONNECT (8) and
/// SUPPLICANT_FAILED (10) are what a refused login ends with. Other reasons (no signal, timeout of the access point) are not the
/// user's credentials and get no inline message from here.
pub fn failure_message(state_reason: u32) -> Option<&'static str> {
    matches!(state_reason, 7 | 8 | 10).then_some(AUTH_FAILED_MESSAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2559_the_dropdown_offers_peap_tls_ttls_and_the_fields_follow_the_method() {
        assert_eq!(EapMethod::ALL.map(EapMethod::label), ["PEAP", "TLS", "TTLS"]);
        assert!(visible_fields(EapMethod::Peap).contains(&Field::Password));
        assert!(visible_fields(EapMethod::Ttls).contains(&Field::AnonymousIdentity));
        let tls = visible_fields(EapMethod::Tls);
        assert!(!tls.contains(&Field::Password) && !tls.contains(&Field::AnonymousIdentity));
        assert!(tls.contains(&Field::ClientCertificate) && tls.contains(&Field::PrivateKey) && tls.contains(&Field::PrivateKeyPassword));
        // the order of network-flows.md 2.4
        assert_eq!(visible_fields(EapMethod::Peap), [Field::Identity, Field::Password, Field::AnonymousIdentity, Field::CaCertificate]);
        assert_eq!(
            visible_fields(EapMethod::Ttls),
            [Field::Identity, Field::Password, Field::AnonymousIdentity, Field::InnerAuthentication, Field::CaCertificate]
        );
        assert_eq!(
            visible_fields(EapMethod::Tls),
            [Field::Identity, Field::ClientCertificate, Field::PrivateKey, Field::PrivateKeyPassword, Field::CaCertificate]
        );
        assert!(!visible_fields(EapMethod::Peap).contains(&Field::InnerAuthentication), "only TTLS asks for the inner authentication");
        assert_eq!(InnerAuth::ALL.map(InnerAuth::label), ["PAP", "CHAP", "MSCHAPv2"]);
        for m in EapMethod::ALL {
            assert!(visible_fields(m).contains(&Field::Identity) && visible_fields(m).contains(&Field::CaCertificate), "{m:?}");
        }
        assert_eq!(FIELD_HEIGHT_PX, 36);
    }

    #[test]
    fn bl2559_only_visible_fields_are_checked() {
        let mut c = EapConfig::new(EapMethod::Peap);
        assert_eq!(c.problems().iter().map(|p| p.0).collect::<Vec<_>>(), [Field::Identity, Field::Password]);
        c.identity = "alice@example.org".into();
        c.password = "pw".into();
        assert!(c.problems().is_empty(), "a CA certificate is optional");
        c.ca_certificate = Some("/nonexistent/ca.pem".into());
        assert_eq!(c.problems(), [(Field::CaCertificate, "The certificate file was not found")]);
        let mut t = EapConfig::new(EapMethod::Tls);
        t.identity = "alice".into();
        assert_eq!(t.problems().iter().map(|p| p.0).collect::<Vec<_>>(), [Field::ClientCertificate, Field::PrivateKey]);
        t.password = "ignored".into();
        assert!(!t.problems().iter().any(|p| p.0 == Field::Password), "TLS has no password field");
    }

    #[test]
    fn bl2559_peap_settings_carry_the_password_and_the_tunnel_login() {
        let dir = tempfile::tempdir().unwrap();
        let ca = dir.path().join("ca.pem");
        std::fs::write(&ca, "x").unwrap();
        let mut c = EapConfig::new(EapMethod::Peap);
        c.identity = " alice ".into();
        c.anonymous_identity = "anonymous@example.org".into();
        c.password = "secret".into();
        c.ca_certificate = Some(ca.clone());
        let s = c.nm_settings("Corp");
        let x = &s["802-1x"];
        assert_eq!(x["eap"], SettingValue::StrList(vec!["peap".into()]));
        assert_eq!(x["identity"], SettingValue::Str("alice".into()));
        assert_eq!(x["anonymous-identity"], SettingValue::Str("anonymous@example.org".into()));
        assert_eq!(x["password"], SettingValue::Str("secret".into()));
        assert_eq!(x["phase2-auth"], SettingValue::Str("mschapv2".into()));
        let SettingValue::Bytes(b) = &x["ca-cert"] else { panic!() };
        assert!(b.starts_with(b"file://") && b.ends_with(&[0]) && String::from_utf8_lossy(b).contains("ca.pem"));
        assert_eq!(s["802-11-wireless-security"]["key-mgmt"], SettingValue::Str("wpa-eap".into()));
        assert_eq!(s["802-11-wireless"]["ssid"], SettingValue::Bytes(b"Corp".to_vec()));
    }

    #[test]
    fn bl2559_ttls_settings_carry_the_chosen_inner_authentication() {
        let mut c = EapConfig::new(EapMethod::Ttls);
        c.identity = "a".into();
        c.password = "p".into();
        for inner in InnerAuth::ALL {
            c.inner_auth = inner;
            assert_eq!(c.nm_settings("N")["802-1x"]["phase2-auth"], SettingValue::Str(inner.nm_name().into()));
        }
        assert_eq!(c.nm_settings("N")["802-1x"]["eap"], SettingValue::StrList(vec!["ttls".into()]));
    }

    #[test]
    fn bl2559_tls_settings_have_certificate_and_key_and_no_password_or_phase2() {
        let dir = tempfile::tempdir().unwrap();
        let (cert, key) = (dir.path().join("c.pem"), dir.path().join("k.pem"));
        std::fs::write(&cert, "x").unwrap();
        std::fs::write(&key, "x").unwrap();
        let mut c = EapConfig::new(EapMethod::Tls);
        c.identity = "alice".into();
        c.password = "must-not-leak".into();
        c.client_certificate = Some(cert);
        c.private_key = Some(key);
        c.private_key_password = "kp".into();
        assert!(c.problems().is_empty());
        let x = &c.nm_settings("Corp")["802-1x"];
        assert_eq!(x["eap"], SettingValue::StrList(vec!["tls".into()]));
        assert!(!x.contains_key("password") && !x.contains_key("phase2-auth") && !x.contains_key("anonymous-identity"));
        assert!(x.contains_key("client-cert") && x.contains_key("private-key"));
        assert_eq!(x["private-key-password"], SettingValue::Str("kp".into()));
    }

    #[test]
    fn bl2559_a_refused_login_has_the_inline_message_other_reasons_do_not() {
        assert_eq!(AUTH_FAILED_MESSAGE, "Authentication failed: invalid credentials");
        for r in [7, 8, 10] {
            assert_eq!(failure_message(r), Some(AUTH_FAILED_MESSAGE));
        }
        for r in [0, 1, 11, 53] {
            assert_eq!(failure_message(r), None);
        }
    }
}
