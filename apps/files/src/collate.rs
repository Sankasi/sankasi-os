//! BL1767: locale-aware ordering of file names. Under a real locale (sv_SE, de_DE, ...) names compare with the ICU collation
//! rules of that locale: case-insensitive, accents handled the locale's way (in Swedish a-umlaut sorts after z, in German
//! next to a), and digit runs compare as numbers (file2 before file10). The C and POSIX locales keep plain
//! case-folded order, as before.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use icu_collator::{Collator, CollatorOptions, Numeric, Strength};
use icu_locid::Locale;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

pub struct Collation {
    icu: Option<Collator>,
    pub tag: String,
}

/// "sv_SE.UTF-8" -> "sv-SE"; C, POSIX and an unset locale -> None.
pub fn tag_of(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next().unwrap_or("").trim();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return None;
    }
    Some(base.replace('_', "-"))
}

/// The collation locale in effect: LC_ALL, then LC_COLLATE, then LANG.
pub fn locale_from_env() -> Option<String> {
    for var in ["LC_ALL", "LC_COLLATE", "LANG"] {
        if let Ok(v) = crate::tenv::var(var) {
            if !v.is_empty() {
                return tag_of(&v);
            }
        }
    }
    None
}

impl Collation {
    pub fn for_tag(tag: Option<&str>) -> Collation {
        let icu = tag.and_then(|t| {
            let locale: Locale = t.parse().ok()?;
            let mut options = CollatorOptions::new();
            options.strength = Some(Strength::Secondary); // case-insensitive, accent-aware
            options.numeric = Some(Numeric::On); // file2 before file10
            Collator::try_new(&locale.into(), options).ok()
        });
        Collation { icu, tag: tag.unwrap_or("C").to_string() }
    }

    pub fn is_icu(&self) -> bool {
        self.icu.is_some()
    }

    /// Order two names. Ties (names that differ only in case) fall back to the plain order so the result is total.
    pub fn compare(&self, a: &str, b: &str) -> Ordering {
        match &self.icu {
            Some(c) => c.compare(a, b).then_with(|| a.cmp(b)),
            None => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
        }
    }
}

thread_local! {
    static CACHE: RefCell<Option<(Option<String>, Rc<Collation>)>> = const { RefCell::new(None) };
}

/// The collation for the current environment (built once per locale, per thread).
pub fn current() -> Rc<Collation> {
    let tag = locale_from_env();
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((t, col)) = c.as_ref() {
            if *t == tag {
                return col.clone();
            }
        }
        let col = Rc::new(Collation::for_tag(tag.as_deref()));
        *c = Some((tag, col.clone()));
        col
    })
}

/// Folders first, then by name in the current locale.
pub fn cmp_entries(a: &crate::model::Entry, b: &crate::model::Entry, col: &Collation) -> Ordering {
    b.is_dir.cmp(&a.is_dir).then_with(|| col.compare(&a.name, &b.name))
}
