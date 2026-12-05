# Sankasi OS — Crash Dialog & Diagnostics Queue Spec

Owner-approved visual spec for the application crash dialog, report preview
panel, opt-in upload consent, and the Settings > Privacy > Diagnostics queue
list. Resolves the conflict between rows.txt BL2835 (480×320, three buttons),
BL3295 (360×200, two buttons) and permission-prompts.md §1.1 (400 px shared
popover). All values are **exact logical px at 1×**; the compositor scales
uniformly. Colours are theme token names from `sankasi-themes.json` (Obsidian
Black dark, Sankasi Silver light). Code must match these values exactly.

---

## 0. Ruling on the size and button conflict

**The crash dialog uses the shared first-use popover container from
permission-prompts.md §1.1: width 400 px, min-height 240 px (expands for
preview panel), material.popover glass, xl radius, e4 elevation.**

Rationale:

- BL3295's 360×200 is too narrow for the body text, checkbox + privacy link,
  and three-button row without truncation or sub-80 px button widths.
- BL2835's 480×320 exceeds the shared popover width and introduces a second
  dialog size that breaks the trusted-surface consistency established by
  permission-prompts.md §1.1.
- The 400 px shared popover already accommodates the permission dialog's
  densest variant (screen capture with window picker at ~516 px height). The
  crash dialog's content stack fits within this envelope.

**Button set: Don't Send (secondary), Preview Report (secondary), Send Report
(accent-filled).** Three buttons are required because BL3297 mandates explicit
per-report opt-in ("checkbox unchecked by default") and BL3296 requires a
reviewable preview before sending. A single "Report" button (BL3295) cannot
satisfy both without either auto-uploading (violates BL3297) or hiding the
preview behind a secondary action that users won't discover. The three-button
row from BL2835 is retained, reflowed into the 400 px container.

BL3295's "Close" is renamed to "Don't Send" for clarity: "Close" is ambiguous
between dismissing the dialog and discarding the report. "Don't Send" matches
the opt-in semantics of BL3297.

---

## 1. Container

| Property | Value | Source |
|---|---|---|
| Width | 400 px | permission-prompts.md §1.1 |
| Min height | 240 px (closed); expands to 520 px with preview panel open | permission-prompts.md §1.1; derived from §3 below |
| Material | `material.popover` | depth-text-glass-rev1.md §2.1 |
| Blur | 18 px | depth-text-glass-rev1.md §2.1 |
| Saturation | 0.95 | depth-text-glass-rev1.md §2.1 |
| Tint α dark / light | 0.68 / 0.74 | depth-text-glass-rev1.md §2.1 |
| Noise α dark / light | 0.014 / 0.012 luminance-only | depth-text-glass-rev1.md §1.1 |
| Radius | `xl` = 20 px, squircle smoothing 0.6 | look-and-feel.md §7 |
| Elevation | e4 | look-and-feel.md §8 |
| Border | 1 px `border` stroke | look-and-feel.md §2 |
| Perimeter ring | edge alpha 0.12 dark / 0.16 light; inner catch-light omitted per coordinator note A4 | look-and-feel.md §2; permission-prompts.md coordinator notes |
| Padding | 24 px horizontal, 20 px vertical | space.6 + space.5, look-and-feel.md §6 |
| Entry motion | scale 0.96 → 1.0 over `slow` (360 ms) standard ease + opacity 0 → 1 | look-and-feel.md §9 |
| Exit motion | reverse at `instant` (80 ms) | look-and-feel.md §9 |
| Reduced motion | instant placement, no scale | look-and-feel.md §9 |
| Focus trap | Yes; Tab cycles within dialog controls; Escape dismisses | look-and-feel.md §11 |
| Background crash | Dialog does not steal focus if crash occurred in a background app; appears when user next focuses the crashed app or its launcher entry | rows.txt BL2835 |
| Auto-close | If the crashed app restarts before the user acts, the dialog dismisses at `instant` (80 ms) | rows.txt BL3295 |

---

## 2. Layout (top to bottom, closed state)

| Element | Size / type | Spacing below | Token / style | Source |
|---|---|---|---|---|
| App icon | 32 × 32 px | 12 px (`space.3`) | App-supplied icon, radius `sm` (6 px) | rows.txt BL2835; look-and-feel.md §7 |
| Title | `title3` 18/24 w650 | 8 px (`space.2`) | `text_primary`; text: "{AppName} stopped unexpectedly" | look-and-feel.md §5; rows.txt BL2835 |
| Body | `body` 13/18 w400 | 16 px (`space.4`) | `text_secondary`; text: "A crash report has been prepared. You can review it before sending." | look-and-feel.md §5; rows.txt BL2835 |
| Opt-in checkbox + privacy link | 16 × 16 box + label + inline link | 20 px (`space.5`) | See §4 | rows.txt BL3297 |
| Button row | Don't Send + Preview Report + Send Report, right-aligned | — | 8 px gap (`space.2`) between buttons | look-and-feel.md §6 |

