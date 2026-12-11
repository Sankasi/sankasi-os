//! BL5128 (loop26/files-restore-banner): the restore prompt auto-dismisses after
//! 10 s of inaction, and the Documents sidebar row draws its folder artwork.
use std::time::{Duration, Instant};

/// The session offer auto-dismisses after 10 s; before that it stays visible.
#[test]
fn bl5128_session_offer_auto_dismisses_after_10s() {
 let mut model = crate::model::FileModel::new();
 // Fabricate a session offer so the auto-dismiss clock has something to clear.
 let session = crate::session::Session {
 tabs: vec![crate::session::TabSession {
 path: std::path::PathBuf::from("/tmp"),
 sort: crate::model::SortKey::Name,
 reversed: false,
 view_mode: "list".into(),
 }],
 active: 0,
 selected: None,
 };
 model.session_offer = Some(session.clone());
 let shown = Instant::now();
 model.session_offer_at = Some(shown);

 // At 9 s the offer is still visible.
 model.session_auto_dismiss(shown + Duration::from_secs(9));
 assert!(model.session_offer.is_some(), "BL5128: offer stays at 9 s");
 assert!(model.session_offer_at.is_some());

 // At 10 s the offer is dismissed.
 model.session_auto_dismiss(shown + Duration::from_secs(10));
 assert!(model.session_offer.is_none(), "BL5128: offer dismissed at 10 s");
 assert!(model.session_offer_at.is_none());
}

/// Accepting or declining the offer clears the auto-dismiss clock immediately.
#[test]
fn bl5128_accept_and_decline_clear_the_auto_dismiss_clock() {
 let mut model = crate::model::FileModel::new();
 let session = crate::session::Session {
 tabs: vec![crate::session::TabSession {
 path: std::path::PathBuf::from("/tmp"),
 sort: crate::model::SortKey::Name,
 reversed: false,
 view_mode: "list".into(),
 }],
 active: 0,
 selected: None,
 };
 model.session_offer = Some(session.clone());
 model.session_offer_at = Some(Instant::now());
 model.session_decline();
 assert!(model.session_offer.is_none() && model.session_offer_at.is_none(),
 "BL5128: decline clears both the offer and its clock");

 model.session_offer = Some(session);
 model.session_offer_at = Some(Instant::now());
 model.session_accept();
 assert!(model.session_offer.is_none() && model.session_offer_at.is_none(),
 "BL5128: accept clears both the offer and its clock");
}

/// The Documents sidebar row embeds the colourful folder-documents-color SVG
/// so it renders even when the system icon theme lacks the file, and uses a
/// blue fallback hue distinct from Home's emerald.
#[test]
fn bl5128_documents_sidebar_draws_folder_artwork() {
 use crate::sidebar;
 assert_eq!(sidebar::icon_name_for_place("Documents"), "folder-documents",
 "BL5128: Documents maps to the folder-documents glyph");
 // hue_for_place is private; verify via source that Documents gets blue (not emerald).
 let src = include_str!("sidebar.rs");
 assert!(src.contains("\"Documents\" => \"blue\""),
 "BL5128: Documents must map to the blue hue (distinct from Home's emerald)");
 // The draw path embeds the SVG via include_bytes! and renders with render_svg_data.
 assert!(src.contains("include_bytes!") && src.contains("folder-documents-color.svg"),
 "BL5128: the sidebar must embed folder-documents-color.svg via include_bytes!");
 assert!(src.contains("render_svg_data") && src.contains("label == \"Documents\""),
 "BL5128: the sidebar must render the embedded SVG via render_svg_data");
}
/// BL5128 fix: the Documents sidebar must use render_color_svg_data (not
/// render_svg_data) so the colour SVG renders with its native palette instead
/// of a solid black square.
#[test]
fn bl5128_documents_uses_render_color_svg_data() {
 let src = include_str!("sidebar.rs");
 assert!(src.contains("render_color_svg_data(DOCS_COLOR_SVG"),
 "BL5128: Documents must use render_color_svg_data to preserve native colours");
}
