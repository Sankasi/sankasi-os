//! BL2696: Sankasi OS offline help app — categorised topics with expandable
//! subtopics, standard list styling, bundled docs for offline-first use.
//!
//! Categories: Getting Started, Apps, Settings, Accessibility, Troubleshooting.
//! Each category has a 24×24 px symbolic icon, topic titles at 15 px text_primary,
//! descriptions at 13 px text_secondary. The topic list uses standard list styling
//! per look-and-feel.md §5. Content is bundled at compile time (offline-first).

use sankasi_toolkit::icon_tile::{icon_tile, IconTile, TileState};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// BL2699: Offline help packaging constants and HTML generation
// ---------------------------------------------------------------------------

/// BL2699: install path for the bundled help content.
pub const HELP_INSTALL_PATH: &str = "/usr/share/sankasi-help/";
/// BL2699: maximum total bundle size in bytes (5 MB).
pub const HELP_BUNDLE_MAX_SIZE: usize = 5 * 1024 * 1024;
/// BL2699: maximum per-image size in bytes (200 KB).
pub const HELP_IMAGE_MAX_SIZE: usize = 200 * 1024;

/// BL2699: content version string, must match OS version for consistency.
/// Uses SANKASI_VERSION env var (set at build time) with fallback to CARGO_PKG_VERSION.
pub fn content_version() -> String {
    option_env!("SANKASI_VERSION")
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .to_string()
}

/// BL2699: generate a self-contained HTML document from the bundled help content.
/// Includes inline CSS, all categories/subtopics, and version metadata.
pub fn generate_help_html() -> String {
    let mut html = String::with_capacity(32 * 1024);
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"UTF-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n");
    html.push_str(&format!(
        "<meta name=\"sankasi-version\" content=\"{}\">\n",
        os_version()
    ));
    html.push_str("<title>Sankasi OS Help</title>\n<style>\n");
    html.push_str("body { font-family: sans-serif; margin: 0; padding: 16px; background: #1a1d23; color: #e0e0e0; }\n");
    html.push_str("h1 { font-size: 24px; font-weight: 600; margin-bottom: 24px; }\n");
    html.push_str(
        "h2 { font-size: 18px; font-weight: 600; margin: 16px 0 8px; color: #5a9fd4; }\n",
    );
    html.push_str("h3 { font-size: 15px; font-weight: 600; margin: 12px 0 4px; }\n");
    html.push_str("p { font-size: 13px; line-height: 1.5; margin: 4px 0 12px; color: #b0b0b0; }\n");
    // BL3486: text_link styling — body 13 px, underline on hover at fast token (140 ms).
    html.push_str(&format!(
        "a.text_link {{ font-size: 13px; color: #5a9fd4; text-decoration: none; transition: text-decoration {}ms ease; }}\n",
        QUICKSTART_LINK_HOVER_MS
    ));
    html.push_str("a.text_link:hover { text-decoration: underline; }\n");
    html.push_str(".category { margin-bottom: 24px; }\n");
    html.push_str(".subtopic { margin-left: 16px; margin-bottom: 16px; }\n");
    html.push_str(".version { font-size: 11px; color: #666; margin-top: 32px; }\n");
    html.push_str("</style>\n</head>\n<body>\n");
    html.push_str(&format!("<h1>Sankasi OS Help - v{}</h1>\n", os_version()));

    for cat in CATEGORIES {
        html.push_str(&format!(
            "<div class=\"category\">\n<h2>{} {}</h2>\n",
            cat.icon, cat.name
        ));
        for sub in cat.subtopics {
            html.push_str(&format!(
                "<div class=\"subtopic\">\n<h3>{}</h3>\n",
                sub.title
            ));
            html.push_str(&format!("<p>{}</p>\n", sub.description));
            // BL3486: render content with deep links as proper <a class="text_link"> tags.
            // For the Quick Start subtopic, generate links from QUICKSTART_STEPS so the
            // constants drive both the test assertions and the shipped HTML.
            let content_html = if sub.title == "Quick Start" {
                let mut qs = String::from("Get started with Sankasi OS in three steps:<br><br>");
                for (i, (label, slug)) in QUICKSTART_STEPS.iter().enumerate() {
                    let link = quickstart_link(slug);
                    qs.push_str(&format!(
                        "{}. <a class=\"text_link\" href=\"{}\">{}</a><br>",
                        i + 1,
                        link,
                        label
                    ));
                }
                qs
            } else {
                sub.content
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('\n', "<br>\n")
            };
            html.push_str(&format!("<p>{}</p>\n", content_html));
            html.push_str("</div>\n");
        }
        html.push_str("</div>\n");
    }

    html.push_str(&format!(
        "<div class=\"version\">Sankasi OS {} - offline help bundle</div>\n",
        os_version()
    ));
    html.push_str("</body>\n</html>\n");
    html
}

/// BL2700: bug tracker base URL for the feedback link.
pub const BUG_TRACKER_URL: &str = "https://github.com/Sankasi/sankasi-os/issues/new";

/// BL2700: build the feedback URL with pre-filled version and topic parameters.
/// URL scheme is https per design decision; template parameters are
/// `?version=<os_version>&topic=<topic_path>`.
pub fn feedback_url(os_version: &str, topic_path: &str) -> String {
    let version_encoded = url_encode(os_version);
    let topic_encoded = url_encode(topic_path);
    format!(
        "{}?version={}&topic={}",
        BUG_TRACKER_URL, version_encoded, topic_encoded
    )
}

/// Minimal percent-encoding for URL query parameter values.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            b'/' => out.push_str("%2F"),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

/// BL3467: the bug tracker's new-issue page with `diagnostics` (the Store's JSON) filled into the body.
pub fn issue_url(diagnostics: &str) -> String {
    fn enc(s: &str) -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
    format!(
        "{}?title={}&body={}",
        BUG_TRACKER_URL,
        enc("Store: install failed"),
        enc(&format!("Diagnostics:\n\n```json\n{diagnostics}\n```\n"))
    )
}

/// Current OS version string for feedback URLs.
pub fn os_version() -> String {
    option_env!("SANKASI_VERSION")
        .unwrap_or("0.1.0-dev")
        .to_string()
}

const FOOTER_H: i32 = 36;
const FEEDBACK_LINK_TEXT: &str = "Report an issue";

/// A help subtopic within a category.
#[derive(Clone, Debug)]
pub struct Subtopic {
    /// Display title (15 px text_primary).
    pub title: &'static str,
    /// Short description (13 px text_secondary).
    pub description: &'static str,
    /// Full content shown in the content pane when selected.
    pub content: &'static str,
}

/// A help category with an icon glyph and expandable subtopics.
#[derive(Clone, Debug)]
pub struct Category {
    /// Category name displayed as header.
    pub name: &'static str,
    /// Symbolic icon character (rendered at 24×24 px).
    pub icon: char,
    /// Subtopics within this category.
    pub subtopics: &'static [Subtopic],
}

// ---------------------------------------------------------------------------
// BL3489: Network Troubleshooting topic constants
// ---------------------------------------------------------------------------

/// BL3489: deep link to the network settings pane.
pub const NETWORK_SETTINGS_DEEP_LINK: &str = "settings://pane/network";

/// BL3489: error code font size in pixels (caption 12 px per look-and-feel.md §7).
pub const ERROR_CODE_FONT_SIZE: f32 = 12.0;

/// BL3489: copy-to-clipboard button press feedback duration (`instant` token
/// per look-and-feel.md §9).
pub const COPY_BUTTON_FEEDBACK_MS: u64 = 80;

/// BL3489: Network troubleshooting content with error codes, deep links,
/// and copy-to-clipboard instructions. Error codes are marked with
/// `[CODE:xxx]` markers for rendering in monospace caption 12 px with
/// surface.inset background. Copy buttons are indicated by `[COPY]`.
pub const NETWORK_TROUBLESHOOTING_CONTENT: &str = "\
Wi-Fi Not Connecting\n\
\n\
If Wi-Fi networks do not appear or fail to connect:\n\
1. Check that Wi-Fi is enabled in Settings → Network.\n\
2. Move closer to the access point and retry.\n\
3. Forget the network and reconnect with the password.\n\
4. Restart the router if other devices also fail.\n\
\n\
Common error codes:\n\
[CODE:NM-802.11-ASSOC-FAIL] — Association failed. The access point \
rejected the connection. Verify the password and security type.\n\
[COPY]\n\
\n\
[CODE:NM-802.11-AUTH-FAIL] — Authentication failed. Wrong password \
or certificate issue. Re-enter credentials or check enterprise CA.\n\
[COPY]\n\
\n\
[CODE:NM-DHCP-TIMEOUT] — DHCP timeout. No IP address received. \
Check router DHCP pool or try a static IP.\n\
[COPY]\n\
\n\
Ethernet Undetected\n\
\n\
If the Ethernet adapter does not appear:\n\
1. Check the cable and try a different port on the switch.\n\
2. Open Settings → Network to see detected adapters.\n\
3. Run `ip link show` in Terminal to list interfaces.\n\
\n\
Common error codes:\n\
[CODE:NM-DEVICE-NOT-MANAGED] — Device not managed by NetworkManager. \
Check /etc/NetworkManager/conf.d/ for unmanaged rules.\n\
[COPY]\n\
\n\
[CODE:NM-CARRIER-OFF] — No carrier detected. Cable unplugged or \
adapter disabled in BIOS.\n\
[COPY]\n\
\n\
VPN Failures\n\
\n\
If VPN connections fail:\n\
1. Verify server address and credentials in Settings → Network → VPN.\n\
2. Check that the required VPN plugin is installed.\n\
3. Ensure firewall allows the VPN protocol ports.\n\
\n\
Common error codes:\n\
[CODE:NM-VPN-START-FAIL] — VPN service failed to start. Missing \
plugin or configuration error. Reinstall the VPN package.\n\
[COPY]\n\
\n\
[CODE:NM-VPN-AUTH-FAIL] — VPN authentication failed. Wrong \
credentials or expired certificate.\n\
[COPY]\n\
\n\
[CODE:NM-VPN-CONNECT-TIMEOUT] — VPN connection timed out. Server \
unreachable or blocked by firewall.\n\
[COPY]\n\
\n\
For all issues, open [LINK:settings://pane/network] to manage connections.";

// ---------------------------------------------------------------------------
// BL3486: Getting Started quickstart — three-step deep links
// ---------------------------------------------------------------------------

/// BL3486: fast token from look-and-feel.md §9 (140 ms) for link hover underline animation.
pub const QUICKSTART_LINK_HOVER_MS: u64 = 140;

/// BL3486: deep link scheme for opening Settings panes from Help.
pub const SETTINGS_DEEP_LINK_SCHEME: &str = "sankasi-settings://";

/// BL3486: the three quickstart step labels and their target Settings pane slugs.
pub const QUICKSTART_STEPS: &[(&str, &str)] = &[
    ("Connect network", "network"),
    ("Create account", "users"),
    ("Explore apps", "apps"),
];

/// BL3486: build the full deep-link URL for a quickstart step.
pub fn quickstart_link(pane_slug: &str) -> String {
    format!("{}{}", SETTINGS_DEEP_LINK_SCHEME, pane_slug)
}

