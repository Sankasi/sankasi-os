## 2. Boot Splash: "Frosted Prism" v2 — Tricolour Glass Aesthetic (Plymouth + GRUB)

> **Revision:** v2 supersedes section 2 of `scaling-and-splash.md`. All values below are exact and measurable. Where v1 left parameters undefined or produced unreadable results, v2 provides corrected values derived from pixel-level audit of the builder's 1080p and 4K renders.

### Flag Code Compliance Principles
-   **No literal flag rendering.** No Ashoka Chakra emblem, no horizontal band proportions matching the national flag, no text superimposed on tricolour fields.
-   **Abstract gradient only.** Colours used as ambient light/glass tint, never as a rectangular field with defined boundaries.
-   **Chakra as geometry, not symbol.** If spokes appear, they are a loading indicator derived from radial symmetry, not a reproduction of the Ashoka Chakra. Use 12 spokes (not 24) to further distinguish from the national emblem.
-   **Colours exact:** Saffron `#FF9933`, White `#FFFFFF`, India Green `#138808`, Navy `#000080`.

---

### Composition (v2 Revised Values)

#### Background
-   Solid Obsidian Black `#0A0A0A`. No texture, no vignette, no gradient. Pure dark field ensures OLED/LCD black uniformity and zero banding.

#### Glass Panel
| Property | 1080p | 4K | Notes |
| :--- | :--- | :--- | :--- |
| Size | 480 × 320 px | 960 × 640 px | Centered on screen |
| Corner radius | 24 px | 48 px | Uniform all corners |
| Fill | `rgba(255,255,255,0.08)` | same | **v1 was 6%; raised to 8%** for better wordmark contrast |
| Backdrop blur | 40 px Gaussian | 80 px Gaussian | Unchanged |
| Border | 1 px `rgba(255,255,255,0.12)` | same | **v1 was 8%; raised to 12%** so panel edge reads against obsidian |
| Drop shadow | `0 8 32 rgba(0,0,0,0.5)` | `0 16 64 rgba(0,0,0,0.5)` | Unchanged |

#### Tricolour Light Bands (v2 Corrected)
Three vertical gradient strips rendered *behind* the glass panel, centered horizontally as a group.

| Property | 1080p | 4K | Notes |
| :--- | :--- | :--- | :--- |
| Band width | 120 px each | 240 px each | Unchanged from v1 |
| Band height | **280 px** | **560 px** | **NEW: v1 left undefined.** Extends nearly full glass height so colour bleeds through the frosted surface visibly |
| Band spacing | 40 px between edges | 80 px | Unchanged |
| Vertical position | Centered on glass panel | same | Top edge of band group = glass top + 20 px |
| Gradient direction | Top-to-bottom | same | Peak colour at 30% from top → transparent at bottom |
| Blur radius | **40 px Gaussian** | **80 px Gaussian** | **v1 was 60 px; reduced to 40 px** so colour concentrates enough to read through glass without bleeding into uniform grey |
| Glow layer | Additive glow pass, 20 px spread | 40 px spread | **NEW:** secondary soft bloom composited additively over the blurred band to boost perceived luminance without increasing peak alpha |

**Band colours and peak alpha (v2 corrected):**

| Band | Colour | Peak Alpha | Effective blended RGB on #0A0A0A | Notes |
| :--- | :--- | :--- | :--- | :--- |
| Left (Saffron) | `#FF9933` | **35%** | ≈ `(89, 53, 17)` | **v1 was 18%; raised to 35%.** Pixel audit showed 0 saffron-classified pixels at 18%+60px blur |
| Center (White) | `#FFFFFF` | **22%** | ≈ `(56, 56, 56)` | **v1 was 18%; raised to 22%.** White reads adequately but benefits from slight boost |
| Right (Green) | `#138808` | **35%** | ≈ `(7, 48, 3)` | **v1 was 18%; raised to 35%.** Pixel audit showed only 258 green-classified pixels across entire center crop |

> **Rationale for alpha increase:** At v1's 18% peak with 60 px blur, the effective per-pixel contribution after Gaussian falloff averaged ~4–6% across the visible band area, which blended into the glass fill's own 6% white and became imperceptible. Raising to 35% peak with tighter 40 px blur yields ~12–18% effective contribution at band center, producing clearly distinguishable warm/cool tonal zones through the frosted glass while remaining abstract and non-flag-like.

#### Sankasi Wordmark
| Property | 1080p | 4K | Notes |
| :--- | :--- | :--- | :--- |
| Height | 48 px | 96 px | Unchanged |
| Weight | Medium (500) | same | Unchanged |
| Letter-spacing | +0.04 em | same | Unchanged |
| Colour | `#FFFFFF` | same | Unchanged |
| Opacity | **90%** | same | **NEW: v1 left undefined.** Set to 90% (not 100%) to maintain glassy subtlety while ensuring legibility against 8% glass fill |
| Vertical offset | −20 px from glass center | same | Unchanged |
| Shadow/glow | None | same | Relies on glass contrast; no additional effects |

