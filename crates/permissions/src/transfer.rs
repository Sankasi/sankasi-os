//! F12: what may cross between apps on the clipboard and by drag. A pure table, so the compositor (which enforces it,
//! seat/selection in `wayland_socket.rs`), the hosts and the tests all use one answer.
//!
//! The label comes from the app that offered the data, which marks it with a MIME type. A source can only mark its
//! own data, so a hostile source gains nothing; the label protects data from the targets.
//!
//! The rules, first match wins:
//! 1. An app reads its own data.
//! 2. Nothing is read by an app that does not have the keyboard focus, and no drop lands without a drag the person
//!    is making with the pointer. So there is no reading in the background.
//! 3. The history keeps public data only.
//! 4. The primary selection (select to copy, middle click to paste) moves silently, so it carries public data only
//!    and never reaches a sandboxed app.
//! 5. Secret data reaches the desktop's own surfaces. On the clipboard it also reaches an unsandboxed app the person
//!    pasted into; a drag of it goes nowhere else.
//! 6. Classified data never reaches a sandboxed app.
//! 7. Otherwise it may cross.
//!
//! B11 adds two ways out, ahead of those rules, because data leaves the desktop through them and no target asked:
//! - **Screen share** (a screenshot, a recording, a remote session): only public data shows, whoever owns it.
//! - **An AI model:** marked data goes to an on-device model only. `target` is `Platform` for one on this machine, and
//!   anything else is treated as off it.
//!
//! [`label_of_text`] is what content says of itself when nobody marked it: the same answer as the DLP engine
//! (`platform/trust-suite/src/dlp.rs`) on what both know, with the check digits a pattern alone cannot see, and no
//! dependency, so anything that links this table can ask.

/// How sensitive the offered data is. Ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Label {
    Public,
    Classified,
    Secret,
}

impl Label {
    pub fn from_name(s: &str) -> Option<Label> {
        match s {
            "public" => Some(Label::Public),
            "classified" => Some(Label::Classified),
            "secret" => Some(Label::Secret),
            _ => None,
        }
    }
}

/// How far the receiving client is trusted. Ordered. Proven below the app: `Platform` by the connection the compositor
/// handed over, `Sandboxed` by the client's user namespace. It is never what a client says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trust {
    Sandboxed,
    Host,
    Platform,
}

impl Trust {
    pub fn from_name(s: &str) -> Option<Trust> {
        match s {
            "sandboxed" => Some(Trust::Sandboxed),
            "host" => Some(Trust::Host),
            "platform" => Some(Trust::Platform),
            _ => None,
        }
    }
}

/// The way the data would travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Clipboard,
    Primary,
    Drag,
    History,
    ScreenShare,
    Ai,
}

impl Channel {
    pub fn from_name(s: &str) -> Option<Channel> {
        match s {
            "clipboard" => Some(Channel::Clipboard),
            "primary" => Some(Channel::Primary),
            "drag" => Some(Channel::Drag),
            "history" => Some(Channel::History),
            "screen_share" => Some(Channel::ScreenShare),
            "ai" => Some(Channel::Ai),
            _ => None,
        }
    }
}

/// One proposed crossing.
#[derive(Debug, Clone, Copy)]
pub struct Crossing {
    pub channel: Channel,
    pub label: Label,
    pub target: Trust,
    /// the target offered this data itself
    pub own_data: bool,
    /// clipboard and primary: the target has the keyboard focus. Drag: the pointer is dragging, the person is doing it.
    pub attended: bool,
}

/// The answer: `None` when it may cross, otherwise why not, for the log.
pub fn refuse(c: &Crossing) -> Option<&'static str> {
    if c.channel == Channel::ScreenShare {
        return (c.label != Label::Public)
            .then_some("marked data does not show when the screen is shared");
    }
    if c.channel == Channel::Ai {
        return (c.label != Label::Public && c.target != Trust::Platform)
            .then_some("marked data goes to an on-device model only");
    }
    if c.own_data && c.channel != Channel::History {
        return None;
    }
    if c.channel == Channel::History {
        return (c.label != Label::Public).then_some("only public data is kept in the history");
    }
    if !c.attended {
        return Some(match c.channel {
            Channel::Drag => "a drop needs a drag the person is making",
            _ => "only the focused app reads the selection",
        });
    }
    if c.channel == Channel::Primary {
        if c.target == Trust::Sandboxed {
            return Some("the primary selection does not reach a sandboxed app");
        }
        if c.label != Label::Public {
            return Some("the primary selection carries public data only");
        }
    }
    if c.label == Label::Secret {
        let allowed = c.target == Trust::Platform
            || (c.target == Trust::Host && c.channel == Channel::Clipboard);
        if !allowed {
            return Some("secret data does not go there");
        }
    }
    if c.label == Label::Classified && c.target == Trust::Sandboxed {
        return Some("classified data does not reach a sandboxed app");
    }
    None
}