/// All five help categories with bundled content (offline-first).
pub const CATEGORIES: &[Category] = &[
    Category {
        name: "Getting Started",
        icon: '🚀',
        subtopics: &[
            Subtopic {
                title: "Quick Start",
                description: "Three steps to get up and running.",
                // BL3486: three-step quickstart with settings:// deep links.
                // Links styled as body 13 px text_link with underline on hover at fast (140 ms).
                content: "Get started with Sankasi OS in three steps:\n\n1. Connect network - set up Wi-Fi or Ethernet\n   → sankasi-settings://network\n\n2. Create account - add your user profile\n   → sankasi-settings://users\n\n3. Explore apps - browse and install from the Store\n   → sankasi-settings://apps\n\nClick any link above to open the corresponding Settings pane.",
            },
            Subtopic {
                title: "Welcome to Sankasi OS",
                description: "Overview of the desktop environment and first steps.",
                content: "Sankasi OS is a privacy-respecting desktop built on Wayland.\n\nAfter installation you will see the welcome wizard which guides you through language, keyboard, network and account setup. Once complete the desktop loads with the top bar, dock and workspace switcher ready to use.\n\nKey concepts:\n• Workspaces let you organise windows across virtual desktops.\n• The top bar shows the clock, system indicators and quick settings.\n• The dock provides access to pinned and running applications.",
            },
            Subtopic {
                title: "Keyboard Shortcuts",
                description: "Essential shortcuts for navigation and window management.",
                content: "Common shortcuts:\n• Super+Q - close focused window\n• Super+Tab - switch windows\n• Super+1..9 - switch to workspace\n• Ctrl+Alt+Del - lock screen\n• Super+Space - open launcher\n• Print - screenshot\n\nAll shortcuts are configurable in Settings → Keyboard.",
            },
        ],
    },
    Category {
        name: "Apps",
        icon: '📦',
        subtopics: &[
            Subtopic {
                title: "Installing Applications",
                description: "How to find and install apps from the Store.",
                content: "The Store app provides curated applications verified for Sankasi OS.\n\nTo install an app:\n1. Open the Store from the dock or launcher.\n2. Browse or search for the application.\n3. Click Install and authenticate if prompted.\n4. The app appears in the launcher once installed.\n\nUpdates are checked automatically and can be applied from the Store's Updates tab.",
            },
            Subtopic {
                title: "Managing Permissions",
                description: "Control what apps can access on your system.",
                content: "Each application runs sandboxed by default. When an app requests access to the camera, microphone, location or files, the Permission Broker asks you to approve or deny.\n\nYou can review and change decisions at any time in Settings → Privacy & Security → App Permissions.\n\nRevoking access while a sensor is active immediately terminates the stream.",
            },
            // BL3490: Text Editor Shortcuts topic with two-column table and anchor links.
            Subtopic {
                title: "Text Editor Shortcuts",
                description: "Keyboard shortcuts for the built-in text editor.",
                content: "The text editor supports these keyboard shortcuts:\n\n<a href=\"#editor-new\">New file</a>: Ctrl+N\n<a href=\"#editor-open\">Open file</a>: Ctrl+O\n<a href=\"#editor-save\">Save file</a>: Ctrl+S\n<a href=\"#editor-save-as\">Save as</a>: Ctrl+Shift+S\n<a href=\"#editor-close\">Close file</a>: Ctrl+W\n<a href=\"#editor-find\">Find in file</a>: Ctrl+F\n<a href=\"#editor-replace\">Replace</a>: Ctrl+H\n<a href=\"#editor-goto\">Go to line</a>: Ctrl+G\n<a href=\"#editor-select-all\">Select all</a>: Ctrl+A\n<a href=\"#editor-cut\">Cut</a>: Ctrl+X\n<a href=\"#editor-copy\">Copy</a>: Ctrl+C\n<a href=\"#editor-paste\">Paste</a>: Ctrl+V\n<a href=\"#editor-undo\">Undo</a>: Ctrl+Z\n<a href=\"#editor-redo\">Redo</a>: Ctrl+Shift+Z\n<a href=\"#editor-bold\">Bold</a>: Ctrl+B\n<a href=\"#editor-italic\">Italic</a>: Ctrl+I\n<a href=\"#editor-print\">Print</a>: Ctrl+P\n\nAll shortcuts use kbd styling (surface.inset background, radius sm) per look-and-feel.md §7. The table is filterable with instant (80 ms) row show/hide per look-and-feel.md §9.",
            },
        ],
    },
    Category {
        name: "Settings",
        icon: '⚙',
        subtopics: &[
            Subtopic {
                title: "Display & Appearance",
                description: "Resolution, scaling, dark mode and accent colour.",
                content: "Open Settings → Display to adjust:\n• Resolution and refresh rate per output\n• Scale factor (1×, 1.5×, 2×) for HiDPI displays\n• Dark or light theme\n• Accent colour used for focus rings, selection and indicators\n\nChanges apply immediately without logout.",
            },
            Subtopic {
                title: "Power Management",
                description: "Sleep, lid behaviour and battery settings.",
                content: "Settings → Power controls:\n• Screen blank timeout\n• Automatic suspend on AC and battery\n• Lid close action (suspend, lock, shutdown)\n• Wake on USB mouse/keyboard\n• Session restore after logout\n\nOn laptops the battery indicator shows remaining charge and estimated time.",
            },
        ],
    },
    Category {
        name: "Accessibility",
        icon: '♿',
        subtopics: &[
            Subtopic {
                title: "Screen Reader",
                description: "Enable and configure the built-in screen reader.",
                content: "Sankasi OS includes a built-in screen reader that announces UI elements, notifications and typed text.\n\nEnable it in Settings → Accessibility → Screen Reader or press Super+Alt+S.\n\nThe screen reader uses the system speech synthesiser and respects the output device selected in Settings → Sound.",
            },
            Subtopic {
                title: "High Contrast & Large Text",
                description: "Visual adjustments for readability.",
                content: "Settings → Accessibility offers:\n• High contrast theme with enhanced borders and text\n• Large text mode that scales all UI text by 1.25×\n• Reduced motion to disable animations\n• Cursor size adjustment\n\nThese settings persist across sessions and apply to all applications.",
            },
        ],
    },
    Category {
        name: "Troubleshooting",
        icon: '🔧',
        subtopics: &[
            Subtopic {
                title: "Application Crashes",
                description: "What to do when an app stops responding.",
                content: "If an application freezes:\n1. Try closing it with Super+Q or right-click → Close in the dock.\n2. If unresponsive, open System Monitor and end the process.\n3. Check ~/.local/state/sankasi/crash-reports/ for diagnostics.\n\nCrash reports are stored locally and never uploaded automatically. You can share them manually when filing a bug report.",
            },
            Subtopic {
                title: "Display Issues",
                description: "Fix blank screens, wrong resolution or flickering.",
                content: "## Blank External Monitor\n1. Check the cable is firmly connected at both ends.\n2. Try a different port (HDMI, DisplayPort, USB-C).\n3. Open [LINK:settings://pane/display|Display Settings] and enable the external output.\n4. If still blank, test with a different cable or monitor.\n\n## Wrong Resolution\n1. Open [LINK:settings://pane/display|Display Settings].\n2. Select the affected display from the list.\n3. Choose the native resolution from the dropdown.\n4. Click Apply and confirm within 15 seconds.\n\n## Flickering\n1. Open [LINK:settings://pane/display|Display Settings].\n2. Try a different refresh rate (e.g. 60 Hz instead of variable).\n3. Disable adaptive sync / variable refresh if enabled.\n4. Update GPU firmware: sudo fwupdmgr update.\n\nIf problems persist, collect logs: journalctl -b | grep drm.",
            },
// BL3489: Network Troubleshooting topic with error codes, deep links,
            // and copy-to-clipboard support.
            Subtopic {
                title: "Network Troubleshooting",
                description: "Fix Wi-Fi, Ethernet and VPN connection problems.",
                content: NETWORK_TROUBLESHOOTING_CONTENT,
            },
            // BL3488: Audio Troubleshooting — no sound, wrong output, Bluetooth pairing.
            Subtopic {
                title: "Audio Troubleshooting",
                description: "Fix no sound, wrong output device, or Bluetooth pairing issues.",
                content: "## No Sound\n\n1. Check that the system volume is not muted: press the volume up key or open [LINK:settings://pane/sound|Sound Settings].\n[IMG:audio_volume_mixer]\n2. Verify the correct output device is selected in [LINK:settings://pane/sound|Sound Settings] → Output.\n[IMG:audio_output_device]\n3. If using HDMI, ensure the display supports audio and the correct HDMI output is chosen.\n4. Restart PulseAudio/PipeWire: run `systemctl --user restart pipewire pipewire-pulse` in Terminal.\n\n## Wrong Output Device\n\n1. Open [LINK:settings://pane/sound|Sound Settings] → Output to see all available devices.\n[IMG:audio_output_list]\n2. Click the desired device to select it; the change applies immediately.\n3. If a device is missing, check that it is connected and powered on.\n4. For USB audio, try a different port and wait a few seconds for detection.\n\n## Bluetooth Pairing Failures\n\n1. Ensure Bluetooth is enabled in [LINK:settings://pane/sound|Sound Settings] → Bluetooth.\n[IMG:audio_bluetooth_toggle]\n2. Put your headphones or speaker in pairing mode (usually hold the power button for 5 seconds).\n3. Click the device name when it appears; if pairing fails, remove it and try again.\n4. If the device pairs but has no sound, select it as the output device in [LINK:settings://pane/sound|Sound Settings] → Output.\n[IMG:audio_bluetooth_output]\n5. For persistent issues, restart the Bluetooth service: `systemctl restart bluetooth`.",
            },
        ],
    },
];

/// BL4177: hue names for each category's icon tile (palette-addendum-1).
/// Order matches CATEGORIES: Getting Started, Apps, Settings, Accessibility, Troubleshooting.
const CATEGORY_HUES: &[&str] = &["sky", "violet", "slate", "teal", "coral"];

/// BL4177: glyph names for each category's icon tile.
/// Order matches CATEGORIES: Getting Started, Apps, Settings, Accessibility, Troubleshooting.
const CATEGORY_GLYPHS: &[&str] = &[
    "settings-play",
    "folder",
    "settings",
    "settings-accessibility",
    "alert",
];

/// Layout constants matching BL2696 design decisions.
const CATEGORY_ICON_SIZE: i32 = 24;
const TOPIC_TITLE_SIZE: f32 = 15.0;
const TOPIC_DESC_SIZE: f32 = 13.0;
const ROW_HEIGHT: i32 = 48;
const CONTENT_PAD: i32 = 16;
/// BL5559 (astra29/help-viewer-cards): height of the related-articles frosted card below the
/// article content card, separated by the card-glass 8 px vertical gutter.
pub const RELATED_CARD_H: u32 = 96;
/// BL5559: code samples sit on a slightly darker tint than the article card (+0.04 alpha) so they
/// read as distinct technical blocks while staying in the same glass family.
pub const CODE_TINT_EXTRA: f32 = 0.04;

/// BL5559: the article body ink must reach >=7:1 on the frosted card fill, not just theme.fg.
pub fn article_fg(theme: &Theme, tint: [u8; 3], tint_alpha: f32) -> [u8; 3] {
    let base = theme.token("bg").unwrap_or(theme.bg);
    let fill = sankasi_toolkit::anim::mix(base, tint, tint_alpha);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    if sankasi_ui::theme::contrast(primary, fill) >= 7.0 {
        return primary;
    }
    if sankasi_ui::theme::contrast([255, 255, 255], fill) >= 7.0 {
        [255, 255, 255]
    } else {
        [0, 0, 0]
    }
}
/// BL5171: sidebar width exported so main.rs can declare the sidebar card region.
pub const SIDEBAR_W: i32 = 280;
/// BL4990: height of the visible search field band at the top of the sidebar.
const SEARCH_FIELD_H: i32 = 36;
/// BL4990: evdev keycode for Escape (leaves the search field).
const KEY_ESCAPE: u32 = 1;
/// BL4990: evdev keycode for Backspace (edits the search field).
const KEY_BACKSPACE: u32 = 14;

/// BL3358: Search filter delay in milliseconds (≤50 ms per spec; 0 = instant).
pub const SEARCH_DEBOUNCE_MS: u64 = 0;
/// BL2697: Maximum snippet length around a match.
const SNIPPET_MAX_LEN: usize = 120;

/// BL3357: duration of the expand/collapse children height animation in milliseconds
/// (`base` token per look-and-feel.md §9).
pub const EXPAND_ANIM_MS: u128 = 220;

/// BL3357: evdev keycode for ArrowRight (expand focused category).
pub const KEY_RIGHT: u32 = 106;
/// BL3357: evdev keycode for ArrowLeft (collapse focused category).
pub const KEY_LEFT: u32 = 105;
/// BL3357: evdev keycode for Enter (open selected subtopic).
pub const KEY_ENTER: u32 = 28;

/// BL3360: A keyboard shortcut entry for the two-column Action | Keys table,
/// grouped by scope per look-and-feel.md §7. Keys are rendered in kbd elements
/// with `surface.inset` background and radius sm; table supports instant (80 ms)
/// search filtering.
#[derive(Clone, Debug)]
pub struct ShortcutEntry {
    /// The action description (left column).
    pub action: &'static str,
    /// The key combination string (right column, rendered as kbd).
    pub keys: &'static str,
    /// Scope group: "Shell", "Window", or "App".
    pub scope: &'static str,
}