#### Progress Indicator (Spinner) (v2 Corrected)
| Property | 1080p | 4K | Notes |
| :--- | :--- | :--- | :--- |
| Diameter | 32 px | 64 px | Unchanged |
| Position | 40 px below wordmark baseline | 80 px | Unchanged |
| Spoke count | 12 | same | Not the Ashoka Chakra |
| Stroke width | 2.5 px | 5 px | **v1 was 2 px; raised to 2.5 px** for visibility at small size |
| Active spoke colour | `#4A6FA5` | same | **v1 was pure navy `#000080`; changed to lighter navy tint.** Pure navy (#000080 = RGB 0,0,128) has luminance 11.3 on a 0–255 scale, producing <5% contrast against the ~44 avg glass background. `#4A6FA5` (RGB 74,111,165) retains clear navy identity while achieving WCAG AA contrast ratio ≥3:1 against the glass |
| Active spoke halo | `rgba(74,111,165,0.4)` glow, 4 px spread | 8 px spread | **NEW:** soft luminous halo behind active spoke ensures navy reads as distinct from glass even at peripheral vision |
| Trail fade | 11 steps from active spoke, last step at **25% opacity** | same | **v1 was 15%; raised to 25%** so trailing spokes remain visible |
| Rotation speed | 1 rev / 1.2 s, linear | same | Unchanged |

> **Navy visibility rationale:** The v1 navy spinner (`#000080`) measured only 176 navy-classified pixels in a 129,600-pixel center crop — effectively invisible. The root cause is that `#000080` has relative luminance 0.044 (sRGB), which against the glass panel's blended background luminance of ~0.025 yields a contrast ratio of only 1.4:1, far below the 3:1 minimum for UI elements. `#4A6FA5` has relative luminance 0.155, yielding contrast ratio 4.3:1 against the same background — passing WCAG AA for graphical objects while remaining unambiguously navy blue.

#### Status Text
| Property | 1080p | 4K | Notes |
| :--- | :--- | :--- | :--- |
| Font size | 14 px | 28 px | Unchanged |
| Weight | Regular (400) | same | Unchanged |
| Colour | `#FFFFFF` | same | Unchanged |
| Opacity | **70%** | same | **v1 said 60%; raised to 70%** for readability at small size |
| Position | 24 px below spinner | 48 px | Unchanged |
| Max length | 20 chars, ellipsis truncate | same | Unchanged |

---

### Animation Timeline
| Phase | Duration | Easing | Notes |
| :--- | :--- | :--- | :--- |
| Black → glass fade | 400 ms | ease-out-cubic | Glass panel + bands fade in together |
| Wordmark fade | 300 ms | ease-out | Starts at t=200 ms |
| Spinner start | Instant | — | Starts at t=400 ms |
| Status text fade | 200 ms | ease-in | On first status message |
| Spinner → greeter | 350 ms | ease-in-out | Spinner fades, glass dissolves |
| Total max dwell | 8 s | — | Hard cap; force-greeter after |

---

### Accessibility Variants (v2 Revised)

#### High Contrast Mode
Triggered by: EDID HDR flag OR kernel param `sankasi.high_contrast=1`.

| Element | Normal | High Contrast |
| :--- | :--- | :--- |
| Glass border | 1 px @ 12% white | **2 px @ 30% white** |
| Glass fill | 8% white | **12% white** |
| Wordmark opacity | 90% | **100%** |
| Band peak alpha (all three) | 35% / 22% / 35% | **50% / 35% / 50%** |
| Spinner active colour | `#4A6FA5` | **`#6B8FC7`** (lighter navy, luminance 0.24) |
| Spinner halo | 4 px @ 40% | **6 px @ 60%** |
| Spinner trail floor | 25% | **40%** |
| Status text opacity | 70% | **100%** |

#### Reduced Motion Mode
Triggered by: `prefers-reduced-motion` OR kernel param `sankasi.reduced_motion=1`.

| Element | Normal | Reduced Motion |
| :--- | :--- | :--- |
| Glass + bands entrance | 400 ms fade | **Instant (no animation)** |
| Wordmark entrance | 300 ms fade | **Instant** |
| Spinner | Rotating 12-spoke | **Static dot**, 8 px diameter, colour `#4A6FA5`, no halo, no trail |
| Status text updates | Animated fade-in | **Instant swap**, no transition |
| Exit transition | 350 ms dissolve | **150 ms crossfade** |
| Band colours/alphas | As normal spec | Same values, just no entrance animation |

---

### Dark Mode Friendliness
The entire composition is dark-native. Obsidian background means zero backlight bloom on OLED. Glass panel luminance peaks at ~15 cd/m² equivalent (up from ~12 in v1 due to increased fill/band alpha) — still comfortable in dim rooms. No white-dominant frames exist at any point.

---

### What Changed vs v1

| Parameter | v1 Value | v2 Value | Reason |
| :--- | :--- | :--- | :--- |
| Band peak alpha (saffron/green) | 18% | **35%** | Pixel audit: 0 saffron pixels, 258 green pixels detected at v1 values |
| Band peak alpha (white) | 18% | **22%** | Marginal improvement; white was barely adequate |
| Band blur radius | 60 px | **40 px** | Tighter blur concentrates colour; 60 px dispersed it below perceptual threshold |
| Band height | *undefined* | **280 px (1080p)** | Was missing; now extends near-full glass height |
| Band glow layer | *none* | **Additive, 20 px spread** | Secondary bloom boosts perceived luminance without raising peak alpha further |
| Glass fill opacity | 6% | **8%** | Better wordmark contrast floor |
| Glass border opacity | 8% | **12%** | Panel edge now reads against obsidian |
| Wordmark opacity | *undefined* | **90%** | Was missing; 90% balances legibility and glass aesthetic |
| Spinner active colour | `#000080` | **`#4A6FA5`** | Pure navy had 1.4:1 contrast ratio; new tint achieves 4.3:1 (WCAG AA) |
| Spinner stroke width | 2 px | **2.5 px** | Thicker stroke survives subpixel rendering at 32 px diameter |
| Spinner halo | *none* | **4 px @ 40% glow** | Ensures navy reads as distinct element against glass |
| Spinner trail floor | 15% | **25%** | Trailing spokes were vanishing |
| Status text opacity | 60% | **70%** | Small text needs higher contrast |
| HC band alpha | 100% navy / unspecified bands | **50%/35%/50% bands, lighter navy** | v1 HC only adjusted spinner; now all elements scale proportionally |
| RM spinner | "static navy dot" | **Static dot, `#4A6FA5`, 8 px** | Matches new navy tint; explicit size |

---

### Builder Checklist — Measurable Pixel Assertions

Run these assertions against rendered PNG frames at both 1080p and 4K. All thresholds are minimums; exceeding them is acceptable.

- [ ] **Glass panel bounds:** Non-black pixel bounding box in center region matches spec dimensions ±2 px (480×320 @1080p, 960×640 @4K)
- [ ] **Saffron band presence:** ≥500 pixels in left-third-of-glass crop with R > 80, G < 120, B < 60 @1080p (≥2000 @4K)
- [ ] **Green band presence:** ≥500 pixels in right-third-of-glass crop with G > 50, R < 80, B < 60 @1080p (≥2000 @4K)
- [ ] **White band presence:** ≥300 pixels in center-third-of-glass crop with R,G,B all > 100 @1080p (≥1200 @4K)
- [ ] **Tricolour separation:** Mean hue angle difference between left-third and right-third crops ≥ 30° in HSV space (confirms saffron vs green are distinguishable, not merged into grey)
- [ ] **Spinner active spoke contrast:** Peak spoke pixel luminance / local background luminance ≥ 3.0 (WCAG AA graphical object minimum)
- [ ] **Spinner spoke count:** Exactly 12 distinct angular maxima in radial luminance profile at spinner radius
- [ ] **Spinner halo:** Pixels within 4 px of active spoke centroid have alpha ≥ 30% of spoke peak (confirms glow layer is present)
- [ ] **Wordmark legibility:** Minimum character bounding-box contrast ratio ≥ 7:1 against local glass background (WCAG AAA text)
- [ ] **Glass border visibility:** Edge pixels along panel perimeter have luminance ≥ 1.5× adjacent interior pixels
- [ ] **High contrast mode deltas:** Band alpha ≥ 45%, spinner colour luminance ≥ 0.20, border width ≥ 2 px
- [ ] **Reduced motion mode:** No frame-to-frame luminance delta > 5% in any 100×100 px region (confirms no animation); static dot present at spinner position with diameter 8±1 px @1080p
- [ ] **Background purity:** All pixels outside glass panel bounding box + 20 px margin are exactly `#0A0A0A` (no stray gradients, vignettes, or compression artefacts above noise floor)
- [ ] **4K scaling consistency:** All 4K measurements equal 2× their 1080p counterparts ±1 px (except alpha/opacity values which are resolution-independent)

---

### Implementation Notes
-   **GRUB theme:** Static PNG pre-rendered at 1920×1080 and 3840×2160. Plymouth handles animation. GRUB shows the static first frame only (no GRUB-side animation).
-   **Plymouth plugin:** Custom `sankasi-glass.so` using libdrm/KMS direct scanout. No X11/Wayland dependency. Renders at native resolution; scales assets via pre-baked 1× and 2× PNG atlases selected at init from EDID.
-   **Fallback:** If Plymouth fails or times out (>8 s), systemd-logind greeter launches immediately. Last visible splash frame is *not* frozen — screen goes black for 100 ms before greeter to avoid stuck-pixel perception.
-   **Band rendering order:** Background → tricolour bands (blurred + glow) → glass panel (fill + backdrop-blur + border) → wordmark → spinner → status text. Bands MUST composite behind glass so the frosted effect modulates their appearance.