//! BL9606 (topbar/app-name-only, design review 13 Dec 7:51 PM + 7:53 PM update): the top bar's title is the focused
//! app's name and, when the window has one of its own, the window title after it — "Files  Documents",
//! "Settings  Display", "Terminal  ~/sankasi-os". Never "Sankasi OS": not on the desktop (nothing is shown),
//! not appended to the app name (the old "<App> — Sankasi OS"), not kept from a .desktop file or a window title
//! that carried it, and not repeated when the window title starts with the app's own name.
//!
//! The title the bar draws is `State::centre_title_on` — which picks the app name and the window title (BL4246 /
//! BL9669 rules) and composes them with `join_app_and_window_title`. The painter (`draw.rs
//! draw_centre_title_two_part`) renders the app name semibold and the window title regular, dropping the title
//! first when the bar is crowded. The name-only formatter `build_centre_title` is unit-tested in state.rs.

use crate::state::{build_centre_title, join_app_and_window_title};

const DASH: char = '\u{2014}';

/// The owner's examples: the app's name from its .desktop entry, then the window's own title.
#[test]
fn bl9606_app_name_then_window_title() {
    let cases: &[(&str, &str, &str)] = &[
        ("Settings", "Display", "Settings — Display"),
        ("Terminal", "~/sankasi-os", "Terminal — ~/sankasi-os"),
        ("Files", "Documents", "Files — Documents"),
    ];
    for (app, win, expected) in cases {
        let title = join_app_and_window_title(app, win);
        assert_eq!(title, *expected, "app '{app}' with window '{win}'");
        assert!(!title.contains("Sankasi OS"));
        // The bar layout splits the title back into the two parts it paints (bar.rs CentreTitle).
        let (a, w) = title.split_once(&format!(" {DASH} ")).expect("two parts separated by ' — '");
        assert_eq!((a, w), (*app, *win));
    }
}

/// The window carries no title of its own: the bar shows just the app's name.
#[test]
fn bl9606_app_name_alone_when_the_window_has_no_title() {
    assert_eq!(join_app_and_window_title("Settings", ""), "Settings");
    assert_eq!(join_app_and_window_title("Settings", "   "), "Settings");
}

/// Nothing is shown on the desktop: no app focused means no title at all.
#[test]
fn bl9606_desktop_shows_nothing() {
    assert_eq!(join_app_and_window_title("", "Documents"), "");
    assert_eq!(join_app_and_window_title("", ""), "");
}

/// A window title that arrives with " - Sankasi OS" or " — Sankasi OS" appended (older toolkits, .desktop
/// files that appended it) never puts the brand back into the bar.
#[test]
fn bl9606_brand_suffix_is_stripped_from_app_name_and_window_title() {
    assert_eq!(join_app_and_window_title("Files — Sankasi OS", "Notes.txt - Sankasi OS"), "Files — Notes.txt");
    assert_eq!(join_app_and_window_title("Files - Sankasi OS", "Notes.txt — Sankasi OS"), "Files — Notes.txt");
    assert_eq!(join_app_and_window_title("Terminal", "Terminal — Sankasi OS"), "Terminal");
}

/// A window title that repeats the app's name is not drawn twice (BL9669), but a title with the
/// app's name followed by a document is kept from the document on.
#[test]
fn bl9606_repeated_app_name_is_not_duplicated() {
    assert_eq!(join_app_and_window_title("Camera", "Camera — Camera"), "Camera");
    assert_eq!(join_app_and_window_title("Camera", "Camera - Camera"), "Camera");
    assert_eq!(join_app_and_window_title("Camera", "Camera — Photo.jpg"), "Camera — Photo.jpg");
    assert_eq!(join_app_and_window_title("Files", "Documents"), "Files — Documents");
}

/// The name-only formatter (`build_centre_title`) and the composer agree: neither adds nor keeps "Sankasi OS".
#[test]
fn bl9606_name_formatter_never_adds_the_brand() {
    assert_eq!(build_centre_title(""), "");
    assert_eq!(build_centre_title("  "), "");
    assert_eq!(build_centre_title("  Files  "), "Files");
    assert_eq!(build_centre_title("Terminal — Sankasi OS"), "Terminal");
    assert_eq!(build_centre_title("Terminal - Sankasi OS"), "Terminal");
    assert_eq!(build_centre_title("my-app — editor"), "my-app — editor");
    // The composer strips the brand from either half the same way.
    assert_eq!(join_app_and_window_title("Files — Sankasi OS", ""), "Files");
}
