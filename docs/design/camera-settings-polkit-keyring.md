# Sankasi OS — Camera Settings, Polkit & Keyring Visual Spec

Dark theme (Obsidian Black). All values are logical pixels at scale 2 unless noted.
Every value cites its source section. No gloss, no glare; depth from shadows and blur only
(`depth-text-glass-rev1.md` preamble).

---

## Part 1 — Camera Settings Sheet (BL3142)

### 1.1 Trigger and placement

| Property | Value | Source |
|---|---|---|
| Trigger | Gear icon (⚙️) in Camera window top-right, 16 px from right edge, 16 px below title bar bottom | `viewer-camera.md` §2.8 position convention; `space.4` = 16 px |
| Sheet anchor | Bottom-centre of Camera preview area, 24 px above shutter button row | `space.6` = 24 px section separation |
| Open animation | Slide up translateY +40 → 0, opacity 0 → 1, 360 ms standard ease | `look-and-feel.md` §9 slow token; `rows.txt` BL3142 |
| Close animation | Reverse slide, 220 ms standard ease | `look-and-feel.md` §9 base |
| Backdrop dim | None — sheet floats over live preview without obscuring it | Flat aesthetic; preview remains visible for grid/timer feedback |

### 1.2 Sheet container

| Property | Value | Source |
|---|---|---|
| Material | `material.sheet` glass: blur 18 px, saturation 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1 (matches popover/notification treatment); `rows.txt` BL3142 |
| Width | 320 px | Fits within 800 px default Camera window (`viewer-camera.md` §2.1) with 16 px margins each side |
| Corner radius | `xl` = 20 px, squircle smoothing 0.6 | `look-and-feel.md` §7 (sheet/dialog role) |
| Elevation | e4: (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32) | `look-and-feel.md` §8 (active dialog/sheet) |
| Border | 1 px `border` token outline | `look-and-feel.md` §3.3 active window convention |
| Padding | 16 px horizontal, 12 px vertical top/bottom | `space.4` horizontal; `section_gap` = 12 px vertical |

### 1.3 Sheet title

| Property | Value | Source |
|---|---|---|
| Text | "Camera Settings" | Component identity |
| Style | `title3` 18 px / 24 px line, weight 650, `text_primary` | `look-and-feel.md` §5 (card/sheet title) |
| Position | Top of sheet content area, left-aligned to padding | — |
| Bottom margin | 12 px to first row | `section_gap` |

### 1.4 Settings rows

Six rows in fixed order. Each row is a horizontal arrangement of label and control.

| Row | Label | Control | Notes |
|---|---|---|---|
| Resolution | "Resolution" | Dropdown select | Populated from V4L2 `VIDIOC_ENUM_FRAMESIZES`; shows current mode (e.g., "1920 × 1080") |
| Grid overlay | "Grid overlay" | Toggle switch | Rule-of-thirds; 1 px divider lines at 40 % opacity on preview |
| Self-timer | "Self-timer" | Segmented selector | Three segments: "Off" / "3 s" / "10 s" |
| Capture sound | "Capture sound" | Toggle switch | Enabled by default |
| Mirror front camera | "Mirror front camera" | Toggle switch | Disabled when rear camera active; per-session only |
| Save location | "Save location" | Ghost action label | Shows current path (e.g., "~/Pictures"); click opens folder picker |

#### 1.4.1 Row geometry

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | `row` token (`look-and-feel.md` §6) |
| Vertical gap between rows | 4 px | `space.1` tight inner gap |
| Label style | `body` 13 px / 18 px, weight 400, `text_primary` | `look-and-feel.md` §5 |
| Label width | Auto (left-aligned, min 120 px) | Allows control alignment |
| Control alignment | Right edge of row, flush to sheet padding | Consistent trailing-edge alignment |

#### 1.4.2 Dropdown (Resolution)

