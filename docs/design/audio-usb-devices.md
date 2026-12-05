# BL2574 & BL2575 — Visual Spec (Dark Theme)

All values are exact logical px at scale 1. Colours are token references from
`sankasi-themes.json` (Obsidian Black dark). Never use literal hex in UI code.

---

## BL2575 — Volume Popover Output-Device Row

### Container

The output chooser lives inside the existing volume popover (`look-and-feel.md` §2.4).
Popover container: radius `md` = 10 px, elevation e2 (`surface.popover`), background
`popover` token, 1 px `border` stroke, no drop-shadow glow (`look-and-feel.md` §2).
Glass: blur 18 px, saturation 0.95, tint α 0.68 dark, luminance-only noise α 0.014
(`depth-text-glass-rev1.md` §2.1, §1.1). Perimeter ring: edge alpha 0.12 dark,
inner catch-light 0.035 dark (`look-and-feel.md` §2).

### Row geometry

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | `look-and-feel.md` §2.4 ("Lists … same row spec as app menu"); §2.3 app-menu row = 32 px height, but status-menu lists use toggle-row height 36 px per §2.4 first bullet |
| Row horizontal padding | 12 px left, 12 px right | `look-and-feel.md` §2.3 (app menu: "12 px left padding") |
| Row vertical padding | 0 px (height is fixed at 36 px) | Derived from row height |
| Row corner radius | `md` = 10 px | `look-and-feel.md` §7; capped at outer − inset when adjacent to popover curve |
| Hover fill | `hover` token, radius `md` | `look-and-feel.md` §4 table |
| Selected fill | Opaque `selected` surface + narrow accent marker | `look-and-feel.md` §4 table ("Persistent selection") |
| Keyboard focus ring | 2 px total: 1 px `focus_ring_outer` (#FFFFFF) + 1 px `focus_ring_inner` (#0A1828), inset, radius = element radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–§2.2 |
| Row gap (between rows) | 0 px (rows are flush; separated by content) | Standard list pattern per §2.3–§2.4 |

### Row content layout (left → right)

```
[Icon 18×18] [8px] [Device name] [auto] [Latency] [8px] [Sample rate] [8px] [Checkmark 18×18]
```

| Slot | Size | Type role | Token | Notes |
|---|---|---|---|---|
| Device icon | 18 × 18 px | — | `text_primary` | Speaker/headphone/BT/HDMI glyph; `currentColor` |
| Icon-to-name gap | 8 px | — | — | `space.2` (`look-and-feel.md` §6) |
| Device name | Auto-width, truncates with ellipsis | `body` 13 px / 18 px, weight 400 | `text_primary` | Single line |
| Spacer | Flex auto | — | — | Pushes metadata right |
| Latency | Auto-width | `caption` 12 px / 16 px, weight 400, tabular-nums | `text_muted` | Format: `<N> ms` |
| Latency-to-rate gap | 8 px | — | — | `space.2` |
| Sample rate | Auto-width | `caption` 12 px / 16 px, weight 400, tabular-nums | `text_muted` | Format: `<NN.N> kHz` |
| Rate-to-check gap | 8 px | — | — | `space.2` |
| Checkmark | 18 × 18 px | — | `accent` | Only on the active/selected device; absent otherwise |

### Device-type rendering

| Device type | Icon | Name example | Latency shown | Sample rate shown | Checkmark |
|---|---|---|---|---|---|
| Built-in speakers | `speaker` glyph (18 × 18) | "Built-in Speakers" | Yes, e.g. "12 ms" | Yes, e.g. "48.0 kHz" | When selected |
| Bluetooth headset | `bluetooth` glyph (18 × 18) | "WH-1000XM5" | Yes, e.g. "186 ms" | Yes, e.g. "44.1 kHz" | When selected |
| HDMI display audio | `display` glyph (18 × 18) | "LG HDR 4K" | Yes, e.g. "8 ms" | Yes, e.g. "48.0 kHz" | When selected |
| USB DAC | `headphone` glyph (18 × 18) | "AudioQuest DragonFly" | Yes, e.g. "4 ms" | Yes, e.g. "96.0 kHz" | When selected |

All devices show latency and sample rate. No device type hides metadata.
The checkmark uses `accent` token (`look-and-feel.md` §2.4: "Active device has
`accent` checkmark"). Selection is persistent until changed; the row retains
opaque `selected` surface with narrow accent marker per `look-and-feel.md` §4.

### Interaction

- Click selects device; audio routes within 200 ms with audible click confirmation
  at new device (`rows.txt` BL2575).
- Scroll wheel on the volume slider adjusts level without opening the popover
  (`look-and-feel.md` §1.3).
- Hotplugging USB audio auto-selects it and shows transient toast
  "Audio output changed to [Device Name]" (`rows.txt` BL2575). Toast uses
  notification material (`material.notification`, `depth-text-glass-rev1.md` §2.1).

---

## BL2574 — USB Notification States

### Notification container (shared across all states)

| Property | Value | Source |
|---|---|---|
| Width | 320 px | Standard notification width (notification panel e3 overlay, `look-and-feel.md` §1.3) |
| Min height | 64 px (mounted); 72 px (writing); 56 px (safe) | Content-dependent |
| Radius | `lg` = 14 px | `look-and-feel.md` §7 (notification) |
| Elevation | e3 | `look-and-feel.md` §8 (notifications) |
| Material | `material.notification`: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1, §1.1 |
| Border | 1 px `border` stroke | `look-and-feel.md` §2 (popover/notification shared) |
| Padding | 16 px horizontal, 12 px vertical | `space.4` horizontal, `card_pad` vertical (`look-and-feel.md` §6) |
| Position | Top-right of screen, 8 px below top bar, 8 px from right edge | Standard notification placement |
| Enter motion | `fast` (140 ms) standard ease, translateY −4 → 0 + opacity 0 → 1 | `look-and-feel.md` §2 |
| Exit motion | `instant` (80 ms) reverse | `look-and-feel.md` §2 |

### State 1: Mounted (initial)

```
┌──────────────────────────────────────┐
│ 🔌  USB Drive Mounted                │ ← headline 13/20 w600 text_primary
│     /run/media/user/SANDISK          │ ← caption 12/16 text_muted, mono for path
│                                      │
│              [ Open ]  [ Eject ]     │ ← action buttons
└──────────────────────────────────────┘
```

| Element | Role | Size | Token | Source |
|---|---|---|---|---|
| Leading icon | USB plug glyph | 18 × 18 px | `text_primary` | `shell-micro-visuals.md` §5 convention (16–18 px glyphs, `currentColor`) |
| Title | "USB Drive Mounted" | `headline` 13 px / 20 px, weight 600 | `text_primary` | `look-and-feel.md` §5 |
| Subtitle / path | Mount point | `mono` 12 px / 18 px | `text_muted` | `look-and-feel.md` §5 (mono for paths); `text_muted` for secondary |
| Action button "Open" | Ghost button | Height 28 px, min-width 64 px, radius `sm` = 6 px | Border: `border`; Label: `text_action` (#5A9FD4) | `depth-text-glass-rev1.md` §3.1, §3.4 |
| Action button "Eject" | Ghost button | Same as Open | Same | Same |
| Button gap | Between Open and Eject | 8 px | `space.2` | `look-and-feel.md` §6 |
| Button alignment | Right-aligned in notification | — | — | Standard action placement |

Action buttons use `text_action` not `accent` because they are ghost/outlined
buttons on an opaque/glass surface (`depth-text-glass-rev1.md` §3.4:
"Ghost/outlined buttons on opaque surfaces: border uses `border` token, label
uses `text_action`"). Hover: `text_action_hover` (#7AB8E8 dark,
`depth-text-glass-rev1.md` §3.3).

### State 2: Writing… do not remove (in-progress eject)

Triggered when user clicks Eject while writes are pending. Replaces mounted
notification content in-place (no dismiss/re-create).

```
┌──────────────────────────────────────┐
│ ⏳  Writing… do not remove           │ ← headline 13/20 w600 text_primary
│     ████████░░░░  62%               │ ← progress bar + percentage
│                                      │
│              [ Eject ] (disabled)    │ ← single disabled action
└──────────────────────────────────────┘
```

| Element | Role | Size | Token | Source |
|---|---|---|---|---|
| Leading indicator | Spinner (indeterminate) OR progress bar (determinate) | See below | — | — |
| **Indeterminate spinner** | Circular arc spinner | 18 × 18 px | Stroke: `accent`, 2 px width, 270° arc | `accent` for progress indicators (`depth-text-glass-rev1.md` §3.2); rotation animation 1000 ms linear infinite |
| **Determinate progress bar** | Horizontal pill track | 200 × 6 px | Track unfilled: `border`; Fill: `accent`; Pill radius | `shell-micro-visuals.md` §2.4 (OSD progress bar: "120 × 6 px, pill track, `border` unfilled, `accent` filled"); widened to 200 px for notification context |
| Percentage label | Tabular-nums | `caption` 12 px / 16 px, tabular-nums | `text_primary` | `look-and-feel.md` §5 (tabular-nums for counters); positioned right of bar with 8 px gap |
| Title | "Writing… do not remove" | `headline` 13 px / 20 px, weight 600 | `text_primary` | `look-and-feel.md` §5 |
| Eject button (disabled) | Ghost button, disabled state | Same size as mounted state | 40 % opacity, no hover/focus ring, pointer-events none | `look-and-feel.md` §4 ("Disabled: 40 % opacity, no hover/focus ring, pointer-events none") |
| Open button | Hidden | — | — | Not available during write |

**Spinner vs progress bar:** If the filesystem reports byte-level progress,
show the determinate progress bar with percentage. If only a busy signal is
available, show the indeterminate spinner. Both use `accent` for the active
element (`depth-text-glass-rev1.md` §3.2: "`accent` … valid for … progress
indicators").

The title uses `text_primary` (not `danger` or `accent`) because it is an
informational status, not an error. The warning semantics come from the body
text content ("do not remove"), not colour coding, per the "never convey state
by colour alone" rule (`look-and-feel.md` §11).

### State 3: Safe to Remove

Shown for 3 seconds after writes complete and unmount succeeds (`rows.txt`
BL2574). Dismisses automatically after dwell.

```
┌──────────────────────────────────────┐
│ ✅  Safe to Remove                   │ ← headline 13/20 w600 text_primary
│     You can unplug the USB drive.    │ ← body 13/18 text_secondary
└──────────────────────────────────────┘
```

| Element | Role | Size | Token | Source |
|---|---|---|---|---|
| Leading icon | Checkmark-circle glyph | 18 × 18 px | `accent` | Success/completion uses `accent` (`depth-text-glass-rev1.md` §3.2) |
| Title | "Safe to Remove" | `headline` 13 px / 20 px, weight 600 | `text_primary` | `look-and-feel.md` §5 |
| Body | "You can unplug the USB drive." | `body` 13 px / 18 px, weight 400 | `text_secondary` | `look-and-feel.md` §5 |
| Actions | None | — | — | Auto-dismiss; no user action needed |
| Dwell time | 3000 ms then auto-exit | — | `rows.txt` BL2574 | Exit uses `instant` (80 ms) opacity out per `look-and-feel.md` §2 |

No action buttons in this state. The notification is purely informational and
self-dismissing. The 3-second dwell is specified in `rows.txt` BL2574.

### State transitions

```
[Mounted] ──click Eject──▶ [Writing…] ──writes complete──▶ [Safe to Remove] ──3 s──▶ dismissed
     │                                                       
     └──click Open──▶ file manager opens (notification stays in Mounted state)
```

- Mounted → Writing: instant content swap, no dismiss/re-enter animation.
- Writing → Safe: instant content swap.
- Safe → dismissed: `instant` (80 ms) opacity out (`look-and-feel.md` §2).

### Accessibility

- All states carry a text label; no state is conveyed by colour alone
  (`look-and-feel.md` §11).
- Disabled Eject button during write has 40 % opacity and no interactive
  affordance (`look-and-feel.md` §4).
- Progress bar has associated percentage text for screen readers.
- Focus ring on action buttons uses 2-colour ring per `focus-ring-and-rulings.md` §2.