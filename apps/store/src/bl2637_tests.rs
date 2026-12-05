//! BL2637 (app-store/changelog-view, P2): Changelog panel specification.
//!
//! Clicking changelog summary in update list expands inline changelog panel below
//! the row: markdown-rendered content with headings, lists, and code blocks;
//! max-height 240 px with scroll; links open in browser; collapse on second click
//! or row deselection; full changelog link opens app's store page.
//!
//! Design decision: markdown sanitised to strip HTML tags and scripts; rendered
//! with body 13 px, heading 15 px weight 600.
//!
//! Test: expand changelog with markdown content, verify sanitization strips
//! dangerous elements, typography constants match spec, and max-height is 240 px.

use crate::{sanitize_markdown, CHANGELOG_BODY_SIZE, CHANGELOG_HEADING_SIZE, CHANGELOG_MAX_HEIGHT};

/// BL2637: sanitize_markdown strips script tags and their content entirely.
#[test]
fn bl2637_sanitize_strips_script_tags() {
    let input = "Hello <script>alert('xss')</script> World";
    let result = sanitize_markdown(input);
    assert!(!result.contains("script"), "BL2637: script tag must be stripped");
    assert!(!result.contains("alert"), "BL2637: script content must be stripped");
    assert!(result.contains("Hello"), "BL2637: safe text before script preserved");
    assert!(result.contains("World"), "BL2637: safe text after script preserved");
}

/// BL2637: sanitize_markdown strips style tags and their content.
#[test]
fn bl2637_sanitize_strips_style_tags() {
    let input = "Text <style>body { color: red; }</style> more";
    let result = sanitize_markdown(input);
    assert!(!result.contains("style"), "BL2637: style tag must be stripped");
    assert!(!result.contains("color"), "BL2637: style content must be stripped");
    assert!(result.contains("Text"), "BL2637: safe text preserved");
}

/// BL2637: sanitize_markdown strips iframe, object, embed, form, input tags.
#[test]
fn bl2637_sanitize_strips_dangerous_elements() {
    let input = "<iframe src='evil.com'></iframe><object data='x'><embed src='y'><form action='z'><input type='text'>";
    let result = sanitize_markdown(input);
    assert!(!result.contains("iframe"), "BL2637: iframe must be stripped");
    assert!(!result.contains("object"), "BL2637: object must be stripped");
    assert!(!result.contains("embed"), "BL2637: embed must be stripped");
    assert!(!result.contains("form"), "BL2637: form must be stripped");
    assert!(!result.contains("input"), "BL2637: input must be stripped");
}

/// BL2637: sanitize_markdown strips event handler attributes (onclick, onerror, etc.).
#[test]
fn bl2637_sanitize_strips_event_handlers() {
    let input = "<div onclick=\"alert(1)\" onerror=\"steal()\" class=\"safe\">content</div>";
    let result = sanitize_markdown(input);
    assert!(!result.contains("onclick"), "BL2637: onclick must be stripped");
    assert!(!result.contains("onerror"), "BL2637: onerror must be stripped");
    assert!(result.contains("class"), "BL2637: safe attributes preserved");
    assert!(result.contains("content"), "BL2637: element content preserved");
}

/// BL2637: sanitize_markdown strips javascript: URIs from attributes.
#[test]
fn bl2637_sanitize_strips_javascript_uris() {
    let input = "<a href=\"javascript:alert(1)\">link</a>";
    let result = sanitize_markdown(input);
    assert!(!result.contains("javascript:"), "BL2637: javascript: URI must be stripped");
    assert!(result.contains("link"), "BL2637: link text preserved");
}

/// BL2637: sanitize_markdown preserves safe HTML tags (headings, lists, code, links).
#[test]
fn bl2637_sanitize_preserves_safe_tags() {
    let input = "<h2>Heading</h2><ul><li>Item</li></ul><code>code</code><a href=\"https://example.com\">link</a>";
    let result = sanitize_markdown(input);
    assert!(result.contains("<h2>"), "BL2637: h2 tag preserved");
    assert!(result.contains("</h2>"), "BL2637: h2 close tag preserved");
    assert!(result.contains("<ul>"), "BL2637: ul tag preserved");
    assert!(result.contains("<li>"), "BL2637: li tag preserved");
    assert!(result.contains("<code>"), "BL2637: code tag preserved");
    assert!(result.contains("<a"), "BL2637: a tag preserved");
    assert!(result.contains("https://example.com"), "BL2637: safe href preserved");
}