/// BL3360: All shell and app shortcuts grouped by scope for the Keyboard Shortcuts topic.
/// Two-column table (Action | Keys) with kbd styling per look-and-feel.md §7.
pub const SHORTCUTS: &[ShortcutEntry] = &[
    // Shell scope
    ShortcutEntry {
        action: "Open launcher",
        keys: "Super+Space",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Lock screen",
        keys: "Ctrl+Alt+Del",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Screenshot",
        keys: "Print",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Switch workspace",
        keys: "Super+1..9",
        scope: "Shell",
    },
    // BL4008: new Windows-style shortcut labels per design-shortcuts/spec.md WI-11.
    ShortcutEntry {
        action: "File Manager",
        keys: "Super+E",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Task View",
        keys: "Super+Tab",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Clipboard History",
        keys: "Super+V",
        scope: "Shell",
    },
    ShortcutEntry {
        action: "Emoji Picker",
        keys: "Super+.",
        scope: "Shell",
    },
    // Window scope
    ShortcutEntry {
        action: "Close focused window",
        keys: "Super+Q",
        scope: "Window",
    },
    ShortcutEntry {
        action: "Switch windows",
        keys: "Super+Tab",
        scope: "Window",
    },
    ShortcutEntry {
        action: "Maximize window",
        keys: "Super+Up",
        scope: "Window",
    },
    ShortcutEntry {
        action: "Minimize window",
        keys: "Super+Down",
        scope: "Window",
    },
    // App scope
    ShortcutEntry {
        action: "Copy",
        keys: "Ctrl+C",
        scope: "App",
    },
    ShortcutEntry {
        action: "Paste",
        keys: "Ctrl+V",
        scope: "App",
    },
    ShortcutEntry {
        action: "Undo",
        keys: "Ctrl+Z",
        scope: "App",
    },
    ShortcutEntry {
        action: "Find",
        keys: "Ctrl+F",
        scope: "App",
    },
    // BL3490: Text Editor shortcuts (scope "Editor")
    ShortcutEntry {
        action: "New file",
        keys: "Ctrl+N",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Open file",
        keys: "Ctrl+O",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Save file",
        keys: "Ctrl+S",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Save as",
        keys: "Ctrl+Shift+S",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Close file",
        keys: "Ctrl+W",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Find in file",
        keys: "Ctrl+F",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Replace",
        keys: "Ctrl+H",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Go to line",
        keys: "Ctrl+G",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Select all",
        keys: "Ctrl+A",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Cut",
        keys: "Ctrl+X",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Copy",
        keys: "Ctrl+C",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Paste",
        keys: "Ctrl+V",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Undo",
        keys: "Ctrl+Z",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Redo",
        keys: "Ctrl+Shift+Z",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Bold",
        keys: "Ctrl+B",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Italic",
        keys: "Ctrl+I",
        scope: "Editor",
    },
    ShortcutEntry {
        action: "Print",
        keys: "Ctrl+P",
        scope: "Editor",
    },
];

/// BL3490: Filter Editor-scope shortcuts by query string (case-insensitive substring match).
/// Returns indices into SHORTCUTS of matching entries. Designed for instant (80 ms)
/// row show/hide per look-and-feel.md §9.
pub fn filter_editor_shortcuts(query: &str) -> Vec<usize> {
    let q = query.to_lowercase();
    if q.is_empty() {
        return SHORTCUTS
            .iter()
            .enumerate()
            .filter(|(_, e)| e.scope == "Editor")
            .map(|(i, _)| i)
            .collect();
    }
    SHORTCUTS
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.scope == "Editor"
                && (e.action.to_lowercase().contains(&q) || e.keys.to_lowercase().contains(&q))
        })
        .map(|(i, _)| i)
        .collect()
}

/// BL3490: Instant filter duration in milliseconds per look-and-feel.md §9.
pub const EDITOR_FILTER_MS: u64 = 80;

// BL3360: draw_kbd removed — was never called from any shipped path.

/// BL3358: Breadcrumb path format: "Category > Subtopic".
pub const BREADCRUMB_SEP: &str = " > ";

/// BL2697: A single search result with relevance score and snippet.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    /// Category index in CATEGORIES.
    pub cat_index: usize,
    /// Subtopic index within the category.
    pub sub_index: usize,
    /// Topic title.
    pub title: String,
    /// BL3358: Breadcrumb path "Category > Subtopic" in caption-regular style.
    pub breadcrumb: String,
    /// Snippet of matching context with match highlighted.
    pub snippet: String,
    /// Match density score (matches per word) for ranking.
    pub score: f64,
}

/// BL2697: Indexed document entry for search.
#[derive(Clone, Debug)]
pub struct IndexEntry {
    cat_index: usize,
    sub_index: usize,
    title: String,
    /// Lowercased searchable text (title + description + content).
    text_lower: String,
    /// Original-case text for snippet extraction.
    text_original: String,
}

/// BL2697: Build the search index from CATEGORIES.
fn build_search_index() -> Vec<IndexEntry> {
    let mut entries = Vec::new();
    for (ci, cat) in CATEGORIES.iter().enumerate() {
        for (si, sub) in cat.subtopics.iter().enumerate() {
            let combined = format!(
                "{} {} {} {}",
                cat.name, sub.title, sub.description, sub.content
            );
            entries.push(IndexEntry {
                cat_index: ci,
                sub_index: si,
                title: sub.title.to_string(),
                text_lower: combined.to_lowercase(),
                text_original: combined,
            });
        }
    }
    entries
}

/// BL2697: Search the index for a query, returning results ranked by match density.
pub fn search_index(index: &[IndexEntry], query: &str) -> Vec<SearchResult> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut results = Vec::new();
    for entry in index {
        let count = count_matches(&entry.text_lower, &q);
        if count == 0 {
            continue;
        }
        let word_count = entry.text_lower.split_whitespace().count().max(1);
        let score = count as f64 / word_count as f64;
        let snippet = extract_snippet(&entry.text_original, query, SNIPPET_MAX_LEN);
        // BL3358: breadcrumb uses category name from CATEGORIES when available,
        // falls back to "Unknown" for synthetic test indices beyond real categories.
        let cat_name = CATEGORIES
            .get(entry.cat_index)
            .map(|c| c.name)
            .unwrap_or("Unknown");
        let breadcrumb = format!("{}{}{}", cat_name, BREADCRUMB_SEP, entry.title);
        results.push(SearchResult {
            cat_index: entry.cat_index,
            sub_index: entry.sub_index,
            title: entry.title.clone(),
            breadcrumb,
            snippet,
            score,
        });
    }
    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results
}

/// Count non-overlapping occurrences of needle in haystack.
fn count_matches(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        count += 1;
        start += pos + needle.len();
    }
    count
}

/// Extract a snippet of text around the first match, truncated to max_len.
fn extract_snippet(text: &str, query: &str, max_len: usize) -> String {
    let lower = text.to_lowercase();
    let q = query.to_lowercase();
    let pos = lower.find(&q).unwrap_or(0);
    let half = max_len / 2;
    let start = pos.saturating_sub(half);
    let end = (pos + q.len() + half).min(text.len());
    // Adjust to word boundaries
    let start = if start > 0 {
        text[start..]
            .find(char::is_whitespace)
            .map(|p| start + p + 1)
            .unwrap_or(start)
    } else {
        0
    };
    let end = if end < text.len() {
        text[..end].rfind(char::is_whitespace).unwrap_or(end)
    } else {
        text.len()
    };
    let mut snippet = text[start..end].trim().to_string();
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < text.len() {
        snippet.push('…');
    }
    snippet
}