/// The MIME types a source marks its data with. The third is the convention password managers already use.
pub const SECRET_MIMES: &[&str] = &["application/x-sankasi-secret", "x-kde-passwordManagerHint"];
pub const CLASSIFIED_MIME: &str = "application/x-sankasi-classified";

/// The label of an offer from its MIME types; the highest marked.
pub fn label_of_mimes<S: AsRef<str>>(mimes: &[S]) -> Label {
    let has = |m: &str| mimes.iter().any(|x| x.as_ref().eq_ignore_ascii_case(m));
    if SECRET_MIMES.iter().any(|m| has(m)) {
        Label::Secret
    } else if has(CLASSIFIED_MIME) {
        Label::Classified
    } else {
        Label::Public
    }
}

/// What text says of itself: `Classified` if it holds a government ID or a card number that passes its check.
pub fn label_of_text(text: &str) -> Label {
    if !find_ids(text).is_empty() {
        Label::Classified
    } else {
        Label::Public
    }
}

/// The byte ranges of IDs in `text`, for redacting them.
pub fn find_ids(text: &str) -> Vec<std::ops::Range<usize>> {
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if i > 0 && word(b[i - 1]) {
            i += 1;
            continue;
        }
        if b[i].is_ascii_digit() {
            // groups of digits joined by one space or hyphen: the longest stretch of them that is an ID
            let mut groups: Vec<(usize, usize)> = vec![];
            let mut at = i;
            loop {
                let start = at;
                while at < b.len() && b[at].is_ascii_digit() {
                    at += 1;
                }
                groups.push((start, at));
                let joined = (b.get(at) == Some(&b' ') || b.get(at) == Some(&b'-'))
                    && b.get(at + 1).is_some_and(u8::is_ascii_digit);
                if !joined {
                    break;
                }
                at += 1;
            }
            let bounded = b.get(at).is_none_or(|c| !word(*c));
            let mut from = 0;
            while from < groups.len() {
                let mut hit = None;
                for to in (from..groups.len().min(from + 8)).rev() {
                    let (s, e) = (groups[from].0, groups[to].1);
                    if to + 1 == groups.len() && !bounded {
                        continue;
                    }
                    let digits: Vec<u8> = b[s..e]
                        .iter()
                        .filter(|c| c.is_ascii_digit())
                        .map(|c| c - b'0')
                        .collect();
                    if is_ssn(&text[s..e]) || is_card(&digits) || is_aadhaar(&digits) {
                        hit = Some(to);
                        out.push(s..e);
                        break;
                    }
                }
                from = hit.map_or(from + 1, |to| to + 1);
            }
            i = at.max(i + 1);
            continue;
        }
        if i + 10 <= b.len() && is_pan(&b[i..i + 10]) && b.get(i + 10).is_none_or(|c| !word(*c)) {
            out.push(i..i + 10);
            i += 10;
            continue;
        }
        i += 1;
    }
    out
}

fn is_ssn(raw: &str) -> bool {
    let p: Vec<&str> = raw.split('-').collect();
    p.len() == 3 && p[0].len() == 3 && p[1].len() == 2 && p[2].len() == 4
}

fn is_pan(b: &[u8]) -> bool {
    b[..5].iter().all(u8::is_ascii_uppercase)
        && b[5..9].iter().all(u8::is_ascii_digit)
        && b[9].is_ascii_uppercase()
}