/// BL2637: sanitize_markdown preserves plain text and markdown syntax.
#[test]
fn bl2637_sanitize_preserves_markdown_syntax() {
    let input = "# Heading\n\n- Item 1\n- Item 2\n\n**bold** and *italic*\n\n`inline code`";
    let result = sanitize_markdown(input);
    assert_eq!(result, input, "BL2637: pure markdown must pass through unchanged");
}

/// BL2637: sanitize_markdown handles nested dangerous elements.
#[test]
fn bl2637_sanitize_handles_nested_scripts() {
    let input = "Before <script>nested <b>bold</b> content</script> After";
    let result = sanitize_markdown(input);
    assert!(!result.contains("script"), "BL2637: outer script stripped");
    assert!(!result.contains("nested"), "BL2637: nested content stripped");
    assert!(result.contains("Before"), "BL2637: text before preserved");
    assert!(result.contains("After"), "BL2637: text after preserved");
}

/// BL2637: sanitize_markdown handles empty and whitespace-only input.
#[test]
fn bl2637_sanitize_handles_empty_input() {
    assert_eq!(sanitize_markdown(""), "", "BL2637: empty input returns empty");
    assert_eq!(sanitize_markdown("   "), "   ", "BL2637: whitespace preserved");
}

/// BL2637: sanitize_markdown handles malformed/unclosed tags gracefully.
#[test]
fn bl2637_sanitize_handles_malformed_tags() {
    let input = "Text <unclosed tag more text";
    let result = sanitize_markdown(input);
    assert!(result.contains("Text"), "BL2637: text before malformed tag preserved");
    // Malformed tag should be emitted as-is rather than crashing.
    assert!(result.contains("<unclosed"), "BL2637: malformed tag emitted as-is");
}

/// BL2637: max-height constant is exactly 240 px per spec.
#[test]
fn bl2637_max_height_is_240px() {
    assert_eq!(CHANGELOG_MAX_HEIGHT, 240, "BL2637: changelog max-height must be 240 px");
}

/// BL2637: body text size is exactly 13 px per look-and-feel.md §0.
#[test]
fn bl2637_body_size_is_13px() {
    assert!((CHANGELOG_BODY_SIZE - 13.0).abs() < f32::EPSILON, "BL2637: body size must be 13 px, got {}", CHANGELOG_BODY_SIZE);
}

/// BL2637: heading text size is exactly 15 px with weight 600 per spec.
#[test]
fn bl2637_heading_size_is_15px() {
    assert!((CHANGELOG_HEADING_SIZE - 15.0).abs() < f32::EPSILON, "BL2637: heading size must be 15 px, got {}", CHANGELOG_HEADING_SIZE);
}

/// BL2637: heading size is larger than body size (visual hierarchy).
#[test]
fn bl2637_heading_larger_than_body() {
    assert!(CHANGELOG_HEADING_SIZE > CHANGELOG_BODY_SIZE, "BL2637: heading ({}) must be larger than body ({})", CHANGELOG_HEADING_SIZE, CHANGELOG_BODY_SIZE);
}

/// BL2637: sanitize preserves case sensitivity in tag names for safe elements.
#[test]
fn bl2637_sanitize_case_insensitive_tag_matching() {
    let input = "<SCRIPT>bad</SCRIPT><Style>css</Style><IFRAME>x</IFRAME>";
    let result = sanitize_markdown(input);
    assert!(!result.to_lowercase().contains("script"), "BL2637: uppercase SCRIPT stripped");
    assert!(!result.to_lowercase().contains("style"), "BL2637: mixed-case Style stripped");
    assert!(!result.to_lowercase().contains("iframe"), "BL2637: uppercase IFRAME stripped");
}

/// BL2637: sanitize preserves self-closing safe tags.
#[test]
fn bl2637_sanitize_preserves_self_closing_tags() {
    let input = "Line 1<br/>Line 2<hr />End";
    let result = sanitize_markdown(input);
    assert!(result.contains("<br"), "BL2637: br self-closing tag preserved");
    assert!(result.contains("<hr"), "BL2637: hr self-closing tag preserved");
}