<!-- Design design consult, 27 Nov 2026 (owner asks: macOS-like scaling; India tricolour glassy splash). Spec for BL1523/BL1524. -->
# Sankasi OS Design Specifications

## 1. Display Scaling: macOS-Style "Looks Like" Resolution Model

### Problem Diagnosis
The test PC (1920×1080, 27-inch) defaulted to 200% scale because the compositor used a naive PPI threshold (>140 PPI → 2×). At 81.6 PPI, 1080p 27-inch should be 100% native. macOS avoids this by decoupling *rendering resolution* from *logical workspace*, presenting choices as "Looks like [resolution]" rather than percentage multipliers.

### How macOS Does It
1.  **Default Selection:** Reads EDID physical size + native pixels → computes PPI. Picks the "Looks like" mode whose logical resolution yields ~110–130 PPI *effective* density.
2.  **"Looks Like" Modes:** Offers 5 discrete logical resolutions per display. Each is either an integer scale (crisp) or a fractional scale rendered at 2× then downsampled to native (sharp but slightly softer).
3.  **UI Presentation:** Thumbnails show relative window/content size, not percentages. Label says "Looks like 1920 × 1080" — the user thinks in workspace, not math.
4.  **Live Preview + Revert:** Applying a mode instantly previews; a 15-second countdown reverts if unconfirmed, preventing unusable states.

### Sankasi Specification

#### Default Scale Algorithm (from EDID)
| Native Resolution | Physical Size | PPI    | Default Logical Resolution | Effective PPI | Render Scale |
| :---------------- | :------------ | :----- | :------------------------- | :------------ | :----------- |
| 1920 × 1080       | 24″           | 91.8   | 1920 × 1080                | 91.8          | 1.0× (native)|
| 1920 × 1080       | 27″           | 81.6   | 1920 × 1080                | 81.6          | 1.0× (native)|
| 2560 × 1440       | 27″           | 108.8  | 2560 × 1440                | 108.8         | 1.0× (native)|
| 3840 × 2160       | 27″           | 163.2  | 1920 × 1080                | 163.2         | 2.0× (HiDPI) |
| 2560 × 1600       | 13″           | 233.5  | 1440 × 900                 | 131.3         | 2.0× → downsample |

**Threshold Rule:** If native PPI ≥ 150 → default to 2× render with logical = native/2. If native PPI < 150 → default to 1× native. Never auto-select a fractional scale as default.

#### Allowed "Looks Like" Modes Per Display
Each connected monitor exposes exactly 5 modes. The middle one is bolded as "Default."

**1080p 27″ (81.6 PPI):**
| Mode | Logical      | Render | Notes                  |
| :--- | :----------- | :----- | :--------------------- |
| 1    | 1600 × 900   | 1.0×   | Larger text            |
| 2    | 1792 × 1008  | 1.0×   | Slightly larger        |
| **3**| **1920×1080**| **1.0×**| **Default (native)**   |
| 4    | 2048 × 1152  | 2×→DS  | More space (downsample)|
| 5    | 2240 × 1260  | 2×→DS  | Maximum space          |

**4K 27″ (163.2 PPI):**
| Mode | Logical      | Render | Notes                  |
| :--- | :----------- | :----- | :--------------------- |
| 1    | 1536 × 864   | 2.0×   | Largest text           |
| 2    | 1680 × 945   | 2×→DS  | Larger text            |
| **3**| **1920×1080**| **2.0×**| **Default (crisp HiDPI)**|
| 4    | 2560 × 1440  | 2×→DS  | More space             |
| 5    | 3008 × 1692  | 2×→DS  | Maximum space          |

**Fractional Scale Rendering Pipeline:** For any non-integer "Looks like" mode, the compositor renders the entire frame at 2× the logical resolution into an offscreen buffer, then applies a single high-quality Lanczos-3 downscale pass to native output resolution. This avoids the blurriness of direct fractional scaling. GPU memory cost: 4× logical framebuffer during composition only.

#### Settings > Display UI
-   **Layout:** Horizontal row of 5 thumbnail cards per connected monitor. Each card shows a miniature desktop preview with window sizes proportional to that mode's logical resolution.
-   **Label:** Below each thumbnail: `Looks like {W} × {H}`. Below the selected card: `{W} × {H} @ {scale}×` in secondary text.
-   **Selection Interaction:** Clicking a card applies it *immediately* as a live preview. A banner appears at top: "Display changed. Reverting in 15 seconds… [Keep Changes]". Timer resets on any interaction with the Keep button. If timer expires, previous mode restores atomically.
-   **Per-Monitor:** Each monitor has its own independent row. Dragging the arrangement preview updates coordinates without changing scale. Mixed-scale setups (e.g., 4K laptop at 2× + 1080p external at 1×) are fully supported; cursor transitions use logical-coordinate mapping, not pixel mapping.

---

## 2. Boot Splash: Tricolour Glass Aesthetic (Plymouth + GRUB)