Content width after padding: 400 − 2×24 = 352 px.

### 2.1 Dark and light appearance

Both themes use identical geometry. Glass parameters differ per
depth-text-glass-rev1.md §2.1. Text tokens resolve per theme:

- Dark: `text_primary` #F1F3F4, `text_secondary` #A8ACB2, `text_action` #5A9FD4,
  `accent` #3569BD, `accent_fg` #FFFFFF.
- Light: `text_primary` #1A1D23, `text_secondary` #5F6368, `text_action` #1B6AAF,
  `accent` #3569BD, `accent_fg` #FFFFFF.

Body text contrast ≥ 4.5:1 on the glass surface in both themes
(look-and-feel.md §11).

---

## 3. Buttons

| Button | Role | Fill | Label | Radius | Height | Min width |
|---|---|---|---|---|---|---|
| Don't Send | Secondary | Transparent | `text_action` | `md` (10 px) | 32 px | 80 px |
| Preview Report | Secondary | Transparent | `text_action` | `md` (10 px) | 32 px | 80 px |
| Send Report | Primary | `accent` | `accent_fg` | `md` (10 px) | 32 px | 80 px |

Order (left to right): Don't Send, Preview Report, Send Report. The primary
action (Send Report) is rightmost per platform convention. Send Report is
disabled until the opt-in checkbox (§4) is checked; disabled state uses 40 %
opacity with no hover/focus ring (look-and-feel.md §4).

Hover/pressed/focus states per look-and-feel.md §4. Keyboard focus uses the
2-colour ring (focus-ring-and-rulings.md §2): 1 px `focus_ring_outer` + 1 px
`focus_ring_inner`, inset, radius = element radius − 1 px (min 2 px).

