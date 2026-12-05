//! BL1937: Online Accounts against the WebDAV fixture and a fake secret service.
use super::*;
use crate::pane_clicks::{click, open, redraw};
use sankasi_files_cloud::fixture::Fixture;
use sankasi_files_cloud::SecretStore;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct FakeSecrets(RefCell<Vec<(String, String, String)>>);
impl SecretStore for FakeSecrets {
    fn store(&self, id: &str, user: &str, secret: &str) -> Result<(), String> {
        self.0.borrow_mut().push((id.into(), user.into(), secret.into()));
        Ok(())
    }
    fn lookup(&self, id: &str, user: &str) -> Option<String> {
        self.0.borrow().iter().find(|(i, u, _)| i == id && u == user).map(|t| t.2.clone())
    }
    fn delete(&self, id: &str, user: &str) {
        self.0.borrow_mut().retain(|(i, u, _)| !(i == id && u == user));
    }
}

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

fn type_into(s: &mut crate::state::SettingsState, i: u8, text: &str) {
    assert!(click(s, &Act::OnlineField(i)));
    s.input_text(text);
}

#[test]
fn bl1937_a_valid_account_is_saved_with_the_secret_only_in_the_secret_service_and_a_wrong_password_saves_nothing() {
    let fx = Fixture::start();
    let fake = Rc::new(FakeSecrets::default());
    online_accounts::set_secrets(Some(fake.clone()));
    online_accounts::reset();
    let home = crate::tenv::var("HOME").unwrap();
    let mut s = open("Users");
    assert!(click(&mut s, &Act::OnlineAdd), "the pane offers Add online account");
    redraw(&s);
    assert!(acts().contains(&Act::OnlineSubmit) && acts().contains(&Act::OnlineCancel));

    // a wrong password: a named error, nothing saved
    type_into(&mut s, 0, &fx.url);
    type_into(&mut s, 1, &fx.user);
    type_into(&mut s, 2, "not-the-password");
    assert!(click(&mut s, &Act::OnlineSubmit));
    let err = online_accounts::form().expect("the form stays open").error.expect("a named error");
    assert!(err.contains("did not accept the user name or app password"), "{err}");
    assert!(online_accounts::accounts().list().is_empty(), "nothing was saved");
    assert!(fake.0.borrow().is_empty(), "and nothing is in the secret service");
    redraw(&s);

    // the right one
    for _ in 0..16 { s.edit_key(14); } // clear the wrong password (Backspace in the focused field)
    s.input_text(&fx.password);
    assert!(click(&mut s, &Act::OnlineSubmit));
    assert!(online_accounts::form().is_none(), "the form closed");
    let saved = online_accounts::accounts().list();
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].user.as_str(), saved[0].url.as_str()), ("ana", fx.url.as_str()));
    // the secret is in the secret service, and in no file the account owns
    assert_eq!(fake.lookup(&saved[0].id, "ana").as_deref(), Some(fx.password.as_str()));
    let cfg = std::fs::read_to_string(&online_accounts::accounts().config).unwrap();
    assert!(!cfg.contains(&fx.password), "never in the config");
    fn scan(dir: &std::path::Path, secret: &str) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { scan(&p, secret); } else if let Ok(t) = std::fs::read_to_string(&p) { assert!(!t.contains(secret), "the secret is in {}", p.display()); }
            }
        }
    }
    scan(std::path::Path::new(&home), &fx.password);
    redraw(&s);
    assert!(acts().contains(&Act::OnlineRemoveAsk(saved[0].id.clone())), "the account is listed with Remove");
    online_accounts::set_secrets(None);
    online_accounts::reset();
}

#[test]
fn bl1937_remove_asks_before_deleting_the_cache() {
    let fx = Fixture::start();
    let fake = Rc::new(FakeSecrets::default());
    online_accounts::set_secrets(Some(fake.clone()));
    online_accounts::reset();
    let acct = online_accounts::accounts().add(&fx.url, &fx.user, &fx.password, &*fake).unwrap();
    let cache = online_accounts::accounts().cache_dir(&acct.id);
    std::fs::create_dir_all(cache.join("tree/docs")).unwrap();
    std::fs::write(cache.join("tree/docs/kept.txt"), b"downloaded").unwrap();
    let mut s = open("Users");
    assert!(click(&mut s, &Act::OnlineRemoveAsk(acct.id.clone())));
    redraw(&s);
    assert!(acts().contains(&Act::OnlineRemove(acct.id.clone(), true)) && acts().contains(&Act::OnlineRemove(acct.id.clone(), false)) && acts().contains(&Act::OnlineCancel), "the question offers the choice");
    assert!(cache.join("tree/docs/kept.txt").exists(), "asking deletes nothing");
    // Cancel changes nothing
    assert!(click(&mut s, &Act::OnlineCancel));
    assert_eq!(online_accounts::accounts().list().len(), 1);
    redraw(&s);
    // remove, keep the files
    assert!(click(&mut s, &Act::OnlineRemoveAsk(acct.id.clone())));
    redraw(&s);
    assert!(click(&mut s, &Act::OnlineRemove(acct.id.clone(), false)));
    redraw(&s);
    assert!(online_accounts::accounts().list().is_empty());
    assert!(fake.lookup(&acct.id, "ana").is_none(), "the secret is gone");
    assert!(cache.join("tree/docs/kept.txt").exists(), "the cache stays when the person said keep it");
    // and with confirmation the cache directory is deleted
    let acct = online_accounts::accounts().add(&fx.url, &fx.user, &fx.password, &*fake).unwrap();
    redraw(&s);
    assert!(click(&mut s, &Act::OnlineRemoveAsk(acct.id.clone())));
    redraw(&s);
    assert!(click(&mut s, &Act::OnlineRemove(acct.id.clone(), true)));
    assert!(!cache.exists(), "Remove with confirmation deletes the cache directory");
    online_accounts::set_secrets(None);
    online_accounts::reset();
}
