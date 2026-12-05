# Sankasi OS — Network Rows Visual Spec (BL2558, BL2559, BL2562, BL2569)

Owner-approved visual contract for four network-related backlog rows. All sizes
are **logical px at 1×**; the compositor scales uniformly. Colours are theme
token names from `sankasi-themes.json` (Obsidian Black dark, Sankasi Silver light)
unless a literal hex is given for an identity colour. Code must match these
values exactly. Every numeric value below cites its source section.

Dark theme (Obsidian Black) is the factory default (`look-and-feel.md` §0).

> **Coordinator note (29 Nov, supersedes 1.1, 1.2, 1.3 and 1.5 for BL2558).** There is no webview engine and none will be added. The
> captive-portal login page opens in the user's default browser through `xdg-open`. Instead of the 800 x 600 login window, the shell
> shows a notification titled "Network Login Required" with the action "Open Login Page"; the action opens the page. The top-bar
> warning triangle (1.4) is unchanged: it appears once the notification is dismissed without logging in, keeps its tooltip
> "Wi-Fi login required", and clears when the probe answers 204. Everything else in this spec stands exactly as written.

---

## 1. BL2558 — Captive Portal Login Window

### 1.1 Hosting decision: built-in minimal webview, not the default browser

The captive-portal login window uses a **shell-hosted minimal webview**, not the
user's default browser. Rationale:

1. **Security isolation.** Captive portals are untrusted third-party pages that
   frequently run JavaScript to detect client state and redirect. Opening them
   in the user's primary browser exposes saved passwords, cookies, extensions
   and session state to a hostile origin. A minimal webview has no profile, no
   extensions, no saved credentials and no cookie persistence beyond the
   session.
2. **Guaranteed availability.** The user may have no default browser installed,
   or the browser may itself require network access to launch (e.g. cloud-sync
   profiles). The shell must be able to present the portal regardless.
3. **Deterministic sizing and chrome.** The 800 × 600 window with fixed title
   bar cannot be guaranteed if delegated to an arbitrary external browser with
   its own UI, minimum size and user-customised chrome.
4. **Lifecycle coupling.** Closing the portal window without authenticating
   must immediately update the top-bar warning icon (§1.4). A shell-owned
   webview provides synchronous close notification; an external browser
   requires IPC that may fail or lag.

The webview supports only HTTP/HTTPS, basic form submission and TLS. No
JavaScript APIs beyond DOM events, no file access, no popups, no downloads.

### 1.2 Window geometry and chrome

| Property | Value | Source |
|---|---|---|
| Content area | 800 × 600 px | `rows.txt` line 1 |
| Title bar height | 28 px | `look-and-feel.md` §3 |
| Total window size | 800 × 628 px (content + title bar) | Derived |
| Window radius | `xl` = 20 px, squircle smoothing 0.6 | `look-and-feel.md` §7 |
| Elevation | e4 (active dialog) | `look-and-feel.md` §8 |
| Title bar background | `title_bar` token, Aurora Glass `material.chrome`: blur 14 px, tint α 0.72 dark, saturation 1.0 | `depth-text-glass-rev1.md` §2.1; `look-and-feel.md` §1 |
| Title bar bottom edge | 1 px `divider` (active window) | `look-and-feel.md` §3 |
| Traffic-light controls | Left side, 12 px diameter each, 16 px gap (centre-to-centre 28 px), 8 px visible left padding | `look-and-feel.md` §3.1 |
| Title text | "Network Login Required" | `rows.txt` line 1 |
| Title typography | `headline` (13 px / 20 px, weight 600), `text_primary`, centred in available title area | `look-and-feel.md` §5, §3.2 |
| Window position | Centred on primary output | `rows.txt` line 1 |
| Entry animation | Scale 0.96 → 1.0 over `slow` (360 ms) standard ease | `look-and-feel.md` §9 |
| Border | 1 px `border` outline (active window) | `look-and-feel.md` §3.3 |

### 1.3 Webview content area

The 800 × 600 content region renders the portal page with no additional shell
chrome. Background is `surface` token. Scrollbars use `radius.sm` = 6 px thumb
(`look-and-feel.md` §7). No toolbar, no address bar, no navigation buttons.
The user interacts solely with the portal's own form.

### 1.4 Top-bar warning-triangle state

When the portal window is closed without successful authentication:

