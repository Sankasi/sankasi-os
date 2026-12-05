//! BL2217: is an app's AppStream licence free software? Read from the SPDX expression in `<project_license>`; an unspecified or
//! unrecognised licence is Unknown, never assumed free. Free means every term the person must accept is a known free licence (for
//! `A OR B` one free alternative is enough, for `A AND B` all must be).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Licence {
    Free,
    Proprietary,
    Unknown,
}

const FREE_PREFIXES: &[&str] = &[
    "GPL-", "LGPL-", "AGPL-", "BSD-2-Clause", "BSD-3-Clause", "BSD-4-Clause", "Apache-", "MPL-", "EPL-", "EUPL-", "Artistic-", "CC-BY-", "CC-BY-SA-", "OFL-", "AFL-", "LPPL-",
];
const FREE_EXACT: &[&str] = &[
    "GPL", "LGPL", "AGPL", "MIT", "MIT-0", "ISC", "Zlib", "Unlicense", "CC0-1.0", "BSL-1.0", "PSF-2.0", "Python-2.0", "X11", "HPND", "WTFPL", "FSFAP", "Vim", "libpng-2.0", "BSD",
];

fn term(t: &str) -> Licence {
    // "GPL-2.0-or-later WITH Classpath-exception-2.0" is the licence before WITH; "GPL-2.0+" the licence before "+"
    let id = t.split(" WITH ").next().unwrap_or(t).trim().trim_end_matches('+');
    let lower = id.to_ascii_lowercase();
    if lower.contains("proprietary") || lower.contains("commercial") || lower == "licenseref-eula" {
        Licence::Proprietary
    } else if FREE_EXACT.contains(&id) || FREE_PREFIXES.iter().any(|p| id.starts_with(p)) {
        Licence::Free
    } else {
        Licence::Unknown
    }
}

/// The status of an SPDX licence expression ("" and "NOASSERTION" are Unknown).
pub fn classify(expr: &str) -> Licence {
    let e = expr.trim();
    if e.is_empty() || e.eq_ignore_ascii_case("NOASSERTION") {
        return Licence::Unknown;
    }
    let flat = e.replace(['(', ')'], " ");
    let alternatives: Vec<Licence> = flat
        .split(" OR ")
        .map(|alt| {
            let terms: Vec<Licence> = alt.split(" AND ").map(|t| term(t.trim())).collect();
            if terms.contains(&Licence::Proprietary) {
                Licence::Proprietary
            } else if terms.contains(&Licence::Unknown) {
                Licence::Unknown
            } else {
                Licence::Free
            }
        })
        .collect();
    if alternatives.contains(&Licence::Free) {
        Licence::Free
    } else if alternatives.contains(&Licence::Unknown) {
        Licence::Unknown
    } else {
        Licence::Proprietary
    }
}

/// The licence line of an app page: the expression and what it means.
pub fn label(expr: &str) -> String {
    let status = match classify(expr) {
        Licence::Free => "Free software",
        Licence::Proprietary => "Proprietary",
        Licence::Unknown => return if expr.trim().is_empty() || expr.trim().eq_ignore_ascii_case("NOASSERTION") { "Licence unknown".into() } else { format!("{} (licence unknown)", expr.trim()) },
    };
    format!("{} \u{00B7} {status}", expr.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spdx_expressions_are_free_proprietary_or_unknown() {
        for free in ["GPL-3.0-or-later", "GPL-2.0+", "MIT", "MPL-2.0 OR GPL-2.0-only", "GPL-2.0-or-later WITH Classpath-exception-2.0", "(MIT AND BSD-3-Clause)"] {
            assert_eq!(classify(free), Licence::Free, "{free}");
        }
        for prop in ["LicenseRef-proprietary", "LicenseRef-proprietary=https://x.example/eula", "LicenseRef-commercial"] {
            assert_eq!(classify(prop), Licence::Proprietary, "{prop}");
        }
        for unknown in ["", "  ", "NOASSERTION", "LicenseRef-Made-Up", "MIT AND LicenseRef-Made-Up"] {
            assert_eq!(classify(unknown), Licence::Unknown, "{unknown:?}");
        }
        assert_eq!(classify("MIT AND LicenseRef-proprietary"), Licence::Proprietary);
        assert_eq!(classify("LicenseRef-proprietary OR MIT"), Licence::Free);
    }
}
