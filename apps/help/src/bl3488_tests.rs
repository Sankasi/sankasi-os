//! BL3488: Help app Audio Troubleshooting topic — three sections, settings:// links, screenshot placeholders.

use crate::{HelpState, CATEGORIES};

/// Find the Audio Troubleshooting subtopic in CATEGORIES.
fn audio_troubleshooting() -> Option<&'static crate::Subtopic> {
    for cat in CATEGORIES {
        if cat.name == "Troubleshooting" {
            for sub in cat.subtopics {
                if sub.title == "Audio Troubleshooting" {
                    return Some(sub);
                }
            }
        }
    }
    None
}

/// BL3488: Audio Troubleshooting subtopic exists in the Troubleshooting category.
#[test]
fn bl3488_audio_troubleshooting_topic_exists() {
    let sub = audio_troubleshooting().expect("BL3488: Audio Troubleshooting must exist");
    assert!(!sub.content.is_empty(), "BL3488: content must not be empty");
}

/// BL3488: all three required sections are present (No Sound, Wrong Output Device, Bluetooth Pairing).
#[test]
fn bl3488_three_sections_present() {
    let sub = audio_troubleshooting().expect("BL3488: topic must exist");
    assert!(
        sub.content.contains("## No Sound"),
        "BL3488: must contain 'No Sound' section"
    );
    assert!(
        sub.content.contains("## Wrong Output Device"),
        "BL3488: must contain 'Wrong Output Device' section"
    );
    assert!(
        sub.content.contains("## Bluetooth Pairing Failures"),
        "BL3488: must contain 'Bluetooth Pairing Failures' section"
    );
}

/// BL3488: at least one settings://pane/sound link is present.
#[test]
fn bl3488_settings_sound_link_present() {
    let sub = audio_troubleshooting().expect("BL3488: topic must exist");
    assert!(
        sub.content.contains("[LINK:settings://pane/sound|"),
        "BL3488: must contain settings://pane/sound link"
    );
}

/// BL3488: screenshot placeholders use [IMG:name] format with correct dimensions documented.
#[test]
fn bl3488_screenshot_placeholders_present() {
    let sub = audio_troubleshooting().expect("BL3488: topic must exist");
    // At least 5 screenshot references across the three sections.
    let img_count = sub.content.matches("[IMG:").count();
    assert!(
        img_count >= 5,
        "BL3488: expected at least 5 screenshot placeholders, got {}",
        img_count
    );
}

/// BL3488: content_link_rects field exists and starts empty.
#[test]
fn bl3488_content_link_rects_initially_empty() {
    let state = HelpState::new();
    assert!(
        state.content_link_rects.is_empty(),
        "BL3488: content_link_rects must start empty"
    );
}

/// BL3488: screenshot_fade_progress returns a value in [0.0, 1.0].
#[test]
fn bl3488_screenshot_fade_progress_in_range() {
    let state = HelpState::new();
    let progress = state.screenshot_fade_progress("test_image");
    assert!(
        (0.0..=1.0).contains(&progress),
        "BL3488: fade progress must be in [0.0, 1.0], got {}",
        progress
    );
}

/// BL3488: Audio Troubleshooting description mentions the three issue types.
#[test]
fn bl3488_description_covers_all_issues() {
    let sub = audio_troubleshooting().expect("BL3488: topic must exist");
    assert!(
        sub.description.contains("no sound"),
        "BL3488: description must mention no sound"
    );
    assert!(
        sub.description.contains("output device"),
        "BL3488: description must mention output device"
    );
    assert!(
        sub.description.contains("Bluetooth"),
        "BL3488: description must mention Bluetooth"
    );
}
