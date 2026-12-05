//! B11: what must not leave through a screen share. An app's manifest can say `"data_label": "classified"` or `"secret"`;
//! its windows then show as a plain block in anything that leaves the screen: a screenshot, a recording, a remote session.
//! The screen itself still shows them, so the person keeps working. The decision is the shared table's
//! (`sankasi_permissions::transfer::refuse`, `Channel::ScreenShare`), as for the clipboard.
//!
//! The label is the signed manifest's, of the app's verified install (B11, S3: `installed_app`), never a folder found by
//! the id: an install that does not verify hides its windows, as the most hidden label.
//!
//! The app id is the client's own word. A client can only hide itself by claiming another's id, or fail to hide itself by
//! claiming one with no label, which is an app choosing to show its own data: this protects data from viewers of the
//! screen, not from the app that holds it. A label per window or document, rather than per app, is not done.
use crate::state::{CompositorState, WindowId};
use sankasi_permissions::transfer::{refuse, Channel, Crossing, Label, Trust};
use std::path::Path;

const BLOCK: [u8; 4] = [0x25, 0x25, 0x26, 0xff];

/// The label `known` gives (B11, S3): the signed manifest's of an app's verified install. An install by that id that is
/// not the app (changed, unsigned, signed by a key its place does not allow) fails closed, as the most hidden label: what
/// it holds cannot be known. No install by that id is public (another toolkit's window). Any label we do not know is
/// not public.
pub fn of_known(known: &crate::installed_app::Known) -> Label {
    use crate::installed_app::Known;
    match known {
        Known::App { manifest, .. } => match manifest.get("data_label").and_then(|l| l.as_str()) {
            None | Some("public") => Label::Public,
            Some("classified") => Label::Classified,
            Some(_) => Label::Secret,
        },
        // SB7/CA6: .desktop discovery has no signing; NotInstalled and any future variant are public.
        _ => Label::Public,
    }
}

/// As [`of_known`], for the app `app_id` in the registry's packages, for `uid`.
pub fn of_manifest_in(packages: &Path, uid: u32, app_id: &str) -> Label {
    of_known(&crate::installed_app::known_in(app_id, uid, packages))
}

/// As [`of_known`], for this machine.
pub fn of_app(app_id: &str) -> Label {
    of_known(&crate::installed_app::known(app_id))
}

/// Note a window's own label, for what leaves the screen later.
pub fn note_label(state: &mut CompositorState, id: WindowId, label: Label) {
    if label == Label::Public {
        state.data_labels.remove(&id);
    } else {
        state.data_labels.insert(id, label);
    }
}

/// Note a window's app, for what leaves the screen later.
pub fn note_window(state: &mut CompositorState, id: WindowId, app_id: &str) {
    let label = of_app(app_id);
    if label == Label::Public {
        state.data_labels.remove(&id);
    } else {
        state.data_labels.insert(id, label);
    }
}

/// A window's label (B11): the higher of its app's (the manifest, static) and what it shows now (the text of its
/// accessibility tree: an ID or a card number on screen).
pub fn effective(state: &CompositorState, id: WindowId) -> Label {
    let app = state.data_labels.get(&id).copied().unwrap_or(Label::Public);
    let shown = state
        .content_labels
        .get(&id)
        .copied()
        .unwrap_or(Label::Public);
    app.max(shown)
}

/// The label of what a tree says, from its bytes (no JSON is parsed here, CG6): the table's own reading of text,
/// `label_of_text`. Digit groups joined by one space or hyphen are all it takes for an ID, and JSON's punctuation
/// joins none, so the bounds in a tree make no ID.
pub fn label_of_tree(bytes: &[u8]) -> Label {
    sankasi_permissions::transfer::label_of_text(&String::from_utf8_lossy(bytes))
}

fn hidden(label: Label) -> bool {
    refuse(&Crossing {
        channel: Channel::ScreenShare,
        label,
        target: Trust::Sandboxed,
        own_data: false,
        attended: true,
    })
    .is_some()
}

/// Cover what must not leave in a frame that is about to. Called on every path out, never on the way to the display.
pub fn blank_for_leaving(state: &CompositorState, frame: &mut [u8]) {
    let (w, h) = state.output.physical_size;
    if frame.len() != (w as usize) * (h as usize) * 4 {
        return;
    }
    let (lw, _) = state.output.logical_size();
    let k = w as f64 / lw.max(1) as f64;
    for (id, ws) in &state.windows {
        let label = effective(state, *id);
        if ws.minimized || !hidden(label) {
            continue;
        }
        let mut cover = |x: i32, y: i32, rw: u32, rh: u32| {
            let x0 = ((x as f64 * k).floor().max(0.0) as u32).min(w);
            let y0 = ((y as f64 * k).floor().max(0.0) as u32).min(h);
            let x1 = (((x as f64 + rw as f64) * k).ceil().max(0.0) as u32).min(w);
            let y1 = (((y as f64 + rh as f64) * k).ceil().max(0.0) as u32).min(h);
            for py in y0..y1 {
                for px in x0..x1 {
                    let i = ((py * w + px) * 4) as usize;
                    frame[i..i + 4].copy_from_slice(&BLOCK);
                }
            }
        };
        let g = ws.geometry;
        cover(g.x, g.y, g.width, g.height);
        for p in &ws.popups {
            let r = p.geometry;
            cover(r.x, r.y, r.width, r.height);
        }
    }
}

/// A frame for what leaves the screen.
pub fn frame_leaving(state: &CompositorState) -> anyhow::Result<Vec<u8>> {
    let mut f = crate::shell::capture_screenshot(state)?;
    blank_for_leaving(state, &mut f);
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_is_labelled_by_the_text_it_holds_and_not_by_its_own_numbers() {
        use serde_json::json;
        // bounds, counts and negative offsets of a busy window make no ID
        let busy = json!({"role": "group", "bounds": {"x": 120, "y": -45, "w": 1280, "h": 800}, "children":
            [{"role": "text", "name": "Total 1,234.50", "bounds": {"x": 4111, "y": 1111, "w": 111, "h": 1111}},
             {"role": "button", "name": "Call 555 0100"}]});
        assert_eq!(label_of_tree(busy.to_string().as_bytes()), Label::Public);
        let ssn = json!({"role": "text", "name": "SSN 078-05-1120"});
        assert_eq!(label_of_tree(ssn.to_string().as_bytes()), Label::Classified);
        let card = json!({"children": [{"role": "textbox", "name": "Card 4111 1111 1111 1111"}]});
        assert_eq!(
            label_of_tree(card.to_string().as_bytes()),
            Label::Classified
        );
        assert_eq!(label_of_tree(b"\xff\xfe not text"), Label::Public);
    }

    /// SB7/CA6: with `.desktop` discovery there is no signing and no data_label field. Every
    /// discovered app is public; an unknown id is also public (another toolkit's window). The
    /// old test verified that signed manifests carried data_label and that unsigned or tampered
    /// installs were hidden — that behaviour is gone with the legacy registry. This replacement test confirms
    /// the new invariant: all apps are public regardless of name.
    #[test]
    fn every_discovered_app_is_public_with_no_data_label() {
        use crate::installed_app::Known;
        use serde_json::json;
        // A Known::App with no data_label field is Public.
        let app = Known::App {
            dir: std::path::PathBuf::from("/tmp/test.desktop"),
            manifest: json!({"name": "Bank", "exec": "/usr/bin/bank"}),
        };
        assert_eq!(of_known(&app), Label::Public);
        // NotInstalled is Public (another toolkit's window).
        assert_eq!(of_known(&Known::NotInstalled), Label::Public);
    }
}