Escape key dismisses the dialog (equivalent to Don't Send) at `instant`
(80 ms). Enter activates the focused button.

---

## 4. Opt-in checkbox and privacy link

| Property | Value | Source |
|---|---|---|
| Checkbox size | 16 × 16 px | permission-prompts.md §1.2 |
| Checkbox radius | `xs` (4 px) | look-and-feel.md §7 |
| Checkbox border | 1 px `border` | look-and-feel.md §2 |
| Checkbox fill (checked) | `accent` | look-and-feel.md §4 |
| Checkbox checkmark | 10 × 10 px glyph, `accent_fg` | Derived |
| Default state | Unchecked | rows.txt BL3297 |
| Label | "Send to Sankasi team" | rows.txt BL3297 |
| Label style | `body` 13/18 `text_secondary` | look-and-feel.md §5 |
| Label spacing | 8 px right of checkbox box (`space.2`) | look-and-feel.md §6 |
| Privacy link | "Privacy policy" inline after label, separated by middot (·) | rows.txt BL3297 |
| Privacy link style | `text_action` with optional hover underline | depth-text-glass-rev1.md §3.3 |
| Privacy link action | Opens system browser to the Sankasi privacy policy URL | rows.txt BL3297 |
| Consent scope | Per-report only; state is not persisted globally | rows.txt BL3297 |
| State change motion | `instant` (80 ms) | look-and-feel.md §9; rows.txt BL3297 |
| Focus ring | 2-colour ring per focus-ring-and-rulings.md §2 | — |

Layout: checkbox and label+link are a single horizontal group, left-aligned
within the content area. The privacy link opens externally and does not close
or dismiss the dialog.

---

## 5. Report preview panel

The preview panel slides in below the button row when Preview Report is
clicked. It replaces the button row's bottom spacing with its own content
and pushes the dialog height up to 520 px max.

### 5.1 Panel container

| Property | Value | Source |
|---|---|---|
| Width | 352 px (content width) | Derived from §2 |
| Max height | 280 px | Accommodates ~14 lines of mono text + header + toggle |
| Background | `surface` token (opaque pane inside the glass dialog) | look-and-feel.md §8 |
| Radius | `md` (10 px) | look-and-feel.md §7 |
| Border | 1 px `border` | look-and-feel.md §2 |
| Top margin | 16 px below button row (`space.4`) | look-and-feel.md §6 |
| Internal padding | 12 px all sides (`card_pad`) | look-and-feel.md §6 |
| Entry motion | Slide down + fade in over `base` (220 ms) standard ease | look-and-feel.md §9; rows.txt BL3296 |
| Exit motion | Reverse at `instant` (80 ms) | look-and-feel.md §9 |
| Scrollbar | Vertical only, 6 px wide, `sm` radius thumb, `border` track | look-and-feel.md §7 |

### 5.2 Panel header

| Element | Style | Notes |
|---|---|---|
| Title | `caption` 12/16 w600 `text_primary` | Text: "Crash report preview" |
| Line cap notice | `caption` 12/16 `text_muted` | Text: "Showing first 500 lines" — visible only when report exceeds 500 lines | rows.txt BL3296 |
| Show redacted toggle | Text button, `text_action` | Right-aligned in header row; see §5.4 |

Header row height: 20 px. 8 px gap below header to code block.

### 5.3 Code block

| Property | Value | Source |
|---|---|---|
| Font | `mono` 12/18 (Inter 12 px until mono face ships) | look-and-feel.md §5; permission-prompts.md coordinator notes |
| Colour | `text_primary` | look-and-feel.md §5 |
| Redacted spans | `[REDACTED]` in `warning` token colour | rows.txt BL3296 |
| Max lines | 500; truncated with "… (N more lines)" footer | rows.txt BL3296 |
| Scrollable | Yes, within 280 px max panel height | rows.txt BL3296 |
| Selection | Text-selectable; Ctrl+C copies selected lines | Standard behaviour |
| Content | Stack trace, system info, app version; paths and env vars redacted | rows.txt BL3296, BL3298 |

### 5.4 Show redacted content toggle

| Property | Value | Source |
|---|---|---|
| Label (hidden state) | "Show redacted content" | rows.txt BL3296 |
| Label (shown state) | "Hide sensitive content" | Symmetric pair |
| Style | `text_action`, no underline at rest | depth-text-glass-rev1.md §3.3 |
| Warning banner | Appears below toggle when shown: amber `warning` bg at 12 % opacity, `body` 13/18 `text_primary`, text "Sensitive information is now visible. Do not share screenshots of this view." | rows.txt BL3296 |
| Warning banner height | 32 px (one line + padding) | Derived |
| Warning entry motion | Fade in at `instant` (80 ms) | look-and-feel.md §9 |
| Toggle motion | `instant` (80 ms) | look-and-feel.md §9 |
| Default | Hidden (redacted) | Security-conservative default |
| Persistence | Session-only; resets when dialog closes | Security rule |

When the warning banner is visible, the panel height expands by 32 px + 8 px
gap (40 px total). The dialog max height of 520 px accommodates this.

---

## 6. Settings > Privacy > Diagnostics queue

Accessible at Settings > Privacy > Diagnostics. Shows queued crash reports
stored in `/var/lib/sankasi/crash-queue` (rows.txt BL3299).

### 6.1 Section layout

| Property | Value | Source |
|---|---|---|
| Section header | "Diagnostics" `title3` 18/24 w650 `text_primary` | look-and-feel.md §5 |
| Header-to-list gap | 12 px (`space.3`) | permission-prompts.md §7.1 |
| List container | Standard Settings pane list, full content width | Settings frame |
| Empty state | `body` 13/18 `text_muted`, centred: "No crash reports queued" | Design decision |
| Max visible rows | 20 (matches queue cap) | rows.txt BL3299 |

### 6.2 Queue row

| Element | Size / Style | Notes |
|---|---|---|
| App icon | 32 × 32 px, radius `sm` (6 px) | Leading; from the crashed app |
| App name + timestamp | `body` 13/18 `text_primary` + `caption` 12/16 `text_secondary` on next line | e.g. "Files · 2026-11-30 14:32" |
| Status badge | `caption` 12/16 in status colour, pill bg at 12 % opacity | See §6.3 |
| Retry button | Ghost button, `text_action`, 28 × 28 hit target | Visible only for failed/paused rows; icon: refresh glyph |
| Delete button | Ghost button, `danger`, 28 × 28 hit target | Icon: trash glyph; always visible |
| Row height | 48 px | permission-prompts.md §7.2 |
| Separator | 1 px `divider` between rows | Full width minus icon inset |
| Trailing gap | 8 px between retry and delete | `space.2` |

Row hover: `hover` fill behind entire row, radius `md`. Row focus: 2-colour
ring inset on the row boundary (focus-ring-and-rulings.md §2).

### 6.3 Status values

| Status | Badge text | Badge colour | Retry visible? | Notes |
|---|---|---|---|---|
| Queued | "Queued" | `text_secondary` at 12 % bg | No | Waiting for network |
| Uploading | "Uploading…" | `accent` at 12 % bg | No | Spinner glyph prefix |
| Sent | "Sent" | `success` at 12 % bg | No | Removed after 24 h |
| Failed | "Failed" | `danger` at 12 % bg | Yes | Backoff exhausted or TLS error |
| Paused | "Paused" | `warning` at 12 % bg | Yes | User-paused or metered network |

Badge pill: height 20 px, horizontal padding 8 px, radius `pill` (999 px).

### 6.4 Actions

| Action | Trigger | Behaviour | Motion |
|---|---|---|---|
| Retry | Click retry button or Enter on focused row | Re-enqueues report with immediate attempt; backoff resets | `instant` (80 ms) state update |
| Delete | Click delete button | Removes report from queue immediately; no confirmation (undo toast for 5 s) | `instant` (80 ms) row removal |
| Pause/resume | Context menu or long-press on status badge | Toggles paused state | `instant` (80 ms) |

List updates use `instant` (80 ms) transitions per rows.txt BL3299.

---

## 7. Motion summary

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Dialog enter | 360 ms (`slow`) | standard cubic-bezier(0.2, 0.8, 0.2, 1) | look-and-feel.md §9 |
| Dialog exit / dismiss | 80 ms (`instant`) | standard | look-and-feel.md §9 |
| Preview panel slide-in | 220 ms (`base`) | standard | look-and-feel.md §9; rows.txt BL3296 |
| Preview panel slide-out | 80 ms (`instant`) | standard | look-and-feel.md §9 |
| Warning banner fade-in | 80 ms (`instant`) | standard | look-and-feel.md §9 |
| Checkbox state change | 80 ms (`instant`) | crisp | look-and-feel.md §9; rows.txt BL3297 |
| Button hover fill | 140 ms (`fast`) | standard | look-and-feel.md §4 |
| Button press feedback | 80 ms (`instant`) | crisp | look-and-feel.md §4 |
| Focus ring appearance | Instant | — | look-and-feel.md §4 |
| Queue row add/remove | 80 ms (`instant`) | standard | look-and-feel.md §9; rows.txt BL3299 |
| Reduced motion | All durations → 0 ms | — | look-and-feel.md §9 |

**No spring animations.** All motion uses the four duration tokens from
look-and-feel.md §9 only. Springs are reserved for future app-level
interactions (look-and-feel.md §9 preamble).

---

## 8. Accessibility

- Body text ≥ 4.5:1 contrast on glass in both themes (look-and-feel.md §11).
- Status never conveyed by colour alone: status badges carry text labels;
  redacted content uses `[REDACTED]` text plus colour; warning banner uses
  text emphasis.
- All interactive elements reachable by keyboard; focus order: checkbox →
  privacy link → Don't Send → Preview Report → Send Report → (if open)
  show-redacted toggle → code block (scrollable) → queue rows.
- Focus ring: 2-colour (focus-ring-and-rulings.md §2), ≥ 3:1 against all
  adjacent surfaces.
- Large-text scales (1.0–2.0) reflow all layouts; nothing clips
  (look-and-feel.md §11).
- Indic scripts: line-height multiplied by script factor, min 13 px, no
  letter-spacing (look-and-feel.md §11).
- Screen reader: dialog role="alertdialog", aria-labelledby=title,
  aria-describedby=body; preview panel role="region" with live region for
  redaction toggle state changes.

---

## 9. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| dialog/container | 400 × 240 min, material.popover, xl radius, e4 | §1 | Matches exact values |
| dialog/container | Glass params: blur 18, sat 0.95, tint 0.68/0.74, noise 0.014/0.012 | §1 | depth-text-glass-rev1 §2.1/§1.1 |
| dialog/layout | 32 px icon, title3, body, checkbox, 3-button row | §2 | Correct spacing and tokens |
| dialog/buttons | Don't Send + Preview Report secondary, Send Report accent-filled | §3 | Send Report disabled until checkbox checked |
| dialog/opt-in | Checkbox unchecked default, "Send to Sankasi team" + privacy link | §4 | Per-report consent only |
| preview/panel | Slide-in 220 ms, mono 12 px, 500-line cap, scrollable | §5 | base duration; Inter fallback |
| preview/redact | [REDACTED] in warning colour; toggle + warning banner | §5.4 | Banner visible when shown |
| queue/list | Settings > Privacy > Diagnostics, 48 px rows, status badges | §6 | Matches permission-prompts §7 pattern |
| queue/actions | Retry (failed/paused only), Delete (always), undo toast | §6.4 | Instant transitions |
| motion | All durations match §7 table; no springs | §7 | Reduced motion = 0 ms |
| a11y | Contrast ≥ 4.5:1 body, ≥ 3:1 focus ring | §8 | Both themes |
| a11y | Focus order matches §8; alertdialog role | §8 | Keyboard-navigable |

---

## 10. Superseded backlog rows

| Row | Previous claim | Resolution |
|---|---|---|
| BL2835 | 480×320 px dialog | Width reduced to 400 px; height is dynamic (240 min, 520 max with preview). Button set retained. |
| BL3295 | 360×200 px, Report + Close buttons | Replaced by 400 px shared popover with three-button set. "Close" renamed to "Don't Send". |
| BL3296 | Preview panel UI not built | Specified in §5 above. |
| BL3297 | Checkbox and privacy link not built | Specified in §4 above. |
| BL3299 | Queue list in Settings not built | Specified in §6 above. |