fn is_card(d: &[u8]) -> bool {
    if !(13..=19).contains(&d.len()) || !matches!(d[0], 3..=6) {
        return false;
    }
    let sum: u32 = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, x)| {
            let x = *x as u32;
            match (i % 2 == 1, x * 2) {
                (true, y) if y > 9 => y - 9,
                (true, y) => y,
                _ => x,
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Twelve digits, not starting 0 or 1, with a good Verhoeff check digit.
fn is_aadhaar(d: &[u8]) -> bool {
    const MUL: [[u8; 10]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [1, 2, 3, 4, 0, 6, 7, 8, 9, 5],
        [2, 3, 4, 0, 1, 7, 8, 9, 5, 6],
        [3, 4, 0, 1, 2, 8, 9, 5, 6, 7],
        [4, 0, 1, 2, 3, 9, 5, 6, 7, 8],
        [5, 9, 8, 7, 6, 0, 4, 3, 2, 1],
        [6, 5, 9, 8, 7, 1, 0, 4, 3, 2],
        [7, 6, 5, 9, 8, 2, 1, 0, 4, 3],
        [8, 7, 6, 5, 9, 3, 2, 1, 0, 4],
        [9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
    ];
    const PERM: [[u8; 10]; 8] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [1, 5, 7, 6, 2, 8, 3, 0, 9, 4],
        [5, 8, 0, 3, 7, 9, 6, 1, 4, 2],
        [8, 9, 1, 6, 0, 4, 3, 5, 2, 7],
        [9, 4, 5, 3, 1, 2, 6, 8, 7, 0],
        [4, 2, 8, 6, 5, 7, 3, 9, 0, 1],
        [2, 7, 9, 3, 8, 0, 6, 4, 1, 5],
        [7, 0, 4, 6, 9, 1, 3, 2, 5, 8],
    ];
    if d.len() != 12 || d[0] < 2 {
        return false;
    }
    let c = d.iter().rev().enumerate().fold(0u8, |c, (i, x)| {
        MUL[c as usize][PERM[i % 8][*x as usize] as usize]
    });
    c == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The shared table, which `sankasi_agent/consent.py` passes too.
    #[test]
    fn the_shared_vectors() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/transfer_vectors.json")).unwrap();
        let cases = v["crossings"].as_array().unwrap();
        assert!(cases.len() >= 20);
        for c in cases {
            let cross = Crossing {
                channel: Channel::from_name(c["channel"].as_str().unwrap()).unwrap(),
                label: Label::from_name(c["label"].as_str().unwrap()).unwrap(),
                target: Trust::from_name(c["target"].as_str().unwrap()).unwrap(),
                own_data: c["own"].as_bool().unwrap(),
                attended: c["attended"].as_bool().unwrap(),
            };
            assert_eq!(
                refuse(&cross).is_none(),
                c["allowed"].as_bool().unwrap(),
                "{c}"
            );
        }
        for c in v["labels"].as_array().unwrap() {
            let mimes: Vec<&str> = c["mimes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m.as_str().unwrap())
                .collect();
            assert_eq!(
                label_of_mimes(&mimes),
                Label::from_name(c["label"].as_str().unwrap()).unwrap(),
                "{c}"
            );
        }
    }

    /// B11: the shared cases for what text says of itself.
    #[test]
    fn the_shared_text_cases() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/transfer_vectors.json")).unwrap();
        let cases = v["texts"].as_array().unwrap();
        assert!(cases.len() >= 10);
        for c in cases {
            let want = Label::from_name(c["label"].as_str().unwrap()).unwrap();
            assert_eq!(label_of_text(c["text"].as_str().unwrap()), want, "{c}");
        }
    }

    #[test]
    fn a_screen_share_shows_public_data_only_whoever_owns_it() {
        for own_data in [true, false] {
            for target in [Trust::Sandboxed, Trust::Host, Trust::Platform] {
                for label in [Label::Secret, Label::Classified] {
                    let c = Crossing {
                        channel: Channel::ScreenShare,
                        label,
                        target,
                        own_data,
                        attended: true,
                    };
                    assert!(refuse(&c).is_some(), "{c:?}");
                }
            }
        }
    }

    /// The acceptance of F12, in the table's terms.
    #[test]
    fn a_low_trust_app_gets_no_clipboard_secret() {
        for attended in [true, false] {
            for channel in [Channel::Clipboard, Channel::Primary, Channel::Drag] {
                for label in [Label::Secret, Label::Classified] {
                    let c = Crossing {
                        channel,
                        label,
                        target: Trust::Sandboxed,
                        own_data: false,
                        attended,
                    };
                    assert!(refuse(&c).is_some(), "{c:?}");
                }
            }
        }
    }

    #[test]
    fn nothing_is_read_in_the_background() {
        for target in [Trust::Sandboxed, Trust::Host, Trust::Platform] {
            for channel in [Channel::Clipboard, Channel::Primary, Channel::Drag] {
                let c = Crossing {
                    channel,
                    label: Label::Public,
                    target,
                    own_data: false,
                    attended: false,
                };
                assert!(refuse(&c).is_some(), "{c:?}");
            }
        }
    }

    // -- Edge and error path tests --

    #[test]
    fn label_from_name_unknown_returns_none() {
        assert_eq!(Label::from_name("unknown"), None);
        assert_eq!(Label::from_name(""), None);
        assert_eq!(Label::from_name("PUBLIC"), None); // case sensitive
    }

    #[test]
    fn trust_from_name_unknown_returns_none() {
        assert_eq!(Trust::from_name("unknown"), None);
        assert_eq!(Trust::from_name(""), None);
        assert_eq!(Trust::from_name("SANDBOXED"), None); // case sensitive
    }

    #[test]
    fn channel_from_name_unknown_returns_none() {
        assert_eq!(Channel::from_name("unknown"), None);
        assert_eq!(Channel::from_name(""), None);
        assert_eq!(Channel::from_name("CLIPBOARD"), None); // case sensitive
    }

    #[test]
    fn label_from_name_all_valid() {
        assert_eq!(Label::from_name("public"), Some(Label::Public));
        assert_eq!(Label::from_name("classified"), Some(Label::Classified));
        assert_eq!(Label::from_name("secret"), Some(Label::Secret));
    }

    #[test]
    fn trust_from_name_all_valid() {
        assert_eq!(Trust::from_name("sandboxed"), Some(Trust::Sandboxed));
        assert_eq!(Trust::from_name("host"), Some(Trust::Host));
        assert_eq!(Trust::from_name("platform"), Some(Trust::Platform));
    }

    #[test]
    fn channel_from_name_all_valid() {
        assert_eq!(Channel::from_name("clipboard"), Some(Channel::Clipboard));
        assert_eq!(Channel::from_name("primary"), Some(Channel::Primary));
        assert_eq!(Channel::from_name("drag"), Some(Channel::Drag));
        assert_eq!(Channel::from_name("history"), Some(Channel::History));
        assert_eq!(
            Channel::from_name("screen_share"),
            Some(Channel::ScreenShare)
        );
        assert_eq!(Channel::from_name("ai"), Some(Channel::Ai));
    }

    #[test]
    fn secret_mimes_constant_contents() {
        assert!(SECRET_MIMES.contains(&"application/x-sankasi-secret"));
        assert!(SECRET_MIMES.contains(&"x-kde-passwordManagerHint"));
        assert_eq!(SECRET_MIMES.len(), 2);
    }

    #[test]
    fn classified_mime_constant_value() {
        assert_eq!(CLASSIFIED_MIME, "application/x-sankasi-classified");
    }

    #[test]
    fn label_of_mimes_case_insensitive() {
        assert_eq!(
            label_of_mimes(&["APPLICATION/X-SANKASI-SECRET"]),
            Label::Secret
        );
        assert_eq!(
            label_of_mimes(&["Application/X-Sankasi-Classified"]),
            Label::Classified
        );
    }

    #[test]
    fn label_of_mimes_empty_list_is_public() {
        let empty: Vec<&str> = vec![];
        assert_eq!(label_of_mimes(&empty), Label::Public);
    }

    #[test]
    fn label_of_mimes_secret_takes_priority_over_classified() {
        assert_eq!(
            label_of_mimes(&[
                "application/x-sankasi-classified",
                "application/x-sankasi-secret"
            ]),
            Label::Secret
        );
    }

    #[test]
    fn find_ids_empty_string_returns_empty() {
        assert!(find_ids("").is_empty());
    }

    #[test]
    fn find_ids_no_ids_returns_empty() {
        assert!(find_ids("hello world no numbers here").is_empty());
    }

    #[test]
    fn crossing_struct_fields_accessible() {
        let c = Crossing {
            channel: Channel::Clipboard,
            label: Label::Secret,
            target: Trust::Platform,
            own_data: true,
            attended: true,
        };
        assert_eq!(c.channel, Channel::Clipboard);
        assert_eq!(c.label, Label::Secret);
        assert_eq!(c.target, Trust::Platform);
        assert!(c.own_data);
        assert!(c.attended);
    }

    #[test]
    fn refuse_own_data_on_history_still_checks_label() {
        // Own data on History channel: own_data bypasses most checks but History still requires Public
        let c = Crossing {
            channel: Channel::History,
            label: Label::Secret,
            target: Trust::Platform,
            own_data: true,
            attended: true,
        };
        assert!(refuse(&c).is_some());
    }

    #[test]
    fn refuse_ai_channel_public_to_sandboxed_allowed() {
        let c = Crossing {
            channel: Channel::Ai,
            label: Label::Public,
            target: Trust::Sandboxed,
            own_data: false,
            attended: true,
        };
        assert!(refuse(&c).is_none());
    }

    #[test]
    fn refuse_ai_channel_classified_to_host_denied() {
        let c = Crossing {
            channel: Channel::Ai,
            label: Label::Classified,
            target: Trust::Host,
            own_data: false,
            attended: true,
        };
        assert!(refuse(&c).is_some());
    }

    #[test]
    fn label_ordering() {
        assert!(Label::Public < Label::Classified);
        assert!(Label::Classified < Label::Secret);
    }

    #[test]
    fn trust_ordering() {
        assert!(Trust::Sandboxed < Trust::Host);
        assert!(Trust::Host < Trust::Platform);
    }
}