| Property | Value | Source |
|---|---|---|
| Trigger appearance | Ghost button style: 1 px `border` stroke, `text_action` label, radius `md` = 10 px | `depth-text-glass-rev1.md` §3.3 ghost button convention |
| Size | Min-width 140 px, height 28 px | `look-and-feel.md` §6 pointer target; fits row |
| Chevron | 12 px down-arrow glyph, `text_secondary`, right-aligned inside trigger | Standard dropdown indicator |
| Menu material | `material.popover` glass: blur 18 px, sat 0.95, tint α 0.68 dark | `depth-text-glass-rev1.md` §2.1 |
| Menu elevation | e2 | `look-and-feel.md` §8 (popover) |
| Menu row height | 32 px | `look-and-feel.md` §2.3 app menu row spec |
| Selected item | `selected` fill, `text_primary` label | `look-and-feel.md` §4 persistent selection |
| Hover | `hover` fill, 140 ms standard ease | `look-and-feel.md` §4, §9 fast |

#### 1.4.3 Toggle switch

| Property | Value | Source |
|---|---|---|
| Track size | 40 × 22 px pill | `look-and-feel.md` §Controls |
| Knob | 18 px white circle, inset 2 px | `look-and-feel.md` §Controls |
| On state | `accent` track (#3569BD), white knob right | `look-and-feel.md` §4 primary action |
| Off state | `muted` track, white knob left | `look-and-feel.md` §Controls; `depth-text-glass-rev1.md` §3.1 off-track uses muted tone |
| Transition | 140 ms standard ease knob slide | `look-and-feel.md` §9 fast |
| Focus ring | 2-colour: outer `#FFFFFF` + inner `#0A1828`, radius = pill − 1 px | `focus-ring-and-rulings.md` §2.1–2.2 |

#### 1.4.4 Segmented selector (Self-timer)

| Property | Value | Source |
|---|---|---|
| Total size | 144 × 28 px (three 48 px segments) | Fits row; matches Photo/Video segmented control proportions (`viewer-camera.md` §2.4) |
| Track | 1 px `border` stroke, radius `pill` | `look-and-feel.md` §7 pill |
| Active segment | `selected` fill, `text_primary` label, `headline` 13 px weight 600 | `look-and-feel.md` §4, §5 |
| Inactive segment | Transparent fill, `text_secondary` label | `look-and-feel.md` §4 |
| Transition | 140 ms standard ease fill slide | `look-and-feel.md` §9 fast |
| Labels | "Off" / "3 s" / "10 s" | `rows.txt` BL3142 |

#### 1.4.5 Save location ghost action

| Property | Value | Source |
|---|---|---|
| Label style | `text_action` (#5A9FD4), `body` 13 px | `depth-text-glass-rev1.md` §3.1 readable action text |
| Truncation | Ellipsis at max 160 px | Prevents overflow in 320 px sheet |
| Hover | `text_action_hover` (#7AB8E8) | `depth-text-glass-rev1.md` §3.3 |
| Click action | Opens native folder picker dialog | System integration |

### 1.5 Preview feedback

#### 1.5.1 Grid overlay

| Property | Value | Source |
|---|---|---|
| Pattern | Rule-of-thirds: two horizontal + two vertical lines dividing preview into nine equal rectangles | `rows.txt` BL3142 |
| Line style | 1 px solid, `text_primary` at 40 % opacity | Hairline convention (`look-and-feel.md` §1); 40 % matches divider token usage |
| Visibility | Immediate on toggle change; no animation | Instant state feedback |
| Z-order | Above preview feed, below shutter button and OSD elements | Overlay layer |

#### 1.5.2 Self-timer countdown

| Property | Value | Source |
|---|---|---|
| Trigger | Shutter button press while self-timer ≠ Off | `rows.txt` BL3142 |
| Countdown display | Large centred numeral in preview area: `figure` 32 px / 36 px, weight 500, `text_primary`, tabular-nums | `look-and-feel.md` §5 figure role; tabular lining for stable width during count |
| Position | Dead centre of preview area | Maximum visibility |
| Count behaviour | Decrements once per second from selected value (3 or 10) to 0; shutter fires at 0 | `rows.txt` BL3142 |
| Cancellation | Any settings change or camera switch cancels countdown | Safety: prevent stale capture |
| Reduced motion | Numeral appears instantly at each second; no fade or scale transition | `look-and-feel.md` §9 prefers-reduced-motion |

### 1.6 Keyboard and focus

| Element | Focus ring | Tab order |
|---|---|---|
| Dropdown trigger | 2-colour per `focus-ring-and-rulings.md` §2 | 1st |
| Grid toggle | 2-colour ring on track | 2nd |
| Self-timer segments | Ring on active segment; arrow keys move between segments | 3rd |
| Sound toggle | 2-colour ring on track | 4th |
| Mirror toggle | 2-colour ring on track | 5th |
| Save location label | 2-colour ring, radius `md` − 1 px | 6th |
| Escape key | Closes sheet, returns focus to gear trigger | — |

---

## Part 2 — Polkit Authentication Dialog (BL3249, BL3250)

### 2.1 Trigger and modality

| Property | Value | Source |
|---|---|---|
| Trigger | Privileged action requested via PolicyKit (e.g., mount disk, install package) | `rows.txt` BL3249 |
| Modality | Application-modal to the requesting app's window; blocks that app only | Standard polkit agent behaviour |
| Timeout | 30 s; auto-cancel with no authentication | `rows.txt` BL3249 design decision |
| Cache | Successful auth cached 5 min per action ID + UID; cleared on session lock | `rows.txt` BL3250 |

### 2.2 Dialog container

| Property | Value | Source |
|---|---|---|
| Material | `material.sheet` glass: blur 18 px, saturation 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1; `rows.txt` BL3249 references sheet material |
| Width | 400 px | `rows.txt` BL3249 design decision |
| Height | Auto (content-driven, ~220 px typical) | Accommodates icon, text, user picker, password, buttons |
| Corner radius | `xl` = 20 px, squircle smoothing 0.6 | `look-and-feel.md` §7 dialog role |
| Elevation | e4: (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32) | `look-and-feel.md` §8 active dialog |
| Border | 1 px `border` token outline | `look-and-feel.md` §3.3 |
| Padding | 24 px all sides | `space.6` section separation for dialog breathing room |
| Entrance animation | Scale 0.96 → 1.0 + opacity 0 → 1, 360 ms standard ease | `look-and-feel.md` §9 slow (dialog enter); no spring |

### 2.3 Content layout

Vertical stack, 16 px gap between sections (`space.4`).

#### 2.3.1 Header row

| Element | Size | Style | Notes |
|---|---|---|---|
| Requester app icon | 48 × 48 px | App-provided icon, radius `md` = 10 px | `rows.txt` BL3249 admin avatar size applied to app icon for consistency |
| Action text | Auto width | `title3` 18 px / 24 px, weight 650, `text_primary` | Describes the privileged action (e.g., "Mount external drive") |
| Layout | Icon left, text right, 16 px gap | Horizontal row, vertically centred | `space.4` gap |

#### 2.3.2 User picker (multi-admin only)

| Property | Value | Source |
|---|---|---|
| Visibility | Shown only when ≥ 2 admin users exist on system | `rows.txt` BL3249 user picker condition |
| Style | Dropdown identical to Camera resolution dropdown (§1.4.2) | Consistency across OS |
| Default selection | Current session user | Most likely authenticator |
| Avatar in dropdown | 20 px circle beside username | Matches top-bar user avatar convention (`look-and-feel.md` §1.3) |
| Single-admin case | Picker hidden; username shown as static `body` label in `text_secondary` | No unnecessary interaction |

#### 2.3.3 Password field

| Property | Value | Source |
|---|---|---|
| Height | 36 px | `row` token |
| Border | 1 px `border` token, radius `md` = 10 px | `look-and-feel.md` §7 field radius |
| Background | Transparent (glass surface shows through) | Material consistency |
| Placeholder | "Password" in `text_muted` | `look-and-feel.md` §5 |
| Text style | `body` 13 px, `text_primary`, masked (●) | Standard password entry |
| Focus state | 2-colour ring: outer `#FFFFFF` + inner `#0A1828`, radius `md` − 1 px = 9 px | `focus-ring-and-rulings.md` §2.1–2.2 |
| Auto-focus | Yes, on dialog open | Reduce interaction cost |

#### 2.3.4 Inline error message

| Property | Value | Source |
|---|---|---|
| Trigger | Failed authentication attempt | Wrong password, timeout, PAM error |
| Position | Directly below password field, 4 px gap | `space.1` tight association |
| Style | `caption` 12 px / 16 px, `danger` colour | Status-never-colour-alone: caption provides text; danger provides urgency (`look-and-feel.md` §11) |
| Animation | Fade in 140 ms standard ease; **no shake** | `rows.txt` BL3249 explicitly prohibits shake; flat aesthetic avoids attention-grabbing motion |
| Persistence | Visible until next password submission or cancel | Clear error state |
| Example text | "Incorrect password" or "Authentication timed out" | Contextual to failure reason |

#### 2.3.5 Button row

| Property | Value | Source |
|---|---|---|
| Layout | Horizontal row, right-aligned, 8 px gap between buttons | `space.2` small gap; right-align follows platform convention for confirmation dialogs |
| Top margin | 8 px from error message or password field | `space.2` |
| Cancel button | Ghost style: 1 px `border` stroke, `text_action` label, radius `md`, height 32 px, min-width 80 px | `depth-text-glass-rev1.md` §3.3 ghost button |
| Authenticate button | Filled style: `accent` fill (#3569BD), `accent_fg` (white) label, radius `md`, height 32 px, min-width 100 px | `look-and-feel.md` §4 primary action |
| Hover (Cancel) | `hover` fill behind label, 140 ms | `look-and-feel.md` §4, §9 fast |
| Hover (Authenticate) | `accent_hover` fill, 140 ms | `look-and-feel.md` §4 |
| Pressed | `selected` fill (Cancel) / `accent_press` fill (Authenticate), instant 80 ms | `look-and-feel.md` §4 |
| Focus ring | 2-colour per `focus-ring-and-rulings.md` §2 on both buttons | Keyboard accessible |
| Default focus | Authenticate button | Most common action |
| Enter key | Submits authentication (same as clicking Authenticate) | Standard dialog behaviour |
| Escape key | Cancels dialog (same as clicking Cancel) | Standard dialog behaviour |

### 2.4 Keyboard and focus order

| Order | Element | Notes |
|---|---|---|
| 1 | User picker dropdown (if visible) | Skipped in single-admin case |
| 2 | Password field | Auto-focused on open |
| 3 | Cancel button | |
| 4 | Authenticate button | Default focused if password non-empty |

---

## Part 3 — Keyring Unlock Prompt (BL3251)

### 3.1 Trigger condition

| Property | Value | Source |
|---|---|---|
| Normal path | PAM module `pam_gnome_keyring` unlocks keyring automatically at login when password matches | `rows.txt` BL3251 |
| Failure trigger | Login password ≠ keyring password (password changed outside keyring, corrupted keyring, manual keyring reset) | This prompt appears only on automatic unlock failure |
| Timing | After successful login, before desktop session fully loads | Blocks access to stored secrets until resolved |

### 3.2 Dialog container

Identical to Polkit dialog (§2.2) except:

| Property | Value | Source |
|---|---|---|
| Material | `material.sheet` glass (same parameters) | Consistency with security prompts |
| Width | 400 px | Same as polkit for visual family |
| Elevation | e4 | Same as polkit |
| Entrance animation | 360 ms standard ease scale + fade | `look-and-feel.md` §9 slow |

### 3.3 Content layout

#### 3.3.1 Header

| Element | Value | Source |
|---|---|---|
| Icon | 48 × 48 px keyring/lock icon, `accent` fill | Identity: keyring-specific; accent signals system-level importance |
| Title | "Unlock Keyring" | `title3` 18 px / 24 px, weight 650, `text_primary` |
| Body | "Your login password no longer unlocks the keyring. Enter your old password to update it, or create a new keyring." | `body` 13 px / 18 px, `text_secondary`; explains situation and options |

#### 3.3.2 Password field

Identical to Polkit password field (§2.3.3) except:
- Placeholder: "Old password" (update flow) or "New password" (create flow)
- Label above field: `caption` 12 px `text_muted` reading "Old password" or "New keyring password"

#### 3.3.3 Action buttons

| Button | Style | Action |
|---|---|---|
| Create New Keyring | Ghost: `border` stroke, `danger` label (destructive: discards old secrets) | Creates fresh keyring; warns via secondary confirmation |
| Unlock | Filled: `accent` fill, `accent_fg` label | Attempts unlock with entered password |
| Cancel | Ghost: `border` stroke, `text_action` label | Dismisses prompt; keyring remains locked; apps requiring secrets will fail gracefully |

Button layout: Cancel left, Create New Keyring centre-left, Unlock right. 8 px gap. Right-aligned cluster.

#### 3.3.4 Inline error

Same treatment as Polkit (§2.3.4): `caption` 12 px `danger` below password field, fade-in 140 ms, no shake. Example: "Password does not match keyring" or "Keyring data corrupted — create a new keyring".

### 3.4 Keyboard and focus

| Order | Element |
|---|---|
| 1 | Password field (auto-focused) |
| 2 | Create New Keyring button |
| 3 | Unlock button (default focus if password non-empty) |
| 4 | Cancel button |

Escape dismisses; Enter submits Unlock.

---

## Token Summary (Dark Theme, Obsidian Black)

| Token | Value | Used By |
|---|---|---|
| `surface` | `#1A1D23` | Canvas, opaque panes |
| `text_primary` | `#F1F3F4` | Headings, values, active labels |
| `text_secondary` | Theme token | Body text, inactive labels |
| `text_muted` | Theme token | Captions, placeholders, disabled |
| `text_action` | `#5A9FD4` | Ghost button labels, save location, inline actions |
| `text_action_hover` | `#7AB8E8` | Ghost/action hover state |
| `accent` | `#3569BD` | Filled buttons, toggle on-track, keyring icon |
| `accent_fg` | White | Filled button labels |
| `accent_press` | Darkened 8 % | Filled button pressed state |
| `border` | Theme token | Field borders, ghost button strokes, dividers |
| `divider` | Theme token @ 40 % | Grid overlay lines, panel edges |
| `hover` | Theme token | Hover fills |
| `selected` | Theme token | Active segments, dropdown selection |
| `danger` | Theme token | Error text, destructive button label |
| `focus_ring_outer` | `#FFFFFF` | Keyboard focus outer stroke |
| `focus_ring_inner` | `#0A1828` | Keyboard focus inner stroke |
| Radius `md` | 10 px | Fields, buttons, controls |
| Radius `xl` | 20 px | Sheet/dialog corners |
| Radius `pill` | 999 px | Toggle tracks, segmented selectors |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | Dropdown menus |
| Elevation e4 | 1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32 | Sheets, dialogs |
| Motion slow | 360 ms standard | Sheet/dialog entrance |
| Motion base | 220 ms standard | Sheet close |
| Motion fast | 140 ms standard | Hover, toggle, segment transitions |
| Motion instant | 80 ms | Press feedback |
| `material.sheet` | Blur 18, sat 0.95, tint α 0.68, noise α 0.014 lum | Camera settings, polkit, keyring |