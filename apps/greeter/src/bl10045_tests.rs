//! BL10045: the hint written in the installer is said after a wrong password.
use crate::login::{password_hint, with_hint, INCORRECT_PASSWORD_MSG};

#[test]
fn the_hint_comes_with_the_error_and_only_from_its_own_file() {
    let dir = std::env::temp_dir().join(format!("bl10045-hints-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ann"), "the usual\u{7}\nsecond line").unwrap();
    assert_eq!(password_hint(&dir, "ann"), "the usual");
    assert_eq!(with_hint(INCORRECT_PASSWORD_MSG, &password_hint(&dir, "ann")), "Incorrect password. Hint: the usual");
    assert_eq!(with_hint(INCORRECT_PASSWORD_MSG, &password_hint(&dir, "bob")), INCORRECT_PASSWORD_MSG);
    for bad in ["", "../ann", "/etc/passwd", ".."] {
        assert_eq!(password_hint(&dir, bad), "");
    }
    std::fs::write(dir.join("ann"), "x".repeat(400)).unwrap();
    assert_eq!(password_hint(&dir, "ann").len(), 60, "one short line");
    std::fs::remove_dir_all(&dir).unwrap();
}