### Flag Code Compliance Principles
-   **No literal flag rendering.** No Ashoka Chakra emblem, no horizontal band proportions matching the national flag, no text superimposed on tricolour fields.
-   **Abstract gradient only.** Colours used as ambient light/glass tint, never as a rectangular field with defined boundaries.
-   **Chakra as geometry, not symbol.** If spokes appear, they are a loading indicator derived from radial symmetry, not a reproduction of the Ashoka Chakra. Use 12 spokes (not 24) to further distinguish from the national emblem.
-   **Colours exact:** Saffron `#FF9933`, White `#FFFFFF`, India Green `#138808`, Navy `#000080`.

### Recommended Concept: "Frosted Prism"

#### Composition
-   **Background:** Solid Obsidian Black `#0A0A0A`. No texture, no vignette. Pure dark field ensures OLED/LCD black uniformity and zero banding.
-   **Glass Panel:** Centered rounded rectangle, 480 × 320 px at 1080p (960 × 640 at 4K), corner radius 24 px (48 px at 4K). Fill: white at 6% opacity. Backdrop blur: 40 px Gaussian (80 px at 4K). Border: 1 px white at 8% opacity. Drop shadow: 0 8 32 rgba(0,0,0,0.5).
-   **Tricolour Light Bands:** Three vertical gradient strips *behind* the glass panel, each 120 px wide at 1080p, spaced 40 px apart, centered horizontally. Left: saffron-to-transparent top-to-bottom. Center: white-to-transparent. Right: green-to-transparent. Each band is blurred at 60 px so colours bleed softly into the glass — they read as ambient light passing through frosted material, never as flag stripes. Opacity capped at 18% peak to prevent oversaturation.
-   **Sankasi Mark:** Centered inside the glass panel, vertically offset −20 px from true center. White, 48 px height at 1080p (96 px at 4K). Weight: Medium. Letter-spacing: +0.04 em. No glow, no shadow — relies on glass contrast.
-   **Progress Indicator:** 12-spoke radial spinner, 32 px diameter at 1080p, positioned 40 px below the wordmark. Spokes: navy `#000080` at full opacity for active spoke, fading through 11 steps to 15% opacity. Rotation: 1 revolution per 1.2 seconds, linear easing. *Not* the Ashoka Chakra — deliberately 12 spokes, thinner stroke weight (2 px vs. chakra's proportional thickness), and navy-only colour.
-   **Typography:** System font (Sankasi Sans or Inter), Regular weight. Status text ("Loading…", "Starting services…") appears 24 px below spinner, 14 px at 1080p, white at 60% opacity. Max 20 characters; truncates with ellipsis.

#### Animation Timeline
| Phase              | Duration | Easing           | Notes                              |
| :----------------- | :------- | :--------------- | :--------------------------------- |
| Black → glass fade | 400 ms   | ease-out-cubic   | Glass panel + bands fade in together|
| Wordmark fade      | 300 ms   | ease-out         | Starts at t=200 ms                 |
| Spinner start      | Instant  | —                | Starts at t=400 ms                 |
| Status text fade   | 200 ms   | ease-in          | On first status message            |
| Spinner → greeter  | 350 ms   | ease-in-out      | Spinner fades, glass dissolves     |
| Total max dwell    | 8 s      | —                | Hard cap; force-greeter after      |

#### Accessibility & Reduced Motion
-   **No flashing:** Peak luminance change rate < 3 Hz. Spinner rotation is continuous, never pulsing.
-   **Reduced motion mode** (`prefers-reduced-motion` or kernel param `sankasi.reduced_motion=1`): Glass panel and wordmark appear instantly (no fade). Spinner replaced by static navy dot. Status text still updates. Total transition to greeter: instant crossfade, 150 ms.
-   **High contrast fallback:** If EDID reports HDR or user has `high_contrast=1`, glass panel border increases to 2 px white at 20%, wordmark goes to 100% white, spinner spokes go to 100% navy.

#### Dark Mode Friendliness
The entire composition is dark-native. Obsidian background means zero backlight bloom on OLED. Glass panel luminance peaks at ~12 cd/m² equivalent — comfortable in dim rooms. No white-dominant frames exist at any point.

#### Alternative Concept (Not Recommended): "Horizon Glow"
A single horizontal gradient line spanning 80% screen width at vertical center, saffron→white→green, 4 px tall, blurred to 20 px vertical spread. Sankasi mark above, spinner below. *Rejected because:* the horizontal tricolour band reads too closely as a flag abstraction, risking Flag Code concerns even without explicit proportions. Less visually distinctive at small sizes. Lacks the depth/glass signature that defines Sankasi's Obsidian Black identity.

#### Implementation Notes
-   **GRUB theme:** Static PNG pre-rendered at 1920×1080 and 3840×2160. Plymouth handles animation. GRUB shows the static first frame only (no GRUB-side animation).
-   **Plymouth plugin:** Custom `sankasi-glass.so` using libdrm/KMS direct scanout. No X11/Wayland dependency. Renders at native resolution; scales assets via pre-baked 1× and 2× PNG atlases selected at init from EDID.
-   **Fallback:** If Plymouth fails or times out (>8 s), systemd-logind greeter launches immediately. Last visible splash frame is *not* frozen — screen goes black for 100 ms before greeter to avoid stuck-pixel perception.
