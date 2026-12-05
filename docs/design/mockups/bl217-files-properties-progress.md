# BL217 — Design Mockups: Files Properties Dialog & Compress/Extract Progress

**Author:** ws-astra1
**Tokens:** `design/tokens.json` Obsidian Black (dark theme primary)
**Spec references:** `docs/design/look-and-feel.md`, `docs/design/topbar-review.md` §4

---

## 1. Files Properties Dialog

### 1.1 Container

- **Type:** Modal dialog, centred on parent window
- **Size:** 480 × 560 px logical (960 × 1120 physical at scale 2)
- **Background:** `panel` (#1a1918)
- **Border-radius:** 12 px
- **Shadow:** elevation tier "overlay" — 24 px blur, 4 px y-offset, colour `shadow` (#000000) at 0.5 alpha
- **Padding:** 24 px all sides

### 1.2 Header row

- **Height:** 48 px
- **Icon:** File-type symbolic icon (48 × 48), tinted with `fg` (#f0edea)
- **Title:** File name in Semibold 16 px, `fg_strong` (#fffdfb), single line with ellipsis overflow
- **Subtitle:** MIME type + size summary in Regular 13 px, `mut` (#bab2ad)
- **Close button:** Top-right, 28 × 28 hit target, `x` glyph 18 px, hover fill `hover` (#292725)

### 1.3 Tab bar (below header)

- **Tabs:** General | Permissions | Open With
- **Active tab:** Bottom border 2 px `accent` (#f05a38), text `fg_strong`
- **Inactive tabs:** Text `mut`, no border, hover text `fg`
- **Tab height:** 36 px, inter-tab gap 0, full-width distribution
- **Separator:** 1 px `line` (#34312f) below tab bar

### 1.4 General tab content

| Row | Label (left, `mut` 13 px) | Value (right, `fg` 13 px) | Notes |
|-----|--------------------------|---------------------------|-------|
| Name | editable entry | `raised` bg, `line` border, focus ring `accent` | Single-line, select-all on click |
| Type | read-only | e.g. "PNG image" | Symbolic icon 16 px inline left |
| Size | read-only | "4.2 MB (4,412,832 bytes)" | Recursive for folders |
| Location | read-only, clickable | "/home/robin/Pictures" | Hover underline `accent` |
| Created | read-only | "2026-11-20 14:32" | Locale-formatted |
| Modified | read-only | "2026-11-24 09:17" | Bold if differs from created |
| Accessed | read-only | "2026-11-24 16:45" | |

- **Row spacing:** 12 px vertical between baselines
- **Label column width:** 100 px fixed
- **Value column:** fills remaining width

### 1.5 Permissions tab content

- **Owner / Group / Other** columns, each with Read / Write / Execute checkboxes
- **Checkbox style:** 18 × 18 box, `line` border, checked state fills `accent`, checkmark `accent_fg` (#1a0a06)
- **Numeric mode display:** Right-aligned octal (e.g. "0644") in monospace 13 px, `mut`
- **Apply to enclosed files** checkbox at bottom (folders only)
- **Change Owner** dropdown: `raised` bg, `line` border, expands overlay menu

### 1.6 Open With tab content

- **List of recommended apps:** Icon 24 px + Name 14 px `fg` + "Default" badge (`accent` pill, 10 px height)
- **Selected row:** `hover` background
- **Set as Default** button: Filled `accent`, text `accent_fg`, 32 px height, full-width minus padding
- **Choose Another App…** button: Outline style, `line` border, text `fg`, same dimensions

### 1.7 Footer actions

- **Copy Path** button: Outline, left-aligned
- **Close** button: Filled `raised`, text `fg`, right-aligned
- **Button spacing:** 12 px horizontal gap
- **Footer top separator:** 1 px `line`, 16 px above buttons

---

## 2. Compress Progress Dialog

### 2.1 Container

- **Type:** Transient floating dialog (not modal — user can continue browsing)
- **Size:** 400 × 160 px logical
- **Background:** `panel` (#1a1918)
- **Border-radius:** 12 px
- **Shadow:** elevation "raised" — 12 px blur, 2 px y-offset
- **Padding:** 20 px

### 2.2 Content layout

```
┌─────────────────────────────────────┐
│ 📦 Compressing…                     │  ← Title: Semibold 14px, fg_strong
│                                     │
│ archive.tar.gz                      │  ← Filename: Regular 13px, fg
│ ████████████████░░░░░░  68%         │  ← Progress bar + percentage
│ 12.4 MB / 18.2 MB · ~4s remaining   │  ← Detail line: 12px, mut
│                                     │
│                          [Cancel]   │  ← Button: outline, 28px height
└─────────────────────────────────────┘
```

### 2.3 Progress bar spec

- **Height:** 8 px
- **Track:** `line` (#34312f), border-radius 4 px
- **Fill:** `accent` (#f05a38), border-radius 4 px, animated left-to-right
- **Indeterminate mode:** Pulsing gradient stripe animation when total size unknown
- **Percentage text:** Right-aligned, monospace 13 px, `fg`

### 2.4 Cancel button

- **Style:** Outline, `line` border, text `fg`, hover fill `hover`
- **Dimensions:** 80 × 28 px
- **Behaviour:** Sends SIGINT to compress process; dialog shows "Cancelling…" state for up to 2 s before closing

---

## 3. Extract Progress Dialog

### 3.1 Container

- Identical to compress dialog (§2.1) but title reads "Extracting…" with folder-open icon

### 3.2 Content layout

```
┌─────────────────────────────────────┐
│ 📂 Extracting…                      │
│                                     │
│ photos_2026.zip → ~/Downloads/      │  ← Source → Destination
│ ██████████████████████  92%         │
│ 847 / 921 files · ~1s remaining     │  ← File count instead of bytes
│                                     │
│                  [Open Folder] [×]  │
└─────────────────────────────────────┘
```

### 3.3 Completion state

- Progress bar fills to 100%, turns `ok` (#86c262)
- Title changes to "Extraction complete" with checkmark icon
- Buttons change to: **Open Folder** (filled `accent`) and **Close** (outline)
- Auto-dismiss after 5 s if user takes no action (configurable)

### 3.4 Error state

- Progress bar turns `danger` (#f0607a)
- Title: "Extraction failed"
- Detail line replaced with error message in `danger` colour
- Buttons: **Retry** (filled `accent`) and **Close** (outline)
- No auto-dismiss

---

## 4. Design token mapping summary

| Element | Token | Dark value | Light value |
|---------|-------|------------|-------------|
| Dialog background | `panel` | #1a1918 | #f6f4f2 |
| Input field background | `raised` | #232120 | #fdfcfb |
| Primary text | `fg_strong` | #fffdfb | #100e0d |
| Secondary text | `fg` | #f0edea | #211e1d |
| Labels / muted | `mut` | #bab2ad | #5a5552 |
| Borders / separators | `line` | #34312f | #d6d2ce |
| Accent / progress fill | `accent` | #f05a38 | #c4381f |
| Accent text on filled buttons | `accent_fg` | #1a0a06 | #ffffff |
| Hover highlight | `hover` | #292725 | #e4e1de |
| Success indicator | `ok` | #86c262 | #3b7a2a |
| Error indicator | `danger` | #f0607a | #b3203f |
| Drop shadow | `shadow` | #000000 | #2e2623 |

## 5. Accessibility notes

- All interactive elements have ≥ 28 × 28 px hit targets
- Focus ring: 2 px inset `accent` on keyboard focus (§4 of look-and-feel)
- Colour contrast: all text/background pairs meet WCAG AA (≥ 4.5:1 for normal text)
- Progress bar has aria-valuenow/min/max attributes; screen readers announce percentage changes at 10% intervals
- Dialog traps focus while open; Escape closes non-modal dialogs

## 6. Implementation notes for sk-files

- Properties dialog opens via context menu "Properties" or Alt+Enter shortcut
- Dialog is async: metadata fetched via GIO FileInfo, permissions via GFileAttribute
- Compress/extract uses libarchive via FFI; progress callback drives the bar
- Dialog position: centred on parent Files window, or screen-centre if orphaned
- Multiple simultaneous operations stack vertically with 8 px gap, newest on top