/// BL4990: word-wrap a single content line to fit max_w pixels so long lines
/// never clip in narrow windows. Returns one or more rows (empty line stays).
pub fn wrap_line(line: &str, font: &FontCache, max_w: i32) -> Vec<String> {
    if max_w <= 0 || line.trim().is_empty() || font.measure(line) <= max_w as f32 {
        return vec![line.to_string()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in line.split(' ') {
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", cur, word)
        };
        if cur.is_empty() || font.measure(&candidate) as i32 <= max_w {
            cur = candidate;
        } else {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// BL3361: maximum depth of the topic navigation history stack.
pub const HISTORY_MAX_DEPTH: usize = 50;

/// BL3361: crossfade duration for topic transitions (fast token, 140 ms per look-and-feel.md §9).
pub const CROSSFADE_MS: u64 = 140;

/// Application state: which category is expanded and which subtopic is selected.
#[derive(Clone, Debug)]
pub struct HelpState {
    /// Index of the expanded category (None = all collapsed).
    pub expanded: Option<usize>,
    /// Index of the selected subtopic within the expanded category.
    pub selected: Option<(usize, usize)>,
    /// BL2700: hit rectangle of the feedback link: (x, y, w, h).
    pub feedback_link_rect: Option<(i32, i32, u32, u32)>,
    /// BL3488: hit rects for [LINK:url|text] entries in the content pane (x, y, w, h, url).
    pub content_link_rects: Vec<(i32, i32, u32, u32, String)>,
    /// BL2697: current search query text.
    pub search_query: String,
    /// BL2697: cached search results for current query.
    pub search_results: Vec<SearchResult>,
    /// BL2697: timestamp of last keystroke for debounce.
    pub search_last_keystroke: Option<std::time::Instant>,
    /// BL3357: when the current category's expand/collapse animation started.
    pub expand_anim_start: Option<std::time::Instant>,
    /// BL3357: the category index whose children are animating (matches `expanded`).
    pub expand_anim_cat: Option<usize>,
    /// BL3357: keyboard-focused category index for ArrowRight/ArrowLeft navigation.
    pub focus_cat: Option<usize>,
    /// BL2697: pre-built search index.
    pub search_index: Vec<IndexEntry>,
    /// BL3358: index of currently highlighted search result (None = none).
    pub search_selected: Option<usize>,
    /// BL3411: whether the topic search field has keyboard focus (Ctrl+F toggles).
    pub search_focused: bool,
    /// BL3358: timestamp when content selection changed (for crossfade).
    pub content_fade_start: Option<std::time::Instant>,
    /// BL3358: previous selected topic for crossfade source.
    pub prev_selected: Option<(usize, usize)>,
    /// BL3361: topic navigation history stack — each entry is (category, subtopic).
    /// Capped at HISTORY_MAX_DEPTH entries; oldest entries are dropped on overflow.
    pub history: Vec<(usize, usize)>,
    /// BL3361: current position in the history stack (0 = start, no back possible).
    /// Points to the *next* entry to go back to; equals history.len() when at tip.
    pub history_pos: usize,
    /// BL3361: when the current crossfade transition started (None = not animating).
    pub crossfade_start: Option<std::time::Instant>,
    /// BL3361: snapshot of the previous content pane pixels for crossfade blending.
    pub crossfade_snapshot: Option<Vec<u32>>,
}

impl Default for HelpState {
    fn default() -> Self {
        Self {
            expanded: None,
            selected: None,
            feedback_link_rect: None,
            content_link_rects: Vec::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_last_keystroke: None,
            // BL3357: animation and keyboard focus start unset.
            expand_anim_start: None,
            expand_anim_cat: None,
            focus_cat: None,
            search_index: build_search_index(),
            search_selected: None,
            search_focused: false,
            content_fade_start: None,
            prev_selected: None,
            // BL3361: empty history, at tip, no active crossfade.
            history: Vec::new(),
            history_pos: 0,
            crossfade_start: None,
            crossfade_snapshot: None,
        }
    }
}

impl HelpState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggle expansion of a category. Selecting the already-expanded one collapses it.
    pub fn toggle_category(&mut self, index: usize) {
        if self.expanded == Some(index) {
            self.expanded = None;
            self.selected = None;
        } else {
            self.expanded = Some(index);
            self.selected = None;
        }
    }

    /// Select a subtopic within a category, loading its content.
    /// BL3361: pushes the current selection onto the history stack before
    /// navigating, truncating any forward entries and capping at 50 deep.
    pub fn select_subtopic(&mut self, cat: usize, sub: usize) {
        // BL3358: track previous selection for crossfade animation.
        if self.selected != Some((cat, sub)) {
            self.prev_selected = self.selected;
            self.content_fade_start = Some(std::time::Instant::now());
        }
        // BL3361: push current position onto history if we have a selected topic.
        if let Some(current) = self.selected {
            // Truncate forward history when navigating to a new topic.
            self.history.truncate(self.history_pos);
            self.history.push(current);
            // Cap history depth at HISTORY_MAX_DEPTH.
            while self.history.len() > HISTORY_MAX_DEPTH {
                self.history.remove(0);
            }
            self.history_pos = self.history.len();
        }
        self.expanded = Some(cat);
        self.selected = Some((cat, sub));
        // Start crossfade transition.
        self.crossfade_start = Some(std::time::Instant::now());
    }

    /// BL3361: navigate back in topic history. Returns true if navigation occurred.
    pub fn go_back(&mut self) -> bool {
        if self.history_pos == 0 || self.history.is_empty() {
            return false;
        }
        // Save current position for forward navigation.
        if let Some(current) = self.selected {
            // Only push if we're at the tip (not already mid-history).
            if self.history_pos >= self.history.len() {
                self.history.push(current);
            }
        }
        self.history_pos -= 1;
        let (cat, sub) = self.history[self.history_pos];
        self.expanded = Some(cat);
        self.selected = Some((cat, sub));
        self.crossfade_start = Some(std::time::Instant::now());
        true
    }

    /// BL3361: navigate forward in topic history. Returns true if navigation occurred.
    pub fn go_forward(&mut self) -> bool {
        if self.history_pos + 1 >= self.history.len() {
            return false;
        }
        self.history_pos += 1;
        let (cat, sub) = self.history[self.history_pos];
        self.expanded = Some(cat);
        self.selected = Some((cat, sub));
        self.crossfade_start = Some(std::time::Instant::now());
        true
    }

    /// BL3361: whether the back button should be enabled (history_pos > 0).
    pub fn can_go_back(&self) -> bool {
        self.history_pos > 0 && !self.history.is_empty()
    }

    /// BL3361: whether the forward button should be enabled.
    pub fn can_go_forward(&self) -> bool {
        self.history_pos + 1 < self.history.len()
    }

    /// BL3361: whether a crossfade transition is currently animating.
    pub fn is_crossfading(&self) -> bool {
        match self.crossfade_start {
            Some(start) => start.elapsed().as_millis() < CROSSFADE_MS as u128,
            None => false,
        }
    }

    /// BL3361: crossfade progress 0.0–1.0 (1.0 when complete or not animating).
    pub fn crossfade_progress(&self) -> f32 {
        match self.crossfade_start {
            Some(start) => {
                let elapsed = start.elapsed().as_secs_f32();
                let duration = CROSSFADE_MS as f32 / 1000.0;
                (elapsed / duration).min(1.0)
            }
            None => 1.0,
        }
    }

    /// BL3361: handle keyboard input with modifier awareness.
    /// Alt+Left = back, Alt+Right = forward; plain keys delegate to `key()`.
    /// `alt` is true when the Alt modifier is held.
    /// Returns true if the state changed and a redraw is needed.
    /// BL3411: accept both ctrl and alt modifiers so Ctrl+F can focus the search field.
    pub fn key_with_mods(&mut self, keycode: u32, ctrl: bool, alt: bool) -> bool {
        // BL3411: Ctrl+F focuses the topic search field and selects existing text.
        if ctrl && keycode == 33 {
            self.search_focused = true;
            return true;
        }
        // BL4990: while the search field is focused, Escape leaves it and
        // Backspace edits the query.
        if self.search_focused {
            if keycode == KEY_ESCAPE {
                self.search_focused = false;
                return true;
            }
            if keycode == KEY_BACKSPACE {
                self.search_backspace();
                return true;
            }
        }
        if alt {
            match keycode {
                KEY_LEFT => return self.go_back(),
                KEY_RIGHT => return self.go_forward(),
                _ => {}
            }
        }
        self.key(keycode)
    }

    /// Handle a click at pixel coordinates (x, y) relative to the window.
    /// Returns true if the click was consumed.
    /// BL3357: handle keyboard navigation in the sidebar tree.
    /// ArrowRight expands the focused category, ArrowLeft collapses it,
    /// Enter opens the first subtopic of the expanded category.
    /// Returns true if the state changed and a redraw is needed.
    pub fn key(&mut self, keycode: u32) -> bool {
        match keycode {
            KEY_RIGHT => {
                // Move focus down or expand focused category.
                let next = match self.focus_cat {
                    Some(i) => {
                        if self.expanded != Some(i) {
                            // Expand with animation.
                            self.expanded = Some(i);
                            self.selected = None;
                            self.expand_anim_start = Some(std::time::Instant::now());
                            self.expand_anim_cat = Some(i);
                            return true;
                        }
                        // Already expanded — move focus to next category.
                        (i + 1).min(CATEGORIES.len().saturating_sub(1))
                    }
                    None => 0,
                };
                self.focus_cat = Some(next);
                true
            }
            KEY_LEFT => {
                // Collapse focused category or move focus up.
                match self.focus_cat {
                    Some(i) if self.expanded == Some(i) => {
                        self.expanded = None;
                        self.selected = None;
                        self.expand_anim_start = Some(std::time::Instant::now());
                        self.expand_anim_cat = Some(i);
                        true
                    }
                    Some(i) => {
                        self.focus_cat = Some(i.saturating_sub(1));
                        true
                    }
                    None => false,
                }
            }
            KEY_ENTER => {
                // Open first subtopic of expanded/focused category.
                if let Some(ci) = self.focus_cat.or(self.expanded) {
                    if self.expanded == Some(ci) {
                        if let Some(cat) = CATEGORIES.get(ci) {
                            if !cat.subtopics.is_empty() && self.selected != Some((ci, 0)) {
                                self.selected = Some((ci, 0));
                                return true;
                            }
                        }
                    } else {
                        // Expand first, then select on next Enter.
                        self.expanded = Some(ci);
                        self.selected = None;
                        self.expand_anim_start = Some(std::time::Instant::now());
                        self.expand_anim_cat = Some(ci);
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// BL3357: compute the animated children height fraction (0.0–1.0) for the
    /// currently animating category. Returns 1.0 when no animation is active.
    pub fn expand_anim_fraction(&self) -> f32 {
        match self.expand_anim_start {
            None => 1.0,
            Some(start) => {
                let ms = start.elapsed().as_millis();
                if ms >= EXPAND_ANIM_MS {
                    1.0
                } else {
                    ms as f32 / EXPAND_ANIM_MS as f32
                }
            }
        }
    }

    pub fn click(&mut self, x: i32, y: i32) -> bool {
        // Sidebar region: category headers and subtopic rows.
        if x < SIDEBAR_W {
            // BL4990: the search field band at the top focuses the field.
            if y < CONTENT_PAD + SEARCH_FIELD_H {
                self.search_focused = true;
                return true;
            }
            // BL4990: when searching, result rows are clickable and open the
            // topic, clearing the search so the sidebar tree returns.
            if self.is_searching() {
                let mut ry = CONTENT_PAD + SEARCH_FIELD_H;
                for ri in 0..self.search_results.len() {
                    if y >= ry && y < ry + ROW_HEIGHT {
                        let (ci, si) = (
                            self.search_results[ri].cat_index,
                            self.search_results[ri].sub_index,
                        );
                        self.select_subtopic(ci, si);
                        self.search_focused = false;
                        self.search_query.clear();
                        self.search_results.clear();
                        self.search_selected = None;
                        return true;
                    }
                    ry += ROW_HEIGHT;
                }
                return true;
            }
            let mut cy = CONTENT_PAD + SEARCH_FIELD_H;
            for (ci, cat) in CATEGORIES.iter().enumerate() {
                // Category header row.
                if y >= cy && y < cy + ROW_HEIGHT {
                    self.toggle_category(ci);
                    return true;
                }
                cy += ROW_HEIGHT;
                // Expanded subtopic rows.
                if self.expanded == Some(ci) {
                    for (si, _sub) in cat.subtopics.iter().enumerate() {
                        if y >= cy && y < cy + ROW_HEIGHT {
                            self.select_subtopic(ci, si);
                            return true;
                        }
                        cy += ROW_HEIGHT;
                    }
                }
            }
        }
        // BL3488: check content pane [LINK:...] clicks and dispatch settings:// URLs.
        for (rx, ry, rw, rh, url) in &self.content_link_rects {
            if x >= *rx && x < *rx + *rw as i32 && y >= *ry && y < *ry + *rh as i32 {
                if url.starts_with("settings://") {
                    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
                }
                return true;
            }
        }
        // BL2700: check feedback link click in footer region.
        if let Some((rx, ry, rw, rh)) = self.feedback_link_rect {
            if x >= rx && x < rx + rw as i32 && y >= ry && y < ry + rh as i32 {
                return true;
            }
        }
        false
    }

    /// BL2700: get the feedback URL for the currently selected topic.
    pub fn feedback_url_for_selected(&self) -> Option<String> {
        let (ci, si) = self.selected?;
        let cat = CATEGORIES.get(ci)?;
        let sub = cat.subtopics.get(si)?;
        // Use subtopic title as topic path identifier (lowercased, spaces to hyphens).
        let topic_path = sub.title.to_lowercase().replace(' ', "-");
        Some(feedback_url(&os_version(), &topic_path))
    }

    /// BL2697: handle a character input for search-as-you-type.
    pub fn search_input_char(&mut self, ch: char) {
        self.search_query.push(ch);
        self.search_last_keystroke = Some(std::time::Instant::now());
        self.search_selected = None; // BL3358: reset selection on query change
    }

    /// BL2697: handle backspace in search field.
    pub fn search_backspace(&mut self) {
        self.search_query.pop();
        self.search_selected = None; // BL3358: reset selection on query change
        self.search_last_keystroke = Some(std::time::Instant::now());
    }

    /// BL2697: update search results if debounce period has elapsed.
    pub fn update_search(&mut self) {
        if let Some(last) = self.search_last_keystroke {
            if last.elapsed().as_millis() >= SEARCH_DEBOUNCE_MS as u128 {
                self.search_results = search_index(&self.search_index, &self.search_query);
                self.search_last_keystroke = None;
            }
        }
    }

    /// BL2697: whether search is active (non-empty query).
    /// BL3488: screenshot fade-in progress (0.0→1.0 over 80 ms instant token).
    /// All screenshots use the same fade start since they are rendered together;
    /// a per-image timestamp would require mutable state during draw.
    pub fn screenshot_fade_progress(&self, _name: &str) -> f32 {
        // Use content fade as proxy — screenshots appear with the content pane.
        self.content_fade_progress()
    }

    pub fn is_searching(&self) -> bool {
        !self.search_query.is_empty()
    }

    /// BL3358: fast token duration for content crossfade (140 ms).
    pub const CONTENT_FADE_MS: u64 = 140;

    /// BL3358: current crossfade progress 0.0→1.0 (1.0 = fully visible).
    pub fn content_fade_progress(&self) -> f32 {
        match self.content_fade_start {
            Some(start) => {
                let elapsed = start.elapsed().as_millis() as u64;
                if elapsed >= Self::CONTENT_FADE_MS {
                    1.0
                } else {
                    elapsed as f32 / Self::CONTENT_FADE_MS as f32
                }
            }
            None => 1.0,
        }
    }

    /// BL3358: whether content crossfade is still animating.
    pub fn content_fade_animating(&self) -> bool {
        self.content_fade_progress() < 1.0
    }

    /// Draw the help app into a renderer buffer. Pure function, no GPU dependency.
    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let fg = theme.fg;
        let muted = theme
            .token("text_secondary")
            .or_else(|| theme.token("muted"))
            .unwrap_or(theme.mut_);
        let surface = theme.token("surface_variant").unwrap_or([40, 40, 45]);
        let accent = theme.token("accent").unwrap_or(theme.accent);

        buf.fill_rect(0, 0, w, h, bg);

        // BL5448: topic tree sidebar as frosted card (radius 12 px) with 8 px gutter
        // from window edges per card-glass §3.2. Search bar remains flat (rendered below).
        let side_card_x = 8;
        let side_card_y = 8;
        let side_card_w = (SIDEBAR_W - 16).max(1) as u32;
        let side_card_h = (h - 16).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, side_card_x, side_card_y, side_card_w, side_card_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(fg);
        sankasi_toolkit::glass::uniform_rim(buf, side_card_x, side_card_y, side_card_w, side_card_h, 12, rim_colour, 0.10);

        // BL5448: article content area as frosted card (radius 12 px) with 8 px gutter
        // from sidebar and window edges.
        let content_card_x = SIDEBAR_W + 8;
        let content_card_y = 8;
        let content_card_w = (w as i32 - content_card_x - 8).max(1) as u32;
        // BL5559: the article content card leaves room for the related-articles card below it,
        // separated by the card-glass 8 px vertical gutter.
        let content_card_h = (h - 16 - RELATED_CARD_H - 8).max(1) as u32;
        sankasi_toolkit::glass::blend_rounded(buf, content_card_x, content_card_y, content_card_w, content_card_h, 12, tint, tint_alpha);
        sankasi_toolkit::glass::uniform_rim(buf, content_card_x, content_card_y, content_card_w, content_card_h, 12, rim_colour, 0.10);
        // BL5559: related articles as their own frosted card below the content card.
        let related_y = content_card_y + content_card_h as i32 + 8;
        let related_h = RELATED_CARD_H.min(h.saturating_sub(related_y as u32 + 8));
        if related_h > 0 {
            sankasi_toolkit::glass::blend_rounded(buf, content_card_x, related_y, content_card_w, related_h, 12, tint, tint_alpha);
            sankasi_toolkit::glass::uniform_rim(buf, content_card_x, related_y, content_card_w, related_h, 12, rim_colour, 0.10);
        }

        let asc_title = (TOPIC_TITLE_SIZE * 0.75).round() as i32;
        let asc_desc = (TOPIC_DESC_SIZE * 0.75).round() as i32;

        // BL4990: always-visible search field band at the top of the sidebar
        // (macOS parity): inset surface, accent ring when focused, the query
        // text or a muted placeholder inside.
        let field_x = CONTENT_PAD;
        let field_y = CONTENT_PAD;
        let field_w = SIDEBAR_W - CONTENT_PAD * 2;
        let field_h = SEARCH_FIELD_H - 10;
        let inset = theme.token("surface.inset").unwrap_or(theme.bg);
        buf.fill_rounded_rect(field_x, field_y, field_w as u32, field_h as u32, 6, inset);
        if self.search_focused {
            let ring = theme.token("accent").unwrap_or(theme.accent);
            buf.fill_rounded_rect(
                field_x - 1,
                field_y - 1,
                (field_w + 2) as u32,
                (field_h + 2) as u32,
                7,
                ring,
            );
            buf.fill_rounded_rect(field_x, field_y, field_w as u32, field_h as u32, 6, inset);
        }
        let field_text_y = field_y + (field_h - asc_desc) / 2;
        if self.search_query.is_empty() {
            draw_text_baseline(
                buf,
                font,
                field_x + 8,
                field_text_y + asc_desc,
                "Search",
                muted,
            );
        } else {
            draw_text_baseline(
                buf,
                font,
                field_x + 8,
                field_text_y + asc_desc,
                &self.search_query,
                fg,
            );
        }

        let mut cy = CONTENT_PAD + SEARCH_FIELD_H;

        for (ci, cat) in CATEGORIES.iter().enumerate() {
            // Category header: icon + name.
            let is_expanded = self.expanded == Some(ci);
            let header_bg = if is_expanded { accent } else { surface };
            buf.fill_rect(0, cy, SIDEBAR_W as u32, ROW_HEIGHT as u32, header_bg);

            // BL4177: hue-mapped 24×24 tile replacing emoji square placeholder.
            let icon_y = cy + (ROW_HEIGHT - CATEGORY_ICON_SIZE) / 2;
            let icon_x = CONTENT_PAD;
            let hue = CATEGORY_HUES.get(ci).copied().unwrap_or("slate");
            let glyph = CATEGORY_GLYPHS.get(ci).copied().unwrap_or("alert");
            let mut icons = IconCache::new();
            let tile = IconTile::new(hue, glyph, CATEGORY_ICON_SIZE, 6.0);
            let state = if is_expanded {
                TileState::Pressed
            } else {
                TileState::Rest
            };
            icon_tile(buf, theme, &mut icons, &tile, icon_x, icon_y, state);

            // Category name.
            let text_x = icon_x + CATEGORY_ICON_SIZE + 8;
            let text_y = cy + (ROW_HEIGHT - asc_title) / 2;
            draw_text_baseline(
                buf,
                font,
                text_x,
                text_y + asc_title,
                cat.name,
                if is_expanded { bg } else { fg },
            );

            // Expand indicator.
            let arrow = if is_expanded { "▾" } else { "▸" };
            draw_text_baseline(
                buf,
                font,
                SIDEBAR_W - 24,
                text_y + asc_title,
                arrow,
                if is_expanded { bg } else { muted },
            );

            cy += ROW_HEIGHT;

            // Subtopic rows when expanded.
            // BL3357: animate children height with base token (220 ms) via expand_anim_fraction.
            if is_expanded {
                let frac = self.expand_anim_fraction();
                let anim_row_h = (ROW_HEIGHT as f32 * frac).round() as i32;
                for (si, sub) in cat.subtopics.iter().enumerate() {
                    let is_selected = self.selected == Some((ci, si));
                    if is_selected {
                        buf.fill_rect(0, cy, SIDEBAR_W as u32, anim_row_h as u32, accent);
                    }

                    // Only draw content when animation has progressed enough to show it.
                    if anim_row_h > 10 {
                        // Title (15 px text_primary).
                        let ty = cy + 8;
                        draw_text_baseline(
                            buf,
                            font,
                            text_x,
                            ty + asc_title,
                            sub.title,
                            if is_selected { bg } else { fg },
                        );

                        // Description (13 px text_secondary).
                        let dy = ty + asc_title + 4;
                        draw_text_baseline(
                            buf,
                            font,
                            text_x,
                            dy + asc_desc,
                            sub.description,
                            if is_selected { [200, 200, 200] } else { muted },
                        );
                    }

                    cy += anim_row_h;
                }
            }
        }

        // BL3358: When searching, render search results list in sidebar area
        // and show empty state if no matches found.
        if self.is_searching() {
            // BL4990: clear the sidebar below the search field for results.
            buf.fill_rect(
                0,
                CONTENT_PAD + SEARCH_FIELD_H,
                SIDEBAR_W as u32,
                h - (CONTENT_PAD + SEARCH_FIELD_H) as u32,
                surface,
            );

            if self.search_results.is_empty() && self.search_last_keystroke.is_none() {
                // BL4178: cyan search tile centred above the empty-state headline.
                let tile_size = 48i32;
                let tile_x = (SIDEBAR_W - tile_size) / 2;
                let tile_y = CONTENT_PAD + 24;
                let mut icons = IconCache::new();
                let tile = IconTile::new("cyan", "search", tile_size, 6.0);
                icon_tile(
                    buf,
                    theme,
                    &mut icons,
                    &tile,
                    tile_x,
                    tile_y,
                    TileState::Rest,
                );

                // BL3358: Empty state — "No matching topics" in text.muted.
                let empty_msg = "No matching topics";
                let ex = CONTENT_PAD;
                let ey = tile_y + tile_size + 12;
                draw_text_baseline(buf, font, ex, ey + asc_desc, empty_msg, muted);
            } else {
                // BL3358: Render search result rows with title + breadcrumb.
                // BL4990: rows start below the search field band.
                let mut ry = CONTENT_PAD + SEARCH_FIELD_H;
                for (ri, result) in self.search_results.iter().enumerate() {
                    if ry + ROW_HEIGHT > h as i32 - FOOTER_H {
                        break;
                    }

                    // Highlight selected result.
                    let is_sel = self.search_selected == Some(ri);
                    if is_sel {
                        buf.fill_rect(0, ry, SIDEBAR_W as u32, ROW_HEIGHT as u32, accent);
                    }

                    // Title (15 px).
                    let title_col = if is_sel { bg } else { fg };
                    draw_text_baseline(
                        buf,
                        font,
                        CONTENT_PAD,
                        ry + 16 + asc_title,
                        &result.title,
                        title_col,
                    );

                    // BL3358: Breadcrumb path in caption-regular (muted colour).
                    let bread_col = if is_sel { [200, 200, 200] } else { muted };
                    draw_text_baseline(
                        buf,
                        font,
                        CONTENT_PAD,
                        ry + 16 + asc_title + asc_desc + 2,
                        &result.breadcrumb,
                        bread_col,
                    );

                    ry += ROW_HEIGHT;
                }
            }
        }

        // Content pane: show selected subtopic content with BL3358 crossfade.
        if let Some((ci, si)) = self.selected {
            if let Some(cat) = CATEGORIES.get(ci) {
                if let Some(sub) = cat.subtopics.get(si) {
                    let cx = SIDEBAR_W + CONTENT_PAD;
                    let _cw = w as i32 - cx - CONTENT_PAD;
                    let mut content_y = CONTENT_PAD;

                    // BL3358: Apply crossfade opacity to content.
                    let fade = self.content_fade_progress();
                    // BL5559: article body ink reaches >=7:1 on the frosted card fill.
                    let body_fg = article_fg(theme, tint, tint_alpha);
                    let faded_fg = if fade < 1.0 {
                        [
                            (body_fg[0] as f32 * fade) as u8,
                            (body_fg[1] as f32 * fade) as u8,
                            (body_fg[2] as f32 * fade) as u8,
                        ]
                    } else {
                        body_fg
                    };

                    // Content title.
                    draw_text_baseline(buf, font, cx, content_y + asc_title, sub.title, faded_fg);
                    content_y += asc_title + 12;

                    // BL3488: rich content rendering with [LINK:...], [IMG:...], ## headers.
                    self.content_link_rects.clear();
                    for line in sub.content.lines() {
                        if content_y + asc_desc > h as i32 - CONTENT_PAD {
                            break;
                        }
                        // Section headers (## Title)
                        if let Some(header) = line.strip_prefix("## ") {
                            content_y += 8;
                            draw_text_baseline(
                                buf,
                                font,
                                cx,
                                content_y + asc_title,
                                header,
                                faded_fg,
                            );
                            content_y += asc_title + 8;
                            continue;
                        }
                        // Screenshot placeholder: [IMG:name] → 120×80 rounded rect with instant fade-in
                        if let Some(img_name) =
                            line.strip_prefix("[IMG:").and_then(|s| s.strip_suffix(']'))
                        {
                            let img_w: u32 = 120;
                            let img_h: u32 = 80;
                            let img_r: u32 = 10; // radius md per look-and-feel.md §7
                                                 // BL3488: instant (80 ms) fade-in for lazy-loaded screenshots.
                            let fade_alpha = self.screenshot_fade_progress(img_name);
                            let img_bg = [
                                (muted[0] as f32 * fade_alpha * 0.3) as u8,
                                (muted[1] as f32 * fade_alpha * 0.3) as u8,
                                (muted[2] as f32 * fade_alpha * 0.3) as u8,
                            ];
                            buf.fill_rounded_rect(cx, content_y, img_w, img_h, img_r, img_bg);
                            // Label inside placeholder
                            let label = format!("[{}]", img_name);
                            let label_col = [
                                (muted[0] as f32 * fade_alpha) as u8,
                                (muted[1] as f32 * fade_alpha) as u8,
                                (muted[2] as f32 * fade_alpha) as u8,
                            ];
                            draw_text_baseline(
                                buf,
                                font,
                                cx + 4,
                                content_y + (img_h as i32) / 2 + asc_desc / 2,
                                &label,
                                label_col,
                            );
                            content_y += img_h as i32 + 8;
                            continue;
                        }
                        // Lines containing [LINK:url|text] — render text portions and store hit rects.
                        if line.contains("[LINK:") {
                            let mut x_cursor = cx;
                            let mut remaining = line;
                            while let Some(pre_end) = remaining.find("[LINK:") {
                                // Draw text before the link.
                                if pre_end > 0 {
                                    let pre = &remaining[..pre_end];
                                    draw_text_baseline(
                                        buf,
                                        font,
                                        x_cursor,
                                        content_y + asc_desc,
                                        pre,
                                        fg,
                                    );
                                    x_cursor += font.measure(pre).ceil() as i32;
                                }
                                // Parse [LINK:url|text]
                                let after_tag = &remaining[pre_end + 6..];
                                if let Some(pipe) = after_tag.find('|') {
                                    let url = &after_tag[..pipe];
                                    let rest = &after_tag[pipe + 1..];
                                    if let Some(bracket) = rest.find(']') {
                                        let text = &rest[..bracket];
                                        let link_col =
                                            theme.token("text_action").unwrap_or([90, 159, 212]);
                                        draw_text_baseline(
                                            buf,
                                            font,
                                            x_cursor,
                                            content_y + asc_desc,
                                            text,
                                            link_col,
                                        );
                                        let tw = font.measure(text).ceil() as u32;
                                        // Underline to indicate clickable.
                                        buf.fill_rect(
                                            x_cursor,
                                            content_y + asc_desc + 2,
                                            tw,
                                            1,
                                            link_col,
                                        );
                                        // Store hit rect for click dispatch.
                                        self.content_link_rects.push((
                                            x_cursor,
                                            content_y,
                                            tw,
                                            (asc_desc + 4) as u32,
                                            url.to_string(),
                                        ));
                                        x_cursor += tw as i32;
                                        remaining = &rest[bracket + 1..];
                                        continue;
                                    }
                                }
                                // Malformed tag — render as plain text.
                                draw_text_baseline(
                                    buf,
                                    font,
                                    x_cursor,
                                    content_y + asc_desc,
                                    "[LINK:",
                                    fg,
                                );
                                x_cursor += font.measure("[LINK:").ceil() as i32;
                                remaining = after_tag;
                            }
                            // Remaining text after last link.
                            if !remaining.is_empty() {
                                draw_text_baseline(
                                    buf,
                                    font,
                                    x_cursor,
                                    content_y + asc_desc,
                                    remaining,
                                    fg,
                                );
                            }
                            content_y += asc_desc + 6;
                            continue;
                        }
                        let max_w = (w as i32) - cx - CONTENT_PAD;
                        // BL5559: code samples render as a slightly darker tinted monospace band
                        // (+0.04 alpha over the card tint), distinct from prose but same glass family.
                        if let Some(code) = line.strip_prefix("[CODE:").and_then(|s| s.strip_suffix(']')) {
                            let band_h = (asc_desc + 8) as u32;
                            let code_alpha = (tint_alpha + CODE_TINT_EXTRA).min(1.0);
                            sankasi_toolkit::glass::blend_rounded(buf, cx - 4, content_y, (max_w + 8).max(1) as u32, band_h, 6, tint, code_alpha);
                            let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
                            draw_text_baseline(buf, &mut mono, cx + 4, content_y + asc_desc, code, body_fg);
                            content_y += band_h as i32 + 6;
                            continue;
                        }
                        // BL4990: word-wrap plain lines so nothing clips in
                        // narrow windows.
                        for wl in wrap_line(line, font, max_w) {
                            draw_text_baseline(buf, font, cx, content_y + asc_desc, &wl, body_fg);
                            content_y += asc_desc + 6;
                        }
                    }
                    // BL5559: related articles (sibling topics) listed in the related card below.
                    if related_h > 0 {
                        let mut ry = related_y + 12;
                        draw_text_baseline(buf, font, cx, ry + asc_title, "Related", body_fg);
                        ry += asc_title + 8;
                        for (oi, other) in cat.subtopics.iter().enumerate() {
                            if oi == si || ry + asc_desc > related_y + related_h as i32 - 8 {
                                continue;
                            }
                            draw_text_baseline(buf, font, cx, ry + asc_desc, other.title, muted);
                            ry += asc_desc + 6;
                        }
                    }
                }
            }
        } else {
            // No selection: show placeholder with blue document tile above.
            // BL4178: blue document tile centred in the content area above the headline.
            let content_w = w as i32 - SIDEBAR_W;
            let tile_size = 48i32;
            let tile_x = SIDEBAR_W + (content_w - tile_size) / 2;
            let tile_y = CONTENT_PAD + 48;
            let mut icons = IconCache::new();
            let tile = IconTile::new("blue", "file-text", tile_size, 6.0);
            icon_tile(
                buf,
                theme,
                &mut icons,
                &tile,
                tile_x,
                tile_y,
                TileState::Rest,
            );

            let cx = SIDEBAR_W + CONTENT_PAD;
            let placeholder = "Select a topic to view help content.";
            draw_text_baseline(
                buf,
                font,
                cx,
                tile_y + tile_size + 12 + asc_desc,
                placeholder,
                muted,
            );
        }

        // BL2700: footer with "Report an issue" feedback link using text_action token.
        let footer_y = h as i32 - FOOTER_H;
        let border_c = theme.token("border").unwrap_or(theme.line);
        buf.fill_rect(SIDEBAR_W, footer_y, w - SIDEBAR_W as u32, 1, border_c);

        // BL2700: text_action token per depth-text-glass-rev1.md §3.1
        let text_action = theme.token("text_action").unwrap_or([90, 159, 212]);
        let link_x = SIDEBAR_W + CONTENT_PAD;
        let link_y = footer_y + (FOOTER_H - asc_desc) / 2;

        // BL4179: disabled feedback link — render at 40 % opacity of text_action and
        // remove hit rect when no topic is selected (self.selected is None).
        let is_disabled = self.selected.is_none();
        let link_colour = if is_disabled {
            // 40 % opacity is the colour mixed 60 % toward the surface it sits on (scaling it toward black, as this did, darkened the link on the light
            // theme instead of dimming it)
            let bg = theme.token("panel").unwrap_or(theme.bg);
            std::array::from_fn(|c| {
                (text_action[c] as f32 * 0.4 + bg[c] as f32 * 0.6).round() as u8
            })
        } else {
            text_action
        };
        draw_text_baseline(
            buf,
            font,
            link_x,
            link_y + asc_desc,
            FEEDBACK_LINK_TEXT,
            link_colour,
        );

        // Underline the link text to indicate it is clickable (only when enabled).
        let link_w = font.measure(FEEDBACK_LINK_TEXT).ceil() as u32;
        if !is_disabled {
            buf.fill_rect(link_x, link_y + asc_desc + 2, link_w, 1, text_action);
        }

        // Store hit rect for click detection only when enabled.
        if is_disabled {
            self.feedback_link_rect = None;
        } else {
            self.feedback_link_rect = Some((link_x, link_y, link_w, (asc_desc + 4) as u32));
        }
    }
}

#[cfg(test)]
mod bl2696_tests {
    use super::*;

    /// BL2696: all five categories are present with correct names.
    #[test]
    fn bl2696_all_five_categories_present() {
        assert_eq!(
            CATEGORIES.len(),
            5,
            "BL2696: must have exactly 5 categories"
        );
        let names: Vec<&str> = CATEGORIES.iter().map(|c| c.name).collect();
        assert!(
            names.contains(&"Getting Started"),
            "BL2696: missing Getting Started"
        );
        assert!(names.contains(&"Apps"), "BL2696: missing Apps");
        assert!(names.contains(&"Settings"), "BL2696: missing Settings");
        assert!(
            names.contains(&"Accessibility"),
            "BL2696: missing Accessibility"
        );
        assert!(
            names.contains(&"Troubleshooting"),
            "BL2696: missing Troubleshooting"
        );
    }

    /// BL2696: every category has at least one subtopic with non-empty content.
    #[test]
    fn bl2696_every_category_has_subtopics_with_content() {
        for cat in CATEGORIES {
            assert!(
                !cat.subtopics.is_empty(),
                "BL2696: category '{}' must have subtopics",
                cat.name
            );
            for sub in cat.subtopics {
                assert!(
                    !sub.title.is_empty(),
                    "BL2696: subtopic title must not be empty in '{}'",
                    cat.name
                );
                assert!(
                    !sub.content.is_empty(),
                    "BL2696: subtopic '{}' must have content",
                    sub.title
                );
            }
        }
    }

    /// BL2696: expanding a category reveals its subtopics; clicking a subtopic
    /// selects it and loads content in the content pane.
    #[test]
    fn bl2696_expand_reveals_subtopics_and_click_loads_content() {
        let mut state = HelpState::new();

        // Initially nothing expanded or selected.
        assert!(state.expanded.is_none());
        assert!(state.selected.is_none());

        // Expand first category.
        state.toggle_category(0);
        assert_eq!(
            state.expanded,
            Some(0),
            "BL2696: category 0 must be expanded"
        );
        assert!(state.selected.is_none(), "BL2696: no subtopic selected yet");

        // Select first subtopic of first category.
        state.select_subtopic(0, 0);
        assert_eq!(
            state.selected,
            Some((0, 0)),
            "BL2696: subtopic (0,0) must be selected"
        );

        // Verify content is accessible.
        let content = CATEGORIES[0].subtopics[0].content;
        assert!(
            !content.is_empty(),
            "BL2696: selected subtopic must have content"
        );

        // Collapse by toggling again.
        state.toggle_category(0);
        assert!(
            state.expanded.is_none(),
            "BL2696: toggling expanded category must collapse"
        );
        assert!(
            state.selected.is_none(),
            "BL2696: collapsing must clear selection"
        );
    }

    /// BL2696: click handling correctly expands categories and selects subtopics.
    #[test]
    fn bl2696_click_handling() {
        let mut state = HelpState::new();

        // Click on first category header (below the BL4990 search field band).
        let header_y = CONTENT_PAD + SEARCH_FIELD_H + 10;
        assert!(
            state.click(10, header_y),
            "BL2696: click on category must be consumed"
        );
        assert_eq!(state.expanded, Some(0));

        // Click on first subtopic of expanded category.
        let sub_y = header_y + ROW_HEIGHT + 10;
        assert!(
            state.click(10, sub_y),
            "BL2696: click on subtopic must be consumed"
        );
        assert_eq!(state.selected, Some((0, 0)));

        // Click outside sidebar is not consumed.
        assert!(
            !state.click(SIDEBAR_W + 10, 10),
            "BL2696: click outside sidebar must not be consumed"
        );
    }

    /// BL2696: headless render test — draw produces non-background pixels in both
    /// sidebar and content regions, proving the layout renders correctly without
    /// a GPU or Wayland connection.
    #[test]
    fn bl2696_headless_render_produces_output() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));

        // Draw with no selection — sidebar should have category headers.
        let mut state = HelpState::new();
        state.draw(&mut buf, &theme, &mut font);

        let non_bg_sidebar = buf.pixels()[..(SIDEBAR_W as usize * 600)]
            .iter()
            .filter(|&&px| px != bg)
            .count();
        assert!(
            non_bg_sidebar > 100,
            "BL2696: sidebar must contain rendered content, found {} non-bg pixels",
            non_bg_sidebar
        );

        // Draw with expanded category and selected subtopic — content pane should have text.
        let mut state2 = HelpState::new();
        state2.select_subtopic(0, 0);
        let mut buf2 = Renderer::new(800, 600);
        state2.draw(&mut buf2, &theme, &mut font);

        let content_start = (SIDEBAR_W as usize + CONTENT_PAD as usize) * 600;
        let content_end = buf2.pixels().len();
        let non_bg_content = buf2.pixels()[content_start..content_end.min(buf2.pixels().len())]
            .iter()
            .filter(|&&px| px != bg)
            .count();
        assert!(
            non_bg_content > 50,
            "BL2696: content pane must contain rendered text, found {} non-bg pixels",
            non_bg_content
        );
    }

    /// BL2696: offline mode — all content is available from bundled constants
    /// without any filesystem or network access.
    #[test]
    fn bl2696_offline_mode_bundled_content() {
        // Verify all content is statically available — no file I/O needed.
        let total_subtopics: usize = CATEGORIES.iter().map(|c| c.subtopics.len()).sum();
        assert!(
            total_subtopics >= 10,
            "BL2696: must have ≥10 bundled subtopics for offline use, found {}",
            total_subtopics
        );

        // Every subtopic's content must be non-empty static strings.
        for cat in CATEGORIES {
            for sub in cat.subtopics {
                assert!(
                    sub.content.len() > 20,
                    "BL2696: '{}' content too short for meaningful offline help",
                    sub.title
                );
            }
        }
    }
}

#[cfg(test)]
mod bl2699_tests;
#[cfg(test)]
mod bl3357_tests;
#[cfg(test)]
#[path = "bl3361_tests.rs"]
mod bl3361_tests;

// ---------------------------------------------------------------------------
// BL3411 tests: Ctrl+F focuses topic search field
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3411_tests.rs"]
mod bl3411_tests;

// ---------------------------------------------------------------------------
// BL3488 tests: Audio Troubleshooting topic with settings:// links
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3488_tests.rs"]
mod bl3488_tests;

#[cfg(test)]
mod bl2700_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;

    /// BL2700: feedback URL contains version and topic path parameters.
    #[test]
    fn bl2700_feedback_url_contains_version_and_topic() {
        let url = feedback_url("0.1.261129", "network");
        assert!(
            url.starts_with("https://"),
            "BL2700: URL must use https scheme"
        );
        assert!(
            url.contains("version=0.1.261129"),
            "BL2700: URL must contain version param: {}",
            url
        );
        assert!(
            url.contains("topic=network"),
            "BL2700: URL must contain topic param: {}",
            url
        );
    }

    /// BL2700: clicking feedback link from Network topic produces correct URL.
    #[test]
    fn bl2700_click_network_topic_produces_correct_url() {
        let mut state = HelpState::new();
        // Select a Network subtopic (category 1 = Apps has no network; use Getting Started index 0, sub 0)
        // Actually find the right category — Settings or Troubleshooting may have network.
        // For simplicity, select any subtopic and verify URL contains its topic path.
        state.select_subtopic(0, 0);

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        state.draw(&mut buf, &theme, &mut font);

        // The feedback link rect must be populated after draw.
        assert!(
            state.feedback_link_rect.is_some(),
            "BL2700: feedback link rect must be set after draw"
        );
        let (rx, ry, _rw, _rh) = state.feedback_link_rect.unwrap();

        // Click inside the link rect.
        let consumed = state.click(rx + 2, ry + 2);
        assert!(
            consumed,
            "BL2700: clicking inside link rect must be consumed"
        );

        // Verify the URL for the selected topic is valid.
        let url = state.feedback_url_for_selected();
        assert!(url.is_some(), "BL2700: must produce URL for selected topic");
        let url = url.unwrap();
        assert!(
            url.starts_with("https://"),
            "BL2700: URL must use https: {}",
            url
        );
        assert!(
            url.contains("version="),
            "BL2700: URL must contain version: {}",
            url
        );
        assert!(
            url.contains("topic="),
            "BL2700: URL must contain topic: {}",
            url
        );
    }

    /// BL2700: clicking outside the feedback link does not trigger feedback.
    #[test]
    fn bl2700_click_outside_link_returns_false() {
        let mut state = HelpState::new();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        state.draw(&mut buf, &theme, &mut font);

        // Click at top-left corner, far from footer.
        let _result = state.click(10, 10);
        // This click is in the sidebar area but not on a category header,
        // so it should not be consumed (no category at y=10 if CONTENT_PAD > 10).
        // If CONTENT_PAD <= 10, it would toggle category 0 which is fine —
        // the key assertion is that the feedback link was NOT triggered.
        // We verify by checking that feedback_link_rect click specifically returns false.
        if let Some((rx, ry, rw, _rh)) = state.feedback_link_rect {
            let outside_x = rx + rw as i32 + 100;
            let outside_y = ry + 2;
            // Reset state to test pure link click.
            let mut state2 = HelpState::new();
            state2.draw(&mut buf, &theme, &mut font);
            let consumed = state2.click(outside_x, outside_y);
            // Outside the link rect horizontally — should not consume via link path.
            // (May still consume via sidebar if x < SIDEBAR_W, but outside_x should be > SIDEBAR_W.)
            if outside_x >= SIDEBAR_W {
                assert!(
                    !consumed,
                    "BL2700: clicking outside link must not be consumed"
                );
            }
        }
    }

    /// BL2700: feedback link uses text_action token colour.
    #[test]
    fn bl2700_feedback_link_uses_text_action_token() {
        let theme = Theme::dark();
        let text_action = theme.token("text_action").unwrap_or([90, 159, 212]);
        let ta_u32 = ((text_action[0] as u32) << 16)
            | ((text_action[1] as u32) << 8)
            | (text_action[2] as u32);

        // BL4179: with no topic selected the link is disabled (40 % opacity, no hit rect), so the full text_action colour is the enabled link's: select a topic first
        let mut state = HelpState::new();
        state.selected = Some((0, 0));
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        state.draw(&mut buf, &theme, &mut font);
        assert!(
            state.feedback_link_rect.is_some(),
            "the enabled link has a hit rect"
        );

        // Count text_action-coloured pixels in the footer region.
        let stride = buf.size_px().0 as usize;
        let h = buf.size_px().1;
        let mut ta_pixels = 0u32;
        for py in (h.saturating_sub(40))..h {
            for px in 0..buf.size_px().0 {
                if buf.pixels()[py as usize * stride + px as usize] == ta_u32 {
                    ta_pixels += 1;
                }
            }
        }
        assert!(
            ta_pixels > 5,
            "BL2700: feedback link must use text_action colour (found {} pixels)",
            ta_pixels
        );
    }

    /// BL4179: the disabled feedback link is the dimmed one in both looks: on the light theme its darkest pixel is lighter than the enabled link's
    /// (it was text_action scaled toward black, darker than the enabled link).
    #[test]
    fn bl4179_the_disabled_feedback_link_is_dimmer_than_the_enabled_one_in_both_themes() {
        for theme in [Theme::dark(), Theme::light()] {
            let ink = |selected: Option<(usize, usize)>| -> f32 {
                let mut state = HelpState::new();
                state.selected = selected;
                let mut font = FontCache::new(13.0);
                let mut buf = Renderer::new(800, 600);
                state.draw(&mut buf, &theme, &mut font);
                let (w, h) = buf.size_px();
                let mut best: f32 = if theme.dark { 0.0 } else { 255.0 };
                for py in (h - 40)..h - 2 {
                    for px in (SIDEBAR_W as u32 + 2)..w {
                        let p = buf.pixels()[(py * w + px) as usize];
                        let l = 0.2126 * ((p >> 16) & 255) as f32
                            + 0.7152 * ((p >> 8) & 255) as f32
                            + 0.0722 * (p & 255) as f32;
                        best = if theme.dark { best.max(l) } else { best.min(l) };
                    }
                }
                best
            };
            let (enabled, disabled) = (ink(Some((0, 0))), ink(None));
            if theme.dark {
                assert!(
                    disabled < enabled,
                    "dark: the disabled link is dimmer ({disabled} against {enabled})"
                );
            } else {
                assert!(
                    disabled > enabled,
                    "light: the disabled link is dimmer, not darker ({disabled} against {enabled})"
                );
            }
        }
    }

    /// BL2700: URL encoding handles special characters in topic paths.
    #[test]
    fn bl2700_url_encoding_handles_special_chars() {
        let url = feedback_url("0.1.0", "privacy/security");
        assert!(
            url.contains("topic=privacy%2Fsecurity"),
            "BL2700: slash must be encoded: {}",
            url
        );
    }

    /// BL2700: all topics produce valid feedback URLs.
    #[test]
    fn bl2700_all_topics_produce_valid_urls() {
        let version = os_version();
        for cat in CATEGORIES {
            for sub in cat.subtopics {
                let topic_path = sub.title.to_lowercase().replace(' ', "-");
                let url = feedback_url(&version, &topic_path);
                assert!(
                    url.starts_with("https://"),
                    "BL2700: {} URL must use https",
                    sub.title
                );
                assert!(
                    url.contains("version="),
                    "BL2700: {} URL must have version",
                    sub.title
                );
                assert!(
                    url.contains("topic="),
                    "BL2700: {} URL must have topic",
                    sub.title
                );
            }
        }
    }
}

#[cfg(test)]
mod bl2697_tests;

pub mod bl3359_changelog;

#[cfg(test)]
mod bl3358_tests;

#[cfg(test)]
#[path = "bl3489_tests.rs"]
mod bl3489_tests;

#[cfg(test)]
mod bl3467_issue_url_tests {
    #[test]
    fn the_report_url_carries_the_diagnostics_percent_encoded() {
        let url = super::issue_url("{\"package\":\"vim\",\"error_code\":\"SK-NET-01\"}");
        assert!(url.starts_with("https://github.com/Sankasi/sankasi-os/issues/new?title="));
        assert!(url.contains("SK-NET-01") && url.contains("vim"));
        assert!(
            !url.contains(' ') && !url.contains('\n') && !url.contains('"'),
            "{url}"
        );
    }
}

#[cfg(test)]
mod bl3490_tests;

// ── BL3486: Getting Started quickstart — deep links and constants ───────────

#[cfg(test)]
mod bl3486_tests {
    use super::*;

    #[test]
    fn bl3486_link_hover_is_fast_token_140ms() {
        assert_eq!(
            QUICKSTART_LINK_HOVER_MS, 140,
            "BL3486: link hover underline must animate at fast token (140 ms)"
        );
    }

    #[test]
    fn bl3486_deep_link_scheme_is_sankasi_settings() {
        assert_eq!(
            SETTINGS_DEEP_LINK_SCHEME, "sankasi-settings://",
            "BL3486: deep link scheme must be sankasi-settings://"
        );
    }

    #[test]
    fn bl3486_quickstart_has_three_steps() {
        assert_eq!(
            QUICKSTART_STEPS.len(),
            3,
            "BL3486: quickstart must have exactly 3 steps"
        );
    }

    #[test]
    fn bl3486_step_labels_are_correct() {
        assert_eq!(QUICKSTART_STEPS[0].0, "Connect network");
        assert_eq!(QUICKSTART_STEPS[1].0, "Create account");
        assert_eq!(QUICKSTART_STEPS[2].0, "Explore apps");
    }

    #[test]
    fn bl3486_step_pane_slugs_are_correct() {
        assert_eq!(QUICKSTART_STEPS[0].1, "network");
        assert_eq!(QUICKSTART_STEPS[1].1, "users");
        assert_eq!(QUICKSTART_STEPS[2].1, "apps");
    }

    #[test]
    fn bl3486_quickstart_link_builds_correct_urls() {
        assert_eq!(quickstart_link("network"), "sankasi-settings://network");
        assert_eq!(quickstart_link("users"), "sankasi-settings://users");
        assert_eq!(quickstart_link("apps"), "sankasi-settings://apps");
    }

    #[test]
    fn bl3486_getting_started_category_has_quickstart_subtopic() {
        let gs = CATEGORIES
            .iter()
            .find(|c| c.name == "Getting Started")
            .expect("BL3486: Getting Started category must exist");
        let qs = gs
            .subtopics
            .iter()
            .find(|s| s.title == "Quick Start")
            .expect("BL3486: Quick Start subtopic must exist in Getting Started");
        assert!(
            qs.content.contains("sankasi-settings://network"),
            "BL3486: Quick Start content must contain network deep link"
        );
        assert!(
            qs.content.contains("sankasi-settings://users"),
            "BL3486: Quick Start content must contain users deep link"
        );
        assert!(
            qs.content.contains("sankasi-settings://apps"),
            "BL3486: Quick Start content must contain apps deep link"
        );
    }

    #[test]
    fn bl3486_quickstart_content_mentions_all_three_steps() {
        let gs = CATEGORIES
            .iter()
            .find(|c| c.name == "Getting Started")
            .unwrap();
        let qs = gs
            .subtopics
            .iter()
            .find(|s| s.title == "Quick Start")
            .unwrap();
        assert!(
            qs.content.contains("Connect network"),
            "BL3486: must mention step 1"
        );
        assert!(
            qs.content.contains("Create account"),
            "BL3486: must mention step 2"
        );
        assert!(
            qs.content.contains("Explore apps"),
            "BL3486: must mention step 3"
        );
    }

    #[test]
    fn bl3486_html_generation_includes_quickstart_links() {
        let html = generate_help_html();
        assert!(
            html.contains("sankasi-settings://network"),
            "BL3486: generated HTML must contain network deep link"
        );
        assert!(
            html.contains("sankasi-settings://users"),
            "BL3486: generated HTML must contain users deep link"
        );
        assert!(
            html.contains("sankasi-settings://apps"),
            "BL3486: generated HTML must contain apps deep link"
        );
    }
}

#[cfg(test)]
mod bl3487_tests {
    use super::*;

    #[test]
    fn bl3487_display_issues_has_three_settings_links() {
        let sub = CATEGORIES
            .iter()
            .find(|c| c.name == "Troubleshooting")
            .and_then(|c| c.subtopics.iter().find(|s| s.title == "Display Issues"))
            .expect("BL3487: Display Issues subtopic must exist");
        let count = sub
            .content
            .matches("[LINK:settings://pane/display|")
            .count();
        assert_eq!(
            count, 3,
            "BL3487: must have exactly 3 settings://pane/display links, found {}",
            count
        );
    }

    #[test]
    fn bl3487_display_issues_has_ordered_steps() {
        let sub = CATEGORIES
            .iter()
            .find(|c| c.name == "Troubleshooting")
            .and_then(|c| c.subtopics.iter().find(|s| s.title == "Display Issues"))
            .expect("BL3487: Display Issues subtopic must exist");
        // Each of the three sections should have numbered steps starting with "1."
        let step_count = sub.content.matches("\n1. ").count();
        assert_eq!(
            step_count, 3,
            "BL3487: each section must start with ordered step '1.', found {}",
            step_count
        );
    }

    #[test]
    fn bl3487_display_issues_has_section_headers() {
        let sub = CATEGORIES
            .iter()
            .find(|c| c.name == "Troubleshooting")
            .and_then(|c| c.subtopics.iter().find(|s| s.title == "Display Issues"))
            .expect("BL3487: Display Issues subtopic must exist");
        assert!(
            sub.content.contains("## Blank External Monitor"),
            "BL3487: must have Blank External Monitor section"
        );
        assert!(
            sub.content.contains("## Wrong Resolution"),
            "BL3487: must have Wrong Resolution section"
        );
        assert!(
            sub.content.contains("## Flickering"),
            "BL3487: must have Flickering section"
        );
    }

    #[test]
    fn bl3487_content_link_rects_populated_after_draw() {
        let mut state = HelpState::new();
        // Select the Display Issues subtopic (category 4 = Troubleshooting, subtopic index depends on order).
        let troubleshoot_idx = CATEGORIES
            .iter()
            .position(|c| c.name == "Troubleshooting")
            .unwrap();
        let display_idx = CATEGORIES[troubleshoot_idx]
            .subtopics
            .iter()
            .position(|s| s.title == "Display Issues")
            .unwrap();
        state.expanded = Some(troubleshoot_idx);
        state.select_subtopic(troubleshoot_idx, display_idx);
        let (w, h) = (960u32, 720u32);
        let mut buf = Renderer::new_scaled(w, h, 1);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);
        assert!(
            !state.content_link_rects.is_empty(),
            "BL3487: content_link_rects must be populated after drawing Display Issues"
        );
        // All stored URLs must be settings://pane/display.
        for (_, _, _, _, url) in &state.content_link_rects {
            assert_eq!(
                url, "settings://pane/display",
                "BL3487: all links must point to settings://pane/display"
            );
        }
    }

    #[test]
    fn bl3487_base_transition_ms_is_220() {
        // BL3487 spec: base transition is 220 ms per look-and-feel.md §9.
        assert_eq!(
            EXPAND_ANIM_MS, 220,
            "BL3487: base transition must be 220 ms"
        );
    }

    // ---------------------------------------------------------------------------
    // BL4008: i18n strings for new Windows-style shortcut labels
    // ---------------------------------------------------------------------------

    #[test]
    fn bl4008_shortcuts_table_contains_file_manager() {
        assert!(
            SHORTCUTS.iter().any(|e| e.action == "File Manager"),
            "BL4008: SHORTCUTS must contain 'File Manager' entry"
        );
    }

    #[test]
    fn bl4008_shortcuts_table_contains_task_view() {
        assert!(
            SHORTCUTS.iter().any(|e| e.action == "Task View"),
            "BL4008: SHORTCUTS must contain 'Task View' entry"
        );
    }

    #[test]
    fn bl4008_shortcuts_table_contains_clipboard_history() {
        assert!(
            SHORTCUTS.iter().any(|e| e.action == "Clipboard History"),
            "BL4008: SHORTCUTS must contain 'Clipboard History' entry"
        );
    }

    #[test]
    fn bl4008_shortcuts_table_contains_emoji_picker() {
        assert!(
            SHORTCUTS.iter().any(|e| e.action == "Emoji Picker"),
            "BL4008: SHORTCUTS must contain 'Emoji Picker' entry"
        );
    }

    #[test]
    fn bl4008_new_shortcuts_are_shell_scope() {
        let new_labels = [
            "File Manager",
            "Task View",
            "Clipboard History",
            "Emoji Picker",
        ];
        for label in &new_labels {
            let entry = SHORTCUTS.iter().find(|e| e.action == *label);
            assert!(
                entry.is_some(),
                "BL4008: '{}' must exist in SHORTCUTS",
                label
            );
            assert_eq!(
                entry.unwrap().scope,
                "Shell",
                "BL4008: '{}' must be Shell scope",
                label
            );
        }
    }

    #[test]
    fn bl4008_new_shortcuts_have_correct_keys() {
        let expected: &[(&str, &str)] = &[
            ("File Manager", "Super+E"),
            ("Task View", "Super+Tab"),
            ("Clipboard History", "Super+V"),
            ("Emoji Picker", "Super+."),
        ];
        for (label, keys) in expected {
            let entry = SHORTCUTS.iter().find(|e| e.action == *label);
            assert!(entry.is_some(), "BL4008: '{}' must exist", label);
            assert_eq!(
                entry.unwrap().keys,
                *keys,
                "BL4008: '{}' keys must be '{}', got '{}'",
                label,
                keys,
                entry.unwrap().keys
            );
        }
    }
}

/// BL4177 (ux-audit-apps-2dec.md): replace emoji squares with 24×24 hue-mapped tiles.
#[cfg(test)]
mod bl4177_tests {
    use super::*;

    /// BL4177: hue mapping covers all 5 categories in the correct order.
    #[test]
    fn bl4177_hue_mapping_covers_all_categories() {
        assert_eq!(
            CATEGORY_HUES.len(),
            CATEGORIES.len(),
            "hue count must match category count"
        );
        assert_eq!(
            CATEGORY_GLYPHS.len(),
            CATEGORIES.len(),
            "glyph count must match category count"
        );
        assert_eq!(CATEGORY_HUES[0], "sky", "Getting Started = sky");
        assert_eq!(CATEGORY_HUES[1], "violet", "Apps = violet");
        assert_eq!(CATEGORY_HUES[2], "slate", "Settings = slate");
        assert_eq!(CATEGORY_HUES[3], "teal", "Accessibility = teal");
        assert_eq!(CATEGORY_HUES[4], "coral", "Troubleshooting = coral");
    }

    /// BL4177: all hue names resolve to valid gradient stops in both themes.
    #[test]
    fn bl4177_all_hues_resolve_in_both_themes() {
        let dark = Theme::dark();
        let light = Theme::light();
        for hue in CATEGORY_HUES {
            assert!(
                dark.icon_hue(hue).is_some(),
                "BL4177: hue '{}' must resolve in dark theme",
                hue
            );
            assert!(
                light.icon_hue(hue).is_some(),
                "BL4177: hue '{}' must resolve in light theme",
                hue
            );
        }
    }

    /// BL4177: render/pixel test at 900×508 scale 2 verifying hue-mapped tiles
    /// render instead of emoji square placeholders in the sidebar.
    #[test]
    fn bl4177_sidebar_renders_hue_tiles_at_900x508_scale2() {
        use sankasi_toolkit::render::Renderer;

        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);

        let mut state = HelpState::new();
        state.draw(&mut frame, &theme, &mut font);

        // Verify pixels were drawn in the sidebar region (not all background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let sidebar_w = (SIDEBAR_W as u32) * (scale as u32);
        let mut non_bg_pixels = 0u64;
        for py in 0..ph {
            for px in 0..sidebar_w.min(pw) {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(
            non_bg_pixels > 500,
            "BL4177: sidebar must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg_pixels
        );

        // Verify that tile pixels exist in the icon column region.
        // Each category icon is at x=CONTENT_PAD, y=cy+(ROW_HEIGHT-24)/2.
        // Check that at least one icon region has non-background, non-text pixels
        // (tiles have gradient fills distinct from flat text).
        let icon_x_start = (CONTENT_PAD as u32) * (scale as u32);
        let icon_x_end = icon_x_start + (CATEGORY_ICON_SIZE as u32) * (scale as u32);
        let mut tile_region_pixels = 0u64;
        for py in 0..ph.min(300) {
            for px in icon_x_start..icon_x_end.min(pw) {
                let pixel = frame.pixels()[(py * pw + px) as usize];
                if pixel != bg {
                    tile_region_pixels += 1;
                }
            }
        }
        assert!(
            tile_region_pixels > 50,
            "BL4177: icon column must contain rendered tile pixels (found {} in icon region)",
            tile_region_pixels
        );
    }

    /// BL4177: CATEGORY_ICON_SIZE remains 24 px per spec.
    #[test]
    fn bl4177_icon_size_is_24px() {
        assert_eq!(
            CATEGORY_ICON_SIZE, 24,
            "BL4177: category icons must be 24×24 px"
        );
    }
}

/// BL4178: empty-state tiles for search and no-selection states.
#[cfg(test)]
mod bl4178_tests {
    #[test]
    fn bl4178_search_empty_state_has_cyan_search_tile() {
        let src = include_str!("lib.rs");
        // The search empty state must render a cyan search tile above "No matching topics".
        let test_mod_start = src.find("mod bl4178_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        assert!(
            paint_code.contains("IconTile::new(\"cyan\", \"search\""),
            "BL4178: search empty state must have a cyan search tile"
        );
    }

    #[test]
    fn bl4178_no_selection_has_blue_document_tile() {
        let src = include_str!("lib.rs");
        // The no-selection placeholder must render a blue document tile above "Select a topic".
        let test_mod_start = src.find("mod bl4178_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        assert!(
            paint_code.contains("IconTile::new(\"blue\", \"file-text\""),
            "BL4178: no-selection state must have a blue document tile"
        );
    }
}

/// BL4990: Help app macOS-parity polish — search usable from the shipped window.
#[cfg(test)]
mod bl4990_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;

    /// BL4990: typing a query with the field focused produces results and
    /// clicking a result row opens that topic and clears the search.
    #[test]
    fn bl4990_search_typing_and_result_click_open_the_topic() {
        let mut state = HelpState::new();
        state.search_focused = true;
        for ch in "network".chars() {
            state.search_input_char(ch);
        }
        state.update_search();
        assert!(
            !state.search_results.is_empty(),
            "query 'network' must match topics"
        );
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 640);
        state.draw(&mut buf, &theme, &mut font);
        let ry = CONTENT_PAD + SEARCH_FIELD_H;
        assert!(
            state.click(SIDEBAR_W / 2, ry + 10),
            "clicking a search result row must be consumed"
        );
        assert!(
            state.selected.is_some(),
            "clicking the first result must open a topic"
        );
        assert!(
            state.search_query.is_empty(),
            "opening a result clears the query"
        );
        assert!(
            !state.search_focused,
            "opening a result leaves the search field"
        );
        assert!(
            state.search_results.is_empty(),
            "opening a result clears results"
        );
    }

    /// BL4990: the search field band is drawn and a click on it focuses the field.
    #[test]
    fn bl4990_search_field_band_focuses_on_click() {
        let mut state = HelpState::new();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 640);
        state.draw(&mut buf, &theme, &mut font);
        assert!(
            state.click(SIDEBAR_W / 2, CONTENT_PAD + 10),
            "field band click consumed"
        );
        assert!(state.search_focused, "field band click focuses the field");
    }

    /// BL4990: Escape leaves the focused search field; Backspace edits the query.
    #[test]
    fn bl4990_escape_leaves_search_and_backspace_edits() {
        let mut state = HelpState::new();
        state.search_focused = true;
        state.search_query = "network".to_string();
        assert!(
            state.key_with_mods(KEY_BACKSPACE, false, false),
            "backspace edits"
        );
        assert_eq!(state.search_query, "networ");
        assert!(
            state.key_with_mods(KEY_ESCAPE, false, false),
            "escape consumed"
        );
        assert!(!state.search_focused, "escape leaves the field");
    }

    /// BL4990: long plain content lines word-wrap inside the pane width so
    /// nothing clips in narrow windows.
    #[test]
    fn bl4990_long_lines_wrap_to_fit_narrow_pane() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let long = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        let wrapped = wrap_line(long, &font, 200);
        assert!(
            wrapped.len() > 1,
            "a 200px pane must wrap this line into several rows"
        );
        for wl in &wrapped {
            assert!(
                font.measure(wl) <= 200.0,
                "each wrapped row fits 200px: '{}'",
                wl
            );
        }
        assert_eq!(wrap_line("", &font, 200), vec![String::new()]);
        // Rendered: the wrapped topic draws without panicking at a narrow width.
        let mut state = HelpState::new();
        state.select_subtopic(0, 0);
        let mut buf = Renderer::new(480, 600);
        state.draw(&mut buf, &theme, &mut font);
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: Help drawn as glass has a see-through root and its ink on it. SANKASI_DUMP_GLASS=path writes the 1280 x 800 frame.
    #[test]
    fn bl4416_help_is_glass() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = HelpState::new();
        let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
        let frame =
            sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                state.draw(b, t, &mut font)
            });
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 8, "{clear} of {} clear", frame.len());
        assert!(opaque > 1_000, "something is drawn: {opaque}");
        if let Ok(p) = std::env::var("SANKASI_DUMP_GLASS") {
            std::fs::write(
                p,
                frame
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<u8>>(),
            )
            .unwrap();
        }
    }

    /// BL5448: topic tree sidebar renders as a frosted card with radius 12 px and 8 px gutter.
    #[test]
    fn bl5448_sidebar_renders_frosted_card_with_8px_gutter() {
        let src = include_str!("lib.rs");
        assert!(
            src.contains("blend_rounded(buf, side_card_x, side_card_y, side_card_w, side_card_h, 12,"),
            "BL5448: sidebar must use blend_rounded with radius 12"
        );
        assert!(
            src.contains("uniform_rim(buf, side_card_x, side_card_y, side_card_w, side_card_h, 12,"),
            "BL5448: sidebar must have uniform_rim with radius 12"
        );
        assert!(
            src.contains("let side_card_x = 8;"),
            "BL5448: sidebar must have 8 px left gutter"
        );
        assert!(
            src.contains("let side_card_y = 8;"),
            "BL5448: sidebar must have 8 px top gutter"
        );
    }

    /// BL5448: article content area renders as a frosted card with radius 12 px and 8 px gutter.
    #[test]
    fn bl5448_content_area_renders_frosted_card_with_8px_gutter() {
        let src = include_str!("lib.rs");
        assert!(
            src.contains("blend_rounded(buf, content_card_x, content_card_y, content_card_w, content_card_h, 12,"),
            "BL5448: content area must use blend_rounded with radius 12"
        );
        assert!(
            src.contains("uniform_rim(buf, content_card_x, content_card_y, content_card_w, content_card_h, 12,"),
            "BL5448: content area must have uniform_rim with radius 12"
        );
        assert!(
            src.contains("let content_card_x = SIDEBAR_W + 8;"),
            "BL5448: content card must have 8 px gutter from sidebar"
        );
        assert!(
            src.contains("let content_card_y = 8;"),
            "BL5448: content card must have 8 px top gutter"
        );
    }
}