| Property | Value | Source |
|---|---|---|
| Icon slot | Wi-Fi / network position in right cluster | `look-and-feel.md` §1.3 |
| Hit target | 28 × 28 px | `look-and-feel.md` §1.3 |
| Base icon | Signal-strength arcs, 18 × 18 visible | `look-and-feel.md` §1.3 |
| Warning overlay | Equilateral triangle, 10 px side length, `danger` fill, positioned bottom-right of the 22 px icon bounding box (anchor: icon bottom-right corner minus 2 px inset) | Derived from §4 overlay convention; sized to remain legible at 18 px base |
| Triangle glyph | Exclamation mark: 1.5 px stroke white, vertical bar 5 px tall centred, dot 1.5 px diameter 1.5 px below bar | Consistent with `shell-micro-visuals.md` §5 glyph style |
| Tooltip text | "Wi-Fi login required" | `rows.txt` line 1 |
| Tooltip material | `material.tooltip` (e2, radius `sm` = 6 px) | `shell-micro-visuals.md` §1.3 |
| Tooltip delay | 300 ms hover | `shell-micro-visuals.md` §1.3 |
| Persistence | Icon remains until next successful connectivity probe (30 s interval per `rows.txt` line 1) or manual re-authentication | `rows.txt` line 1 |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2 when keyboard-navigated: outer 1 px `focus_ring_outer` (#FFFFFF dark), inner 1 px `focus_ring_inner` (#0A1828 dark), radius = element radius − 1 px min 2 px | `focus-ring-and-rulings.md` §2.1–2.2 |

### 1.5 Keyboard and accessibility

- Tab order within the portal window: traffic-light close button → webview content (single tab stop, portal page handles internal focus) → no other shell controls.
- Esc closes the window (same as clicking close traffic light).
- Screen reader announces: "Network Login Required, dialogue" on open; "Wi-Fi login required" as the persistent status when warning icon is present.
- The warning triangle carries both shape (triangle) and colour (`danger`) plus tooltip text — never colour alone (`look-and-feel.md` §5, §11).

---

## 2. BL2559 — WPA-Enterprise (802.1X) Connect Dialog

### 2.1 Dialog container

| Property | Value | Source |
|---|---|---|
| Width | 420 px | Accommodates fields + padding; derived from popover max-width conventions |
| Radius | `xl` = 20 px, squircle 0.6 | `look-and-feel.md` §7 |
| Elevation | e4 | `look-and-feel.md` §8 |
| Background | `popover` token, Aurora Glass `material.popover`: blur 18 px, tint α 0.68 dark, saturation 0.95 | `depth-text-glass-rev1.md` §2.1 |
| Border | 1 px `border` stroke | `look-and-feel.md` §2 |
| Internal padding | `space.4` = 16 px all sides | `look-and-feel.md` §6 |
| Section gap | `section_gap` = 12 px between field groups | `look-and-feel.md` §6 |
| Perimeter ring | Edge alpha 0.12 dark, inner catch-light 0.035 dark | `look-and-feel.md` §2 |

### 2.2 Field layout and dimensions

All input fields share:

| Property | Value | Source |
|---|---|---|
| Height | 36 px | `rows.txt` line 2 ("standard input height 36 px") |
| Radius | `md` = 10 px | `look-and-feel.md` §7 |
| Border | 1 px `border` token | `look-and-feel.md` §4 |
| Background | `surface` token (opaque input well) | Standard field treatment |
| Text | `body` (13 px / 18 px), `text_primary` | `look-and-feel.md` §5 |
| Placeholder | `text_muted` | `look-and-feel.md` §5 |
| Label | `caption` (12 px / 16 px), `text_secondary`, 4 px above field | `look-and-feel.md` §5, §6 space.1 |
| Focus ring | 2-colour: outer 1 px `focus_ring_outer`, inner 1 px `focus_ring_inner`, radius = 10 − 1 = 9 px | `focus-ring-and-rulings.md` §2.2 |
| Horizontal spacing | Fields span full dialog width minus 2 × 16 px padding = 388 px | Derived |

### 2.3 EAP method dropdown

| Property | Value | Source |
|---|---|---|
| Control type | Dropdown (select) | `rows.txt` line 2 |
| Height | 36 px | Same as input fields |
| Radius | `md` = 10 px | `look-and-feel.md` §7 |
| Options | PEAP, TLS, TTLS | `rows.txt` line 2 |
| Label | "EAP method", `caption` `text_secondary` | Consistent with §2.2 |
| Accessibility name | "EAP method" | For screen readers |
| Keyboard order | **1st** focusable control in dialog | Logical flow: method determines subsequent fields |

### 2.4 Conditional fields by EAP method

Fields appear/disappear based on selected EAP method. Transition: `fast` (140 ms) opacity + height collapse, standard ease (`look-and-feel.md` §9).

#### PEAP (default)

| Order | Field | Type | Accessibility name | Notes |
|---|---|---|---|---|
| 2 | Identity | Text input | "Identity" | Username or anonymous identity |
| 3 | Password | Password input | "Password" | Masked entry |
| 4 | Anonymous identity | Text input | "Anonymous identity" | Optional; outer identity for privacy |
| 5 | CA certificate | File chooser button | "CA certificate" | See §2.5 |

#### TTLS

| Order | Field | Type | Accessibility name | Notes |
|---|---|---|---|---|
| 2 | Identity | Text input | "Identity" | |
| 3 | Password | Password input | "Password" | |
| 4 | Anonymous identity | Text input | "Anonymous identity" | |
| 5 | Inner authentication | Dropdown | "Inner authentication" | PAP, CHAP, MSCHAPv2 |
| 6 | CA certificate | File chooser button | "CA certificate" | |

#### TLS

| Order | Field | Type | Accessibility name | Notes |
|---|---|---|---|---|
| 2 | Identity | Text input | "Identity" | |
| 3 | User certificate | File chooser button | "User certificate" | .p12 / .pem |
| 4 | Private key | File chooser button | "Private key" | Shown only if separate from cert |
| 5 | Private key password | Password input | "Private key password" | Conditional on encrypted key |
| 6 | CA certificate | File chooser button | "CA certificate" | |

### 2.5 CA certificate file chooser

| Property | Value | Source |
|---|---|---|
| Button height | 36 px | Matches input fields |
| Button radius | `md` = 10 px | `look-and-feel.md` §7 |
| Button style | Ghost/outlined: 1 px `border`, label `text_action` (#5A9FD4 dark) | `depth-text-glass-rev1.md` §3.3 |
| Label | "Choose CA certificate…" (truncated filename replaces ellipsis when set) | Standard pattern |
| Icon | 16 × 16 document-with-check glyph, `currentColor`, left of label with `space.1` = 4 px gap | `look-and-feel.md` §6 |
| Accessibility name | "CA certificate" | |
| Hover | `hover` fill behind button, `text_action_hover` (#7AB8E8 dark) label | `depth-text-glass-rev1.md` §3.3; `look-and-feel.md` §4 |

### 2.6 Inline danger error

| Property | Value | Source |
|---|---|---|
| Position | Directly below the password field, 4 px gap (`space.1`) | `look-and-feel.md` §6; `rows.txt` line 2 |
| Typography | `caption` (12 px / 16 px), weight 400 | `look-and-feel.md` §5 |
| Colour | `danger` token | `rows.txt` line 2 |
| Icon | 12 × 12 circle-exclamation glyph, `danger`, left of text with 4 px gap | Consistent with micro-visual glyph style §5 |
| Text | "Authentication failed: invalid credentials" | `rows.txt` line 2 |
| Dialog behaviour | Dialog stays open; error appears inline without closing | `rows.txt` line 2 |
| Animation | `fast` (140 ms) opacity fade-in | `look-and-feel.md` §9 |
| Clearance | Error occupies space; subsequent fields shift down. No overlap. | Standard reflow |

### 2.7 Action buttons

| Property | Value | Source |
|---|---|---|
| Layout | Two buttons, right-aligned, 8 px gap (`space.2`) | `look-and-feel.md` §6 |
| Primary ("Connect") | `accent` fill, `accent_fg` label, height 36 px, radius `md` = 10 px, min-width 96 px | `look-and-feel.md` §4 |
| Secondary ("Cancel") | Ghost: 1 px `border`, `text_action` label, same dimensions | `depth-text-glass-rev1.md` §3.3 |
| Margin-top | `section_gap` = 12 px above button row | `look-and-feel.md` §6 |
| Keyboard order | Connect = last-but-one focusable, Cancel = last | Standard dialog convention; Esc also triggers Cancel |

### 2.8 Full keyboard order (PEAP example)

1. EAP method dropdown
2. Identity field
3. Password field
4. Anonymous identity field
5. CA certificate button
6. Connect button
7. Cancel button

Tab cycles forward; Shift+Tab reverses. Focus ring per §2.2 on every control.

---

## 3. BL2562 — Airplane Mode Toggle

### 3.1 Switch size reconciliation

`rows.txt` line 3 specifies "36 × 20 px switch per look-and-feel.md §2.4".
`look-and-feel.md` §Controls specifies "40 × 22 px pill track, 18 px knob" for
**Settings** toggle switches. These are two distinct components:

- **Status menu switch** (top-bar popover): 36 × 20 px track, 16 px thumb.
  Defined at `look-and-feel.md` §2.4: "pill, 36 × 20 px track, 16 px thumb".
- **Settings switch**: 40 × 22 px track, 18 px thumb. Defined at
  `look-and-feel.md` §Controls.

Airplane Mode lives in the **status menu** (`rows.txt` line 3: "Airplane Mode
toggle in status menu"). Therefore it uses the **36 × 20 px** switch. The
40 × 22 px switch applies only inside Settings panes. Both share the same
`switch_off` token for the off-state track (`look-and-feel.md` §2.4, BL1813).

### 3.2 Status menu row

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | `look-and-feel.md` §2.4 |
| Leading icon | Airplane glyph (see §3.4), 18 × 18 visible, `text_primary` | `look-and-feel.md` §2.4 |
| Label | "Airplane Mode", `body` (13 px / 18 px), `text_primary` | `look-and-feel.md` §5 |
| Trailing switch | 36 × 20 px track, 16 px thumb, pill radius | `look-and-feel.md` §2.4 |
| On-state track | `accent` fill, white thumb | `look-and-feel.md` §2.4 |
| Off-state track | `switch_off` token, white thumb | `look-and-feel.md` §2.4, BL1813 |
| Horizontal padding | 12 px left, 12 px right | `look-and-feel.md` §6 card_pad |
| Gap between label and switch | Auto (flex end); minimum `space.2` = 8 px | `look-and-feel.md` §6 |
| Hover | `hover` fill behind entire row, radius `md` = 10 px | `look-and-feel.md` §4 |
| Focus ring | 2-colour ring on switch when keyboard-focused: outer `focus_ring_outer`, inner `focus_ring_inner`, radius = pill − 1 px = 998 px (effectively pill) | `focus-ring-and-rulings.md` §2.2 |

### 3.3 In-progress state (enabling, max 2 s)

| Property | Value | Source |
|---|---|---|
| Duration | Max 2 seconds | `rows.txt` line 3 |
| Switch appearance | Track transitions to `accent` immediately on toggle; thumb shows 12 × 12 spinner centred in the thumb position during transition | Derived from `look-and-feel.md` §1.3 "Spinner during connect" convention |
| Spinner | 12 × 12 circular arc, 1.5 px stroke, `accent_fg` (white), rotating clockwise at 1 rev / 600 ms | Consistent with shell spinner convention |
| Label | Unchanged ("Airplane Mode") | No text change during transition |
| Leading icon | Cross-fades from previous radio icon to airplane glyph over `fast` (140 ms) | `look-and-feel.md` §9 |
| Completion | Spinner disappears; solid airplane icon fully opaque; radios confirmed disabled | `rows.txt` line 3 |
| Reduced motion | Instant swap, no spinner rotation, no cross-fade | `look-and-feel.md` §9 |

> **Coordinator note (29 Nov): spec §3 in-progress arc invisible on the white thumb; provisional: arc replaces the thumb on the accent
> track; design to confirm.** (3.3 puts a white 12 px arc on the thumb, which is white too. For now the thumb is not drawn while the
> switch is enabling and the white arc takes its place on the accent track. Design rules on it at the next review.)

> **Builder note on 3.4 (for design to confirm):** the spec gives the sizes (fuselage oval 12 x 5, wing bar 14 x 3, tail fin 4 x 4) but not the
> orientation of the wing bar. The glyph is drawn seen from above, nose to the right, the 14 px wing bar vertical across the fuselage and the
> tail fin as two 4 x 4 triangles at the rear.

> **Builder note on 3.2 (for design to confirm):** the spec does not say where the Airplane Mode row sits in the Wi-Fi popover. It is
> between the network list and the Network settings action, 12 px under the list, with no section band of its own (the popover keeps its
> two bands: header/list and list/settings).

### 3.4 Airplane glyph

Replaces signal-strength arcs in the top bar when Airplane Mode is active.

| Property | Value | Source |
|---|---|---|
| Size | 18 × 18 px visible artwork | `look-and-feel.md` §1.3 (matches Wi-Fi icon slot) |
| Hit target | 28 × 28 px | `look-and-feel.md` §1.3 |
| Style | Single-colour `currentColor`, flat symbolic, no gradients | `shell-micro-visuals.md` §5 preamble |
| Shape | Simplified side-view airplane: fuselage horizontal oval 12 × 5 px centred, wings 14 × 3 px bar at y-centre, tail fin 4 × 4 px triangle at rear. Stroke/fill unified as solid silhouette. | Original design consistent with §5 glyph vocabulary |
| Colour | `text_primary` (inherits top-bar foreground) | `look-and-feel.md` §1.3 |
| Position | Same slot as Wi-Fi/network icon in right cluster | `rows.txt` line 3 |
| Transition | `fast` (140 ms) cross-fade from arcs to airplane on enable; reverse on disable | `look-and-feel.md` §9 |

### 3.5 Disabling behaviour

Disabling Airplane Mode restores previous radio states individually
(`rows.txt` line 3). Visually: airplane glyph cross-fades back to signal arcs;
switch thumb slides to off position over `fast` (140 ms); Wi-Fi reconnects
and Bluetooth re-pairs asynchronously (no further visual specification needed
for this row; covered by respective subsystem specs).

---

## 4. BL2569 — No Network / Connected-No-Internet

### 4.1 Top-bar Wi-Fi icon with danger overlay

| Property | Value | Source |
|---|---|---|
| Base Wi-Fi icon | Signal-strength arcs, 22 × 22 px bounding box, 18 × 18 visible artwork | `rows.txt` line 4; `look-and-feel.md` §1.3 |
| Hit target | 28 × 28 px | `look-and-feel.md` §1.3 |
| Danger overlay | Equilateral triangle, **8 px** side length | `rows.txt` line 4 |
| Overlay position | Bottom-right of the 22 px icon bounding box; triangle centroid aligned to icon bottom-right corner minus 1 px inset | `rows.txt` line 4 |
| Triangle fill | `danger` token | `rows.txt` line 4 |
| Exclamation mark | White, 1 px stroke, vertical bar 4 px tall centred, dot 1 px diameter 1 px below bar | Proportional to 8 px triangle; consistent with §1.4 glyph style |
| Tooltip | "No internet connection" | `rows.txt` line 4 |
| Tooltip material | `material.tooltip` (e2, radius `sm` = 6 px) | `shell-micro-visuals.md` §1.3 |
| Tooltip delay | 300 ms | `shell-micro-visuals.md` §1.3 |
| Appearance timing | Within 2 seconds of connectivity loss | `rows.txt` line 4 |
| Clearance | Overlay clears within one frame of reconnection | `rows.txt` line 4 |
| Never colour alone | Triangle shape + exclamation glyph + tooltip text supplement the `danger` colour | `look-and-feel.md` §5, §11 |

### 4.2 Network popover subtitle: "Connected, no internet"

When DNS fails but link-layer association succeeds, the network popover shows a
subtitle under the connected network's name.

| Property | Value | Source |
|---|---|---|
| Popover container | Standard status menu popover: radius `md` = 10 px, elevation e2, `popover` background, 1 px `border` | `look-and-feel.md` §2 |
| Network row height | 36 px | `look-and-feel.md` §2.4 |
| Network name | `body` (13 px / 18 px), `text_primary` | `look-and-feel.md` §5 |
| Subtitle text | "Connected, no internet" | `rows.txt` line 4 |
| Subtitle typography | `caption` (12 px / 16 px), weight 400 | `look-and-feel.md` §5 |
| Subtitle colour | `text_muted` | Muted secondary status; not `danger` (the danger signal is already conveyed by the top-bar overlay) |
| Subtitle position | Directly below the network name within the same 36 px row; baseline offset so both lines fit: name baseline at y=14, subtitle baseline at y=28 (within 36 px row with 4 px top/bottom breathing room) | Derived from `look-and-feel.md` §5 line-heights |
| Leading icon | Wi-Fi arcs with 8 px danger overlay (same as §4.1, scaled to row icon size) | Consistent with top-bar treatment |
| Checkmark | Absent (connection is partial; no success indicator) | Semantic accuracy |

### 4.3 Offline app behaviour note

Offline apps receive immediate `EHOSTUNREACH` rather than timeout
(`rows.txt` line 4). This is a behavioural contract, not a visual one; no
additional UI rendering is specified here. Apps that surface their own
offline state should use `caption` `text_muted` per `look-and-feel.md` §5.

---

## 5. Token Summary

All tokens referenced in this spec, with their source:

| Token | Role | Source |
|---|---|---|
| `surface` | Opaque pane background | `look-and-feel.md` §0 |
| `title_bar` | Top bar and window title bar | `look-and-feel.md` §1 |
| `popover` | Popover/menu background | `look-and-feel.md` §2 |
| `border` | 1 px strokes, inactive edges | `look-and-feel.md` §2 |
| `divider` | Active-window bottom edge, separators | `look-and-feel.md` §3 |
| `hover` | Hover fill | `look-and-feel.md` §4 |
| `selected` | Pressed/persistent selection fill | `look-and-feel.md` §4 |
| `accent` | Primary action fill, on-track, active dot | `look-and-feel.md` §4 |
| `accent_fg` | Label on accent fill | `look-and-feel.md` §4 |
| `switch_off` | Off-state switch track | `look-and-feel.md` §2.4 |
| `text_primary` | Primary foreground | `look-and-feel.md` §5 |
| `text_secondary` | Secondary foreground, labels | `look-and-feel.md` §5 |
| `text_muted` | Tertiary/metadata foreground | `look-and-feel.md` §5 |
| `text_action` | Readable action text on opaque panes | `depth-text-glass-rev1.md` §3.1 |
| `text_action_hover` | Action text hover state | `depth-text-glass-rev1.md` §3.3 |
| `danger` | Error/destructive colour | `look-and-feel.md` §2.4 |
| `focus_ring_outer` | Outer focus stroke (#FFFFFF dark) | `focus-ring-and-rulings.md` §2.1 |
| `focus_ring_inner` | Inner focus stroke (#0A1828 dark) | `focus-ring-and-rulings.md` §2.1 |
| `privacy.*` | Identity colours (not used here, cited for contrast methodology) | `shell-micro-visuals.md` §1.2 |

---

## 6. Builder Checklist

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| BL2558 | Captive portal uses shell-hosted minimal webview | §1.1 | No default-browser launch; webview has no profile/extensions |
| BL2558 | Portal window 800 × 600 content, 28 px title bar, xl radius, e4 | §1.2 | Measured in render; title reads "Network Login Required" headline |
| BL2558 | Warning triangle persists after close-without-auth | §1.4 | Triangle visible in top bar; tooltip "Wi-Fi login required"; re-probe at 30 s |
| BL2559 | Enterprise dialog 420 px wide, xl radius, e4, popover glass | §2.1 | Material matches depth-text-glass-rev1 §2.1 |
| BL2559 | EAP dropdown first in tab order; conditional fields swap correctly | §2.3–2.4 | PEAP/TTLS/TLS each show correct field set; 140 ms transition |
| BL2559 | Inline danger error below password, caption size, dialog stays open | §2.6 | Error visible on failed auth; no dialog dismissal |
| BL2559 | CA certificate chooser uses ghost button with text_action label | §2.5 | Matches depth-text-glass-rev1 §3.3 |
| BL2562 | Status-menu switch is 36 × 20 px (not 40 × 22) | §3.1 | Measured in render; reconciled with §Controls |
| BL2562 | In-progress spinner max 2 s, 12 px arc in thumb | §3.3 | Spinner visible during transition; absent at rest |
| BL2562 | Airplane glyph 18 × 18 replaces arcs, currentColor, flat | §3.4 | Glyph matches §5 style; cross-fades on toggle |
| BL2569 | 8 px danger triangle at bottom-right of 22 px Wi-Fi icon | §4.1 | Measured overlay size and position; tooltip correct |
| BL2569 | "Connected, no internet" subtitle in caption text_muted | §4.2 | Subtitle renders in network popover row; no checkmark |
| All | 2-colour focus ring on every keyboard-focusable control | Throughout | Outer + inner visible; radius = element − 1 px min 2 px |
| All | Dark theme (Obsidian Black) as rendered baseline | §0 | Mock uses dark tokens exclusively |