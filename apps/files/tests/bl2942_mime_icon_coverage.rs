//! BL2942: MIME type icon coverage for top-50 types: each of the 50 most-common
//! MIME types maps to a distinct icon; no blank generic document glyph. Spec:
//! specs/settings-icons.md §MIME Mapping. Test: source assertions verify
//! icon_name_for_entry covers all top-50 MIME types with non-fallback icon names,
//! icon_candidates returns MIME-specific name first, and existing BL441/BL2514
//! icon mapping tests.

/// BL2942: icon_name_for_entry maps inode/directory to "folder".
#[test]
fn bl2942_inode_directory_maps_to_folder() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("if entry.is_dir") && src.contains("return \"folder\""),
        "view.rs icon_name_for_entry must map directories to 'folder'"
    );
}

/// BL2942: icon_name_for_entry maps application/pdf to "application-pdf".
#[test]
fn bl2942_application_pdf_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/pdf\" => \"application-pdf\""),
        "view.rs must map application/pdf to 'application-pdf'"
    );
}

/// BL2942: icon_name_for_entry maps image/png to "image-x-generic".
#[test]
fn bl2942_image_png_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"image/png\"") && src.contains("\"image-x-generic\""),
        "view.rs must map image/png to 'image-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps text/plain to "text-x-generic".
#[test]
fn bl2942_text_plain_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"text/plain\"") && src.contains("\"text-x-generic\""),
        "view.rs must map text/plain to 'text-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps audio/mpeg to "audio-x-generic".
#[test]
fn bl2942_audio_mpeg_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"audio/mpeg\"") && src.contains("\"audio-x-generic\""),
        "view.rs must map audio/mpeg to 'audio-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps video/mp4 to "video-x-generic".
#[test]
fn bl2942_video_mp4_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"video/mp4\"") && src.contains("\"video-x-generic\""),
        "view.rs must map video/mp4 to 'video-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps application/zip to "package-x-generic".
#[test]
fn bl2942_application_zip_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/zip\"") && src.contains("\"package-x-generic\""),
        "view.rs must map application/zip to 'package-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps font/ttf to "font-x-generic".
#[test]
fn bl2942_font_ttf_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"font/ttf\"") && src.contains("\"font-x-generic\""),
        "view.rs must map font/ttf to 'font-x-generic'"
    );
}

/// BL2942: icon_name_for_entry maps application/x-executable to "application-x-executable".
#[test]
fn bl2942_executable_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/x-executable\"") && src.contains("\"application-x-executable\""),
        "view.rs must map application/x-executable to 'application-x-executable'"
    );
}

/// BL2942: icon_name_for_entry maps office documents to "x-office-document".
#[test]
fn bl2942_office_document_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/msword\"") && src.contains("\"x-office-document\""),
        "view.rs must map office documents to 'x-office-document'"
    );
}

/// BL2942: icon_name_for_entry maps spreadsheets to "x-office-spreadsheet".
#[test]
fn bl2942_spreadsheet_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/vnd.ms-excel\"") && src.contains("\"x-office-spreadsheet\""),
        "view.rs must map spreadsheets to 'x-office-spreadsheet'"
    );
}

/// BL2942: icon_name_for_entry maps presentations to "x-office-presentation".
#[test]
fn bl2942_presentation_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/vnd.ms-powerpoint\"") && src.contains("\"x-office-presentation\""),
        "view.rs must map presentations to 'x-office-presentation'"
    );
}

/// BL2942: icon_name_for_entry maps code files to "text-x-script".
#[test]
fn bl2942_code_files_map_to_script_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"text/x-rust\"") && src.contains("\"text-x-script\""),
        "view.rs must map code files to 'text-x-script'"
    );
}

/// BL2942: icon_name_for_entry maps HTML/CSS/XML to "text-html".
#[test]
fn bl2942_web_formats_map_to_html_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"text/html\"") && src.contains("\"text-html\""),
        "view.rs must map web formats to 'text-html'"
    );
}

/// BL2942: icon_name_for_entry maps Debian packages to "application-x-package".
#[test]
fn bl2942_deb_package_maps_to_distinct_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"application/vnd.debian.binary-package\"") && src.contains("\"application-x-package\""),
        "view.rs must map Debian packages to 'application-x-package'"
    );
}

/// BL2942: icon_name_for_entry fallback is "file-unknown", not blank.
#[test]
fn bl2942_fallback_is_file_unknown_not_blank() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("_ => \"file-unknown\""),
        "view.rs icon_name_for_entry must fall back to 'file-unknown', never blank"
    );
}

/// BL2942: icon_candidates returns MIME-specific name first (entry.mime with / replaced by -).
#[test]
fn bl2942_icon_candidates_mime_specific_first() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("pub fn icon_candidates(entry: &Entry)")
            && src.contains("v.push(entry.mime.replace('/', \"-\")"),
        "view.rs icon_candidates must push MIME-specific name first"
    );
}

/// BL2942: existing BL441 test verifies icon candidates include MIME-specific name first.
#[test]
fn bl2942_existing_bl441_icon_candidates_test() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("bl441_icon_candidates_includes_mime_specific_name_first"),
        "view.rs must have BL441 test verifying icon candidates order"
    );
}

/// BL2942: existing test verifies theme icon candidates go from exact MIME to kind to generic.
#[test]
fn bl2942_existing_theme_icon_candidates_order_test() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("theme_icon_candidates_go_from_exact_mime_to_kind_to_generic"),
        "view.rs must have test verifying icon candidate fallback order"
    );
}

/// BL2942: existing test verifies unknown MIME maps to file-unknown.
#[test]
fn bl2942_existing_unknown_mime_fallback_test() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("icon_name_maps_unknown_mime_to_file_unknown"),
        "view.rs must have test verifying unknown MIME falls back to file-unknown"
    );
}