# Sankasi OS — Windows VM Integration Spec (Design)

**Date:** 2026-12-11
**Design request:** "I want a Windows VM like HarmonyOS, design the interface like Parallels."
**Design references:** `owner-reference/liquid-glass.md`, `card-glass.md`, `depth-text-glass.md`
**Status:** Draft for review. No code. Design only.

This spec defines every screen, material, size, spacing, colour, icon style, state, motion and ASCII mockup for the Windows virtual-machine integration in Sankasi OS. It covers five surfaces: Control Center VM list, Create Wizard, Per-VM Settings, VM Console Window, and Coherence Mode. All values are exact at scale factor 1; the compositor scales uniformly. Colours use theme token names unless a literal hex is given. Flat icons only — no gloss, no glare, no specular on icons per owner rule. Glass surfaces follow liquid-glass rim-light and translucency rules; card surfaces follow card-glass frosted parameters.

---

## 0. Design Principles

1. **Windows apps are Sankasi citizens.** In Coherence mode, a Windows app window is indistinguishable from a native Sankasi app window in chrome, launcher entry, dock tile and Alt+Tab switcher. The user should not need to know which OS an app belongs to.
2. **Glass is structural, not decorative.** Every glass surface serves a readability or grouping function. Clear gutters separate cards. Frosted cards provide contrast substrate for text. Chrome frames content. No glass exists without purpose.
3. **Flat icons, liquid glass.** Icons are always flat vector glyphs. Glass surfaces carry the rim highlight, blur, saturation and tint. These two rules never conflict because they apply to different layers.
4. **Parallels-style management, Sankasi-style presentation.** The Control Center list, wizard flow and settings panels follow Parallels Desktop's information architecture but render entirely in Sankasi materials. No Windows-native UI leaks into the management layer.
5. **Light and dark are first-class.** Every screen has exact parameters for both Obsidian Black (dark) and Sankasi Silver (light). No afterthought dark modes.

---

## 1. Materials Reference (Condensed)

All surfaces in this spec draw from these three material definitions. Full parameters live in the referenced specs.

### 1.1 Liquid Glass (chrome, shell surfaces)

| Parameter | Dark | Light | Source |
|---|---|---|---|
| Blur radius | 48 px | 44 px | liquid-glass §7 |
| Saturation | 1.6 | 1.4 | liquid-glass §7 |
| Tint colour | [18, 18, 24] | [240, 242, 246] | card-glass §1.1 (shared neutral) |
| Tint opacity | 0.34 | 0.38 | liquid-glass §7 (25–40% range) |
| Noise alpha | 0.014 | 0.012 | card-glass §1.1 |
| Rim highlight | 1 px inner, uniform, `text_primary` × 0.10 α | 1 px inner, uniform, `text_primary` × 0.12 α | liquid-glass §3, card-glass §1.1 |
| Elevation | e3 (shell) or e4 (active window chrome) | same | depth-text-glass §1.2 |

### 1.2 Frosted Card (in-window content cards)

| Parameter | Dark | Light | Source |
|---|---|---|---|
| Blur radius | 28 px | 24 px | card-glass §1.1 |
| Saturation | 1.5 | 1.3 | card-glass §1.1 |
| Tint opacity | 0.42 | 0.48 | card-glass §1.1 |
| Corner radius | 12 px (card), 8 px (nested) | same | card-glass §1.1 |
| Rim highlight | 1 px, `text_primary` × 0.08 α | 1 px, `text_primary` × 0.10 α | card-glass §1.1 |
| Outer shadow | e1 dark | e1 light | card-glass §1.1 |
| Gutter (card-to-card) | 8 px | 8 px | card-glass §2.1 |
| Gutter (card-to-edge) | 12 px L/R/bottom, 8 px top | same | card-glass §2.1 |

### 1.3 Clear Glass (gutters between cards)

Zero blur, zero tint, zero noise. Sharp wallpaper shows through unmodified. Used for all inter-card and card-to-edge gutters per card-glass §2.2.

---

## 2. Colour Palette

The owner did not specify a palette. Windows integration demands a palette that reads as professional, technical and trustworthy — distinct from gaming (neon), food (warm), health (green) or dev-tools (monochrome). The chosen palette is **Slate & Signal Blue**: a cool-neutral base with a precise blue signal accent that echoes Windows' own identity without copying it, while harmonising with Sankasi's existing `accent` token family.

| Token | Dark (Obsidian Black) | Light (Sankasi Silver) | Role |
|---|---|---|---|
| `vm_accent` | `#4A90D9` | `#2B6CB0` | Primary VM action colour; filled buttons, active indicators, progress bars |
| `vm_accent_fg` | `#FFFFFF` | `#FFFFFF` | Label on `vm_accent` fill (≥ 4.5:1 both themes) |
| `vm_status_running` | `#4ADE80` | `#16A34A` | Running state indicator dot and badge |
| `vm_status_stopped` | `#94A3B8` | `#64748B` | Stopped/suspended state |
| `vm_status_error` | `#F87171` | `#DC2626` | Error/crash state |
| `vm_iso_badge` | `#3B82F6` | `#1D4ED8` | Windows ISO download badge in wizard |
| `vm_coherence_glow` | `#4A90D9` × 0.18 α | `#2B6CB0` × 0.14 α | Subtle coherence-mode indicator glow on chrome |

All other colours use existing Sankasi theme tokens (`text_primary`, `text_secondary_on_glass`, `surface`, `divider`, `focus_ring`, etc.). The `vm_*` tokens are additive and must be added to `sankasi-themes.json` for both themes.

---

## 3. Typography

| Role | Font | Size | Weight | Token |
|---|---|---|---|---|
| Page title (Control Center, Settings) | Sankasi Sans | 20 px | Semibold | `text_primary` |
| Section header (within card) | Sankasi Sans | 14 px | Semibold | `text_primary` |
| Body / label | Sankasi Sans | 13 px | Regular | `text_primary` |
| Caption / secondary | Sankasi Sans | 11 px | Regular | `text_secondary_on_glass` |
| Mono (paths, sizes, hashes) | Sankasi Mono | 12 px | Regular | `text_secondary_on_glass` |
| Button label | Sankasi Sans | 13 px | Medium | `vm_accent_fg` (filled) or `text_primary` (ghost) |
| VM name (list item) | Sankasi Sans | 14 px | Medium | `text_primary` |
| VM subtitle (list item) | Sankasi Sans | 11 px | Regular | `text_secondary_on_glass` |

All text on frosted cards must meet ≥ 4.5:1 contrast against worst-case bright wallpaper through card tint per card-glass §4.1.

---

## 4. Icon Style

- **Flat vector glyphs only.** No gradients, no shadows, no gloss, no specular. Design rule.
- **Stroke width:** 1.5 px at 24×24 viewport. Scales proportionally.
- **Corner radius on icon strokes:** 2 px (rounded terminals).
- **Colour:** Single-colour fill using `text_primary` for default state, `vm_accent` for active/selected state, `text_secondary_on_glass` for disabled.
- **Size grid:** 16 px (inline), 20 px (list leading), 24 px (section header leading), 32 px (wizard step), 48 px (empty state / hero).
- **Windows logo glyph:** Simplified four-pane window (flat, no perspective, no colour). Never the official Microsoft logo. Rendered in `vm_accent` when indicating Windows source, `text_primary` otherwise.
- **State icons:** Play/pause/stop/snapshot/USB/network use standard Sankasi system glyphs recoloured to `vm_accent` when VM-specific.

---

## 5. Motion

All motion uses the Sankasi standard easing curves from `bl1236-motion.md`.

| Transition | Duration | Curve | Notes |
|---|---|---|---|
| Card hover enter | 120 ms | ease-out | Rim α increase + shadow α ×1.15 per card-glass §5.1 |
| Card hover exit | 120 ms | ease-out | Return to rest |
| Card press | 80 ms | ease-out | Scale 0.995× + shadow α ×0.85 |
| Card select/deselect | 140 ms | standard ease | Rim α + e2 shadow |
| Focus ring appear/disappear | 140 ms | standard ease | 2 px inset ring |
| Wizard step transition | 280 ms | standard ease | Content cross-fade + 12 px horizontal slide |
| VM list item expand/collapse | 200 ms | standard ease | Height animation + opacity |
| Console window open | 240 ms | standard ease | Scale 0.96→1.0 + opacity 0→1 |
| Console window close | 180 ms | ease-in | Scale 1.0→0.98 + opacity 1→0 |
| Coherence mode enter | 320 ms | standard ease | Chrome dissolves from full frame to Sankasi chrome; content reflows |
| Coherence mode exit | 280 ms | standard ease | Reverse of enter |
| Status dot pulse (running) | 2000 ms | sine loop | `vm_status_running` α 1.0→0.6→1.0; indicates live state |
| Progress bar fill | Linear | — | Deterministic; matches actual operation progress |
| Reduced motion | All durations → 0 ms | — | Instant state changes; no scale, no slide, no pulse |

---

## 6. Screen: Control Center — VM List

### 6.1 Layout

The VM list lives inside the Sankasi Control Center as a dedicated "Virtual Machines" section. It follows Parallels Desktop's list paradigm: each VM is a row with thumbnail, name, status, OS badge and quick actions. The entire section is a frosted card within the Control Center's clear-glass layout.

**Container:** Frosted card, 12 px corner radius, card-glass §1.1 parameters.
**Width:** Fills available Control Center content width minus 12 px left/right margins.
**Min height:** 280 px (shows ≥ 3 VM rows). Max height: fills available space; scrolls internally.
**Internal padding:** 16 px top, 16 px bottom, 20 px left, 20 px right.

### 6.2 VM List Item

Each VM row is a sub-region within the card. Rows are separated by 1 px `divider` lines (not gutters — rows are not independent cards).

| Element | Size | Spacing | Material | Notes |
|---|---|---|---|---|
| Thumbnail | 48 × 36 px | 12 px right margin | Rounded 6 px; shows last screenshot or OS default wallpaper | Placeholder: flat Windows glyph on `surface_elevated` if no screenshot |
| Status dot | 8 × 8 px | Overlaid on thumbnail bottom-right, 2 px inset | Circle, `vm_status_*` colour | Running dot pulses per §5 |
| VM name | 14 px medium | 0 px top offset from row centre | `text_primary` | Truncated with ellipsis at 200 px |
| OS subtitle | 11 px regular | 2 px below name baseline | `text_secondary_on_glass` | e.g., "Windows 11 Pro · 4 cores · 8 GB" |
| Coherence badge | 16 × 16 px | 8 px left of actions | Flat coherence glyph in `vm_accent` | Visible only when Coherence is active |
| Quick actions | 24 × 24 px each | 4 px between icons, right-aligned | Ghost icons, `text_secondary_on_glass` → `text_primary` on hover | Play/Pause, Stop, Settings (gear) |
| Row height | 64 px | — | — | Includes 12 px top/bottom internal padding |
| Row hover | Full-width highlight | — | `selected` token × 0.08 α over card surface | 120 ms ease-out |
| Row selected | Full-width highlight | — | `selected` token × 0.18 α over card surface; left 3 px `vm_accent` bar | Persistent until deselected |

### 6.3 Empty State

When no VMs exist:

```
┌─────────────────────────────────────────────────────────────┐
│                                                             │
│              ┌──────────┐                                   │
│              │  ⊞  48px │   ← flat Windows glyph           │
│              └──────────┘                                   │
│                                                             │
│         No virtual machines yet                             │
│         Create one to run Windows apps                      │
│                                                             │
│      ┌─────────────────────────────────┐                    │
│      │     ＋  Create Virtual Machine   │  ← vm_accent fill │
│      └─────────────────────────────────┘                    │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

Centred vertically and horizontally within the card. Glyph in `text_secondary_on_glass`. Title 14 px semibold. Caption 11 px regular. Button 40 px tall, 12 px corner radius, `vm_accent` fill.

### 6.4 ASCII Mockup — VM List (Dark Theme)

```
┌──────────────────────────────────────────────────────────────────────┐
│ ◉ Virtual Machines                                      [⋮]         │ ← section header (14px semibold)
├──────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  ┌────────────────────────────────────────────────────────────────┐  │
│  │ ┌──────┐  WinDev 26H2                              ⏵  ⏹  ⚙  │  │ ← row 1 (selected)
│  │ │▓▓▓▓▓▓│  Windows 11 Pro · 6 cores · 16 GB                   │  │   left 3px vm_accent bar
│  │ │▓▓●▓▓▓│  ● running                                         │  │   selected fill 0.18α
│  │ └──────┘                                                      │  │
│  ├────────────────────────────────────────────────────────────────┤  │ ← 1px divider
│  │ ┌──────┐  Office PC                                ⏵  ⏹  ⚙  │  │ ← row 2 (rest)
│  │ │░░░░░░│  Windows 10 Home · 4 cores · 8 GB                   │  │
│  │ │░░○░░░│  ○ stopped                                          │  │
│  │ └──────┘                                                      │  │
│  ├────────────────────────────────────────────────────────────────┤  │
│  │ ┌──────┐  Legacy Test                             ⏵  ⏹  ⚙  │  │ ← row 3 (rest)
│  │ │░░░░░░│  Windows 7 SP1 · 2 cores · 4 GB                     │  │
│  │ │░░○░░░│  ○ stopped                                          │  │
│  │ └──────┘                                                      │  │
│  └────────────────────────────────────────────────────────────────┘  │
│                                                                      │
│  12px bottom margin                                                  │
└──────────────────────────────────────────────────────────────────────┘
 ↑ 12px left margin                                    ↑ 12px right margin
```

**Key dimensions:**
- Card outer margin to Control Center edge: 12 px left/right, 8 px top, 12 px bottom (card-glass §2.1).
- Section header sits outside the card, in clear glass above it.
- Row internal padding: 12 px top/bottom, 16 px left (before thumbnail), 16 px right (after actions).
- Thumbnail-to-text gap: 12 px.
- Action icon hit target: 32 × 32 px (24 px glyph centred in 32 px touch area).
- Selected row left bar: 3 px wide, `vm_accent`, flush with card inner left edge, full row height.

### 6.5 ASCII Mockup — VM List (Light Theme)

Identical layout. Material differences:
- Card tint opacity 0.48 (vs 0.42 dark).
- Rim highlight α 0.10 (vs 0.08 dark).
- Shadow: contact 1/2/0.10, ambient 2/6/0.08 (vs dark e1).
- Text tokens resolve to dark-on-light variants.
- `vm_status_running` uses `#16A34A`; `vm_status_stopped` uses `#64748B`.
- Selected fill α 0.14 (vs 0.18 dark) per card-glass §4.4.

---

## 7. Screen: Create Virtual Machine Wizard

### 7.1 Overview

A four-step wizard rendered as a single window with a persistent sidebar showing steps and a content area that transitions per step. The entire window body below the title bar is clear glass; each step's content is a frosted card. The sidebar is a frosted card. An 8 px clear gutter separates sidebar from content card.

**Window size:** 720 × 520 px (fixed during wizard; not resizable).
**Title bar:** Standard Sankasi chrome, 36 px tall, liquid glass material, e4 elevation (active window).
**Sidebar width:** 180 px.
**Content area:** Remaining width minus 8 px gutter.

### 7.2 Sidebar (Step Indicator)

Frosted card, 12 px radius, full height minus 8 px top / 12 px bottom margins.

| Element | Size | Spacing | Notes |
|---|---|---|---|
| Step number circle | 28 × 28 px | 12 px right of step label | Filled `vm_accent` when active/current; outlined 1.5 px `text_secondary_on_glass` when future; filled `vm_status_running` when completed |
| Step label | 13 px medium | Vertically centred with circle | `text_primary` when active/completed; `text_secondary_on_glass` when future |
| Step connector line | 1 px wide | Between circles, 8 px below current circle to 8 px above next | `divider` token; turns `vm_accent` when completed |
| Step row height | 48 px | — | Vertical rhythm |
| Internal padding | 20 px top, 20 px left, 20 px right | — | |

Steps:
1. **Source** — Choose Windows ISO or download.
2. **Configuration** — CPU, memory, disk, graphics.
3. **Integration** — Shared folders, clipboard, USB, network.
4. **Review** — Summary and install options.

### 7.3 Step 1: Source

Content card, frosted, 12 px radius.

Two primary options presented as large selectable tiles (each a nested card, 8 px radius, 6 px gutter between them):

**Tile A — Download Windows ISO**
- Height: 140 px. Width: fills content card minus 40 px horizontal padding.
- Leading icon: 32 px flat Windows glyph in `vm_iso_badge`.
- Title: "Download Windows 11" (14 px semibold).
- Caption: "Official Microsoft ISO, ~5.8 GB. Requires internet." (11 px regular, `text_secondary_on_glass`).
- Right side: Download progress bar (when active), 4 px tall, `vm_accent` fill, rounded ends. Below: "Downloading… 2.3 / 5.8 GB" (11 px mono).
- Selected state: rim α → 0.14 dark / 0.18 light; e2 shadow; left 3 px `vm_accent` bar.

**Tile B — Use Existing ISO**
- Same dimensions.
- Leading icon: 32 px flat disc/file glyph in `text_primary`.
- Title: "Use your own ISO".
- Caption: "Browse for a Windows ISO file on this computer."
- Right side: "Browse…" ghost button (13 px medium, `text_primary`, 32 px tall, 8 px corner radius).
- When ISO selected: caption updates to filename + size in mono; checkmark glyph appears in `vm_status_running`.

Below tiles: Unattended install toggle row.
- Toggle: Standard Sankasi toggle (pill, 44 × 24 px), `vm_accent` when on.
- Label: "Unattended installation" (13 px regular).
- Caption: "Skips OOBE prompts. Sets default user and product key automatically." (11 px, `text_secondary_on_glass`).
- When enabled: expands a nested card (8 px radius, 6 px gutter above) with fields: Username (text input), Password (secure input), Product Key (optional text input), Computer Name (text input). Each field 36 px tall, 8 px radius, `surface` background, 1 px `divider` border, focus ring per card-glass §4.4.

### 7.4 Step 2: Configuration

Four setting groups, each a nested card (8 px radius), stacked with 6 px vertical gutters.

**Group A — Processor & Memory**
- CPU cores: Stepper control (−/+, 32 × 32 px buttons flanking a 48 px wide value display). Range: 1–host max. Value in 14 px medium.
- Memory: Slider, 4 px track height, `vm_accent` fill, 20 px diameter thumb. Range: 1 GB – host max. Current value displayed right-aligned in mono (e.g., "8 GB").
- Labels left-aligned, 13 px regular. Values right-aligned.

**Group B — Disk**
- Size slider: Same style as memory. Range: 32 GB – 512 GB. Default 64 GB.
- Type selector: Two segmented pills ("Dynamic" / "Fixed"), 32 px tall, 8 px radius. Active pill filled `vm_accent`; inactive pill outlined `divider`.
- Caption: "Dynamic grows as needed. Fixed allocates immediately for better performance." (11 px).

**Group C — Graphics**
- GPU toggle: "3D Acceleration" toggle (standard pill).
- VRAM slider: 128 MB – 2 GB. Only enabled when toggle is on.
- Resolution dropdown: Native Sankasi dropdown (popover, e2 elevation). Options: "Match host", "1920×1080", "2560×1440", "Custom…".

**Group D — Presets (quick-select)**
- Three horizontal pills: "Light" (2C/4GB/64GB), "Standard" (4C/8GB/128GB), "Performance" (8C/16GB/256GB).
- Each pill: 36 px tall, 12 px radius, outlined `divider` at rest, filled `vm_accent` when selected.
- Selecting a preset populates Groups A–C; manual edits deselect the preset.

### 7.5 Step 3: Integration

Five toggle rows in a single frosted card (no nested cards — these are simple on/off items, not grouped sections). Each row: 48 px tall, 1 px `divider` between rows.

| Row | Icon (20 px) | Label | Caption | Default |
|---|---|---|---|---|
| Shared Folders | Folder glyph | Share Sankasi home folder | "Windows can access ~/Documents, ~/Desktop, etc." | On |
| Clipboard | Clipboard glyph | Shared clipboard | "Copy/paste between Sankasi and Windows" | On |
| USB Passthrough | USB glyph | USB device passthrough | "Connect USB devices directly to Windows" | Off |
| Network | Globe glyph | Bridged networking | "Windows gets its own IP on your network" | Off |
| Printer | Printer glyph | Share Sankasi printers | "Print from Windows using Sankasi printers" | On |

Toggle right-aligned. Icon left-aligned. Label 13 px. Caption 11 px `text_secondary_on_glass`.

### 7.6 Step 4: Review

Summary card listing all chosen settings in a two-column layout (label left, value right). Each row 36 px tall, alternating rows have `selected` × 0.04 α background for scanability.

Below summary: Install options card (nested, 8 px radius).
- "Start installation now" toggle (default on).
- "Open console after creation" toggle (default on).
- "Enable Coherence mode after first boot" toggle (default off).

Footer bar (flat `surface`, not a card, attached to window bottom):
- Height: 56 px.
- Left: "Back" ghost button (disabled on step 1).
- Right: "Create" filled button (`vm_accent`, 40 px tall, 12 px radius) on step 4; "Next" on steps 1–3.
- Buttons 12 px from edges, 8 px apart.

### 7.7 ASCII Mockup — Wizard Step 1 (Dark)

```
┌──────────────────────────────────────────────────────────────────────┐
│ ← Create Virtual Machine                                [─][□][×]   │ ← chrome title bar 36px
├──────────────┬───────────────────────────────────────────────────────┤
│              │                                                       │
│  ┌────────┐  │  ┌─────────────────────────────────────────────────┐  │
│  │ ● 1    │  │  │                                                 │  │
│  │ Source │  │  │  ┌───────────────────────────────────────────┐  │  │
│  │        │  │  │  │ ⊞  Download Windows 11                 ▸  │  │  │ ← selected tile
│  │ ○ 2    │  │  │  │    Official Microsoft ISO, ~5.8 GB        │  │  │   rim α 0.14
│  │ Config │  │  │  │    ████████████░░░░░░  3.2 / 5.8 GB      │  │  │   left 3px bar
│  │        │  │  │  └───────────────────────────────────────────┘  │  │
│  │ ○ 3    │  │  │                                                 │  │
│  │ Integr │  │  │  ┌───────────────────────────────────────────┐  │  │
│  │        │  │  │  │ 💿  Use your own ISO            [Browse] │  │  │ ← unselected tile
│  │ ○ 4    │  │  │  │     Browse for a Windows ISO file          │  │  │   rim α 0.08
│  │ Review │  │  │  └───────────────────────────────────────────┘  │  │
│  │        │  │  │                                                 │  │
│  └────────┘  │  │  ☑ Unattended installation                     │  │
│              │  │    Skips OOBE. Sets default user automatically. │  │
│              │  │                                                 │  │
│              │  │    ┌─────────────────────────────────────────┐  │  │ ← nested card
│              │  │    │ Username:  [____________]               │  │  │   8px radius
│              │  │    │ Password:  [____________]               │  │  │   6px gutter above
│              │  │    │ Key (opt): [____________]               │  │  │
│              │  │    │ PC name:   [____________]               │  │  │
│              │  │    └─────────────────────────────────────────┘  │  │
│              │  │                                                 │  │
│              │  └─────────────────────────────────────────────────┘  │
│              │                                                       │
├──────────────┴───────────────────────────────────────────────────────┤
│  [Back (disabled)]                              [Next →]             │ ← footer 56px, flat surface
└──────────────────────────────────────────────────────────────────────┘
```

### 7.8 Wizard Motion

- Step change: Content card cross-fades (opacity 0→1) while sliding 12 px horizontally in the direction of travel. Duration 280 ms, standard ease. Sidebar step indicator transitions simultaneously.
- Tile selection: 140 ms standard ease; rim α + shadow + left bar animate together.
- Nested card expand/collapse (unattended fields): 200 ms standard ease height animation.
- Progress bar: Linear fill matching actual download/install progress.

---

## 8. Screen: Per-VM Settings

### 8.1 Layout

A standard Sankasi settings window with sidebar navigation and content pane. Follows the exact same card-glass layout as the native Settings app (see card-glass §6.1 ASCII mockup).

**Window size:** 800 × 600 px minimum. Resizable.
**Sidebar:** Frosted card, 200 px wide, contains navigation items.
**Content:** Remaining width, contains setting group cards.
**Gutters:** 8 px between sidebar and content cards; 8 px between content cards; 12 px outer margins.

### 8.2 Sidebar Navigation Items

| Item | Icon (20 px) | Label |
|---|---|---|
| General | Info glyph | Name, description, auto-start |
| CPU & Memory | Chip glyph | Cores, threads, RAM allocation |
| Disk | Disc glyph | Size, type, expand, compact |
| Graphics | Monitor glyph | 3D accel, VRAM, resolution |
| Network | Globe glyph | Adapter type, bridged/NAT, MAC |
| Shared Folders | Folder glyph | Host folder mappings |
| Clipboard | Clipboard glyph | Enable/disable, direction |
| USB | USB glyph | Auto-connect rules |
| Snapshots | Camera glyph | List, create, restore, delete |

Each nav item: 40 px tall, 12 px left padding, 8 px radius. Selected item: `selected` × 0.14 α fill + left 3 px `vm_accent` bar. Hover: `selected` × 0.08 α.

### 8.3 Content Cards (Per Section)

Each settings section is one or more frosted cards (12 px radius). Controls within cards use standard Sankasi form elements. All labels 13 px, values right-aligned.

**General card:**
- VM Name: Text input, 36 px tall.
- Description: Multi-line text input, 72 px tall.
- Auto-start on boot: Toggle.
- Boot order: Drag-sortable list (floppy, CD, disk, network). Each row 36 px, drag handle left.

**CPU & Memory card:**
- Identical controls to wizard Step 2 Group A, but with expanded ranges and advanced options (thread pinning checkbox, NUMA topology dropdown).

**Disk card:**
- Current size / max size display (mono).
- Expand slider.
- "Compact now" ghost button (triggers async operation with inline progress).
- Disk type display (read-only badge: "Dynamic" or "Fixed").

**Graphics card:**
- Identical to wizard Step 2 Group C, plus monitor arrangement preview (miniature display layout diagram, 200 × 120 px, rendered in clear glass within the card).

**Network card:**
- Adapter type dropdown (NAT / Bridged / Host-only / Custom).
- MAC address display + regenerate button.
- Port forwarding table (when NAT selected): add/remove rows, each with protocol/host port/guest port fields.

**Shared Folders card:**
- List of mappings: Host path ↔ Guest drive letter. Each row 40 px.
- Add/Remove buttons below list.
- Read-only toggle per mapping.

**Clipboard card:**
- Master toggle.
- Direction selector: Bidirectional / Sankasi→Windows / Windows→Sankasi (three segmented pills).

**USB card:**
- Auto-connect rules list: Device name + vendor/product ID. Add/remove.
- Currently connected devices section (live-updating): each device row shows name, connect/disconnect toggle.

**Snapshots card:**
- Snapshot tree/list: name, date/time, size. Each row 44 px.
- Toolbar above list: Create (filled `vm_accent`), Restore (ghost), Delete (ghost, `vm_status_error` colour).
- Selected snapshot: highlighted with `selected` × 0.14 α.
- Restore confirmation: inline confirmation row (not a dialog) with "Confirm restore" and "Cancel" buttons, replaces toolbar temporarily.

### 8.4 ASCII Mockup — Settings CPU & Memory (Dark)

```
┌──────────────────────────────────────────────────────────────────────┐
│ ← WinDev 26H2 Settings                                  [─][□][×]   │
├──────────────────┬───────────────────────────────────────────────────┤
│                  │                                                   │
│ ┌──────────────┐ │  ┌─────────────────────────────────────────────┐  │
│ │              │ │  │  CPU & MEMORY                               │  │
│ │  General     │ │  │                                             │  │
│ │ ▸ CPU & Mem  │ │  │  Processor cores                            │  │
│ │   Disk       │ │  │  [−]    6    [+]          Threads: 12      │  │
│ │   Graphics   │ │  │                                             │  │
│ │   Network    │ │  │  Memory                                     │  │
│ │   Sharing    │ │  │  ═══════════════●═══════════   16 GB        │  │
│ │   Clipboard  │ │  │  1 GB                          32 GB        │  │
│ │   USB        │ │  │                                             │  │
│ │   Snapshots  │ │  │  ☐ Thread pinning                           │  │
│ │              │ │  │  NUMA topology: [Auto ▾]                    │  │
│ │              │ │  │                                             │  │
│ └──────────────┘ │  └─────────────────────────────────────────────┘  │
│                  │                                                   │
│                  │  ┌─────────────────────────────────────────────┐  │
│                  │  │  PERFORMANCE NOTES                          │  │
│                  │  │                                             │  │
│                  │  │  Allocating more than 75% of host RAM may   │  │
│                  │  │  degrade Sankasi performance. Current host   │  │
│                  │  │  free: 12.4 GB                               │  │
│                  │  │                                             │  │
│                  │  └─────────────────────────────────────────────┘  │
│                  │                                                   │
└──────────────────┴───────────────────────────────────────────────────┘
```

---

## 9. Screen: VM Console Window

### 9.1 Purpose

The console window displays the raw Windows desktop when not in Coherence mode. It is a standard Sankasi window with liquid-glass chrome and a clear-glass canvas area where the Windows framebuffer is rendered.

### 9.2 Window Structure

- **Chrome:** Standard Sankasi title bar, 36 px, liquid glass, e4 elevation (active) / e3 (inactive). Title shows VM name. Window controls (minimise, maximise, close) right-aligned.
- **Toolbar:** Flat `surface` strip below title bar, 40 px tall. Contains:
  - Left: Capture/release mouse button (keyboard glyph, 24 px), fullscreen toggle (expand glyph, 24 px).
  - Centre: VM status badge (running/stopped/error dot + label, 11 px).
  - Right: Send Ctrl+Alt+Del button, snapshot quick-create button, settings gear button. All 24 px ghost icons.
- **Canvas:** Remaining window area. Renders Windows framebuffer at native resolution, scaled to fit. Background behind framebuffer (if window is larger than guest resolution): `surface` token (opaque, not glass — prevents wallpaper bleed-through behind non-fullscreen guest).
- **Resize handles:** Standard Sankasi resize borders. Guest resolution adapts dynamically on resize (with 200 ms debounce).

### 9.3 States

| State | Chrome | Canvas | Toolbar |
|---|---|---|---|
| Running, captured | e4, full chrome | Live framebuffer, cursor hidden (captured) | Mouse capture glyph active (`vm_accent`) |
| Running, released | e4, full chrome | Live framebuffer, Sankasi cursor visible | Mouse capture glyph inactive |
| Stopped | e3, dimmed chrome | Black canvas with centred "Start" button (`vm_accent` fill, 48 px tall) | Status badge shows stopped dot |
| Suspended | e3, dimmed chrome | Last screenshot frozen, overlay "Resume" button | Status badge shows paused dot |
| Error | e3, `vm_status_error` tint on chrome | Error message card (frosted, centred) with error details + "Restart" / "Settings" buttons | Status badge shows error dot |
| Fullscreen | No chrome, no toolbar | Full-screen framebuffer | Floating mini-toolbar on hover at top-centre (auto-hides after 2 s) |

### 9.4 ASCII Mockup — Console Running (Dark)

```
┌──────────────────────────────────────────────────────────────────────┐
│ ⊞ WinDev 26H2                                        [─][□][×]     │ ← liquid glass chrome 36px
├──────────────────────────────────────────────────────────────────────┤
│ 🖱  ⛶         ● Running                              ⌨  📷  ⚙    │ ← flat toolbar 40px
├──────────────────────────────────────────────────────────────────────┤
│                                                                      │
│                                                                      │
│                                                                      │
│                     WINDOWS FRAMEBUFFER                              │
│                     (rendered at guest resolution,                   │
│                      scaled to fit canvas)                           │
│                                                                      │
│                                                                      │
│                                                                      │
│                                                                      │
│                                                                      │
└──────────────────────────────────────────────────────────────────────┘
```

### 9.5 Motion

- Window open: 240 ms standard ease, scale 0.96→1.0 + opacity.
- Window close: 180 ms ease-in, scale 1.0→0.98 + opacity.
- Mouse capture/release: Instant (no animation). Cursor visibility toggles immediately.
- Fullscreen enter/exit: 280 ms standard ease; chrome slides up/down, canvas expands/contracts.
- Resize: Framebuffer rescales continuously; guest resolution change debounced 200 ms then applied with 120 ms cross-fade.

---

## 10. Screen: Coherence Mode

### 10.1 Concept

Coherence mode dissolves the Windows desktop entirely. Each Windows application window becomes a Sankasi-managed window with Sankasi chrome, appearing in the launcher, dock and Alt+Tab switcher alongside native apps. The user interacts with Windows apps as if they were native. This mirrors HarmonyOS PC's approach where Android apps are first-class desktop citizens.

### 10.2 Window Chrome in Coherence

Every Windows app window receives standard Sankasi liquid-glass chrome:
- Title bar: 36 px, liquid glass material (§1.1), e4 elevation when active, e3 when inactive.
- Window controls: Standard Sankasi minimise/maximise/close, right-aligned.
- Border: 1 px `border` token (active) or `divider` token (inactive).
- Shadow: e4 (active) or e3 (inactive) per depth-text-glass §1.3.
- **Coherence indicator:** A subtle 2 px `vm_coherence_glow` line along the bottom edge of the title bar. This is the *only* visual differentiator from a native Sankasi window. It is visible enough for power users to identify Windows apps at a glance, but subtle enough that casual users are not distracted.

### 10.3 Launcher Integration

Windows apps appear in the Sankasi launcher (nine-dots grid) as individual entries:
- Each installed Windows app generates a launcher tile.
- Tile: 64 × 64 px, 16 px radius, liquid glass background.
- Icon: The Windows app's icon, extracted and rendered flat (desaturated + recoloured to match Sankasi icon style if needed). If extraction fails, generic Windows-app glyph in `vm_accent`.
- Label: App name, 11 px, `text_primary`, centred below icon.
- Badge: Small 8 px `vm_coherence_glow` dot at bottom-right of tile, indicating Windows origin.
- Sorting: Windows apps grouped under a "Windows Apps" category header, sorted alphabetically. User can pin individual apps to favourites.

### 10.4 Dock Integration

Pinned and running Windows apps appear in the Sankasi dock:
- Dock tile: 48 × 48 px icon, liquid glass background when running.
- Running indicator: Standard Sankasi dot below icon, coloured `vm_coherence_glow` instead of `accent` to indicate Windows origin.
- Right-click context menu: Standard Sankasi dock menu + "Open in Console" option (launches full VM console for this app's window).
- Drag-and-drop: Files dragged from Sankasi onto a Windows dock tile are passed through shared folders.

### 10.5 Alt+Tab Switcher Integration

Windows app windows appear in the Sankasi Alt+Tab switcher as individual tiles:
- Tile size: Standard switcher tile (per `switcher-tiles.md`).
- Thumbnail: Live preview of the Windows app window content.
- Label: App name + " (Windows)" suffix in `text_secondary_on_glass`.
- Chrome in preview: Shows Sankasi chrome, not Windows chrome.
- Ordering: Interleaved with native app windows by recency. No separate grouping.
- Close from switcher: Supported (sends close to Windows app window).

### 10.6 Entering and Exiting Coherence

**Enter:** Triggered from VM console toolbar button, Control Center VM row action, or keyboard shortcut (Super+Shift+C).
1. Console window begins dissolve animation (320 ms standard ease).
2. Windows desktop fades out; individual app windows fade in at their positions.
3. Sankasi chrome materialises around each window.
4. Launcher and dock update to include Windows apps.
5. Top bar gains a small coherence indicator (flat Windows glyph in `vm_accent`, 16 px, right side near clock).

**Exit:** Same trigger or Super+Shift+C again.
1. Individual windows begin consolidate animation (280 ms standard ease).
2. Sankasi chrome dissolves; windows slide toward centre.
3. Console window materialises, restoring full Windows desktop view.
4. Launcher and dock remove Windows app entries (unless pinned).
5. Top bar coherence indicator disappears.

### 10.7 ASCII Mockup — Coherence Mode Desktop (Dark)

```
┌──────────────────────────────────────────────────────────────────────┐
│ ⚡ 14:32  Wed 11 Dec    📶 🔊 🔋  ⊞                    [user ▾]   │ ← top bar with coherence glyph
├──────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  ┌─────────────────────────┐    ┌──────────────────────────────┐    │
│  │ Notepad          [─][□][×]│    │ Visual Studio Code  [─][□][×]│    │ ← Sankasi chrome
│  │▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁│    │▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁│    │   liquid glass
│  │                         │    │                              │    │   vm_coherence_glow
│  │  Windows Notepad        │    │  VS Code (Windows)           │    │   line at title bar
│  │  content renders here   │    │  content renders here        │    │   bottom edge
│  │                         │    │                              │    │
│  └─────────────────────────┘    └──────────────────────────────┘    │
│                                                                      │
│         ┌─────────────────────────────────────┐                      │
│         │ Excel                        [─][□][×]│                    │
│         │▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁│                    │
│         │  Spreadsheet content                │                      │
│         │                                     │                      │
│         └─────────────────────────────────────┘                      │
│                                                                      │
├──────────────────────────────────────────────────────────────────────┤
│  [📁] [🌐] [💬] [⊞ Notepad] [⊞ VSCode] [⊞ Excel] [🎵] [⚙]       │ ← dock with Windows apps
│   native          ↑ coherence glow dots                              │
└──────────────────────────────────────────────────────────────────────┘
```

### 10.8 ASCII Mockup — Alt+Tab with Windows Apps

```
┌──────────────────────────────────────────────────────────────────────┐
│                                                                      │
│    ┌─────────────┐  ┌─────────────┐  ┌─────────────┐               │
│    │             │  │ ▓▓▓▓▓▓▓▓▓▓▓ │  │             │               │
│    │  Terminal   │  │ ▓ VS Code ▓ │  │  Photos     │               │
│    │  (native)   │  │ ▓(Windows)▓ │  │  (native)   │               │
│    │             │  │ ▓▓▓▓▓▓▓▓▓▓▓ │  │             │               │
│    │  terminal   │  │  vscode     │  │  photos     │               │
│    └─────────────┘  └─────────────┘  └─────────────┘               │
│                       ↑ focused tile                                │
│                                                                      │
└──────────────────────────────────────────────────────────────────────┘
```

---

## 11. Interactive States (Global)

All interactive elements across all screens follow these state definitions. Specific overrides noted per-screen above.

| State | Visual Change | Duration | Curve |
|---|---|---|---|
| Rest | Baseline material parameters | — | — |
| Hover (pointer) | Card: rim α → 0.12 dk / 0.16 lt; shadow α ×1.15. Button: bg α +0.08. Icon: `text_primary` from `text_secondary_on_glass`. | 120 ms | ease-out |
| Pressed | Card: scale 0.995×; shadow α ×0.85. Button: scale 0.98×. Toggle: thumb compress 0.9×. | 80 ms | ease-out |
| Selected / Active | Card: rim α → 0.14 dk / 0.18 lt; e2 shadow. List row: `selected` × 0.18 α + left bar. Toggle: filled `vm_accent`. Pill: filled `vm_accent`. | 140 ms | standard ease |
| Disabled | Opacity 0.50×; rim α → 0; shadow removed; cursor not-allowed. | 140 ms | standard ease |
| Keyboard Focus | 2 px inset `focus_ring`; ≥ 3:1 against surface. Independent of hover. | 140 ms | standard ease |
| Loading / Progress | Deterministic progress bar (`vm_accent` fill, 4 px tall, rounded ends). Spinner: 20 px, `vm_accent`, 800 ms rotation. | Linear / continuous | — |
| Error | Affected element border/shadow tints to `vm_status_error`. Inline error text 11 px below control. | 140 ms | standard ease |

---

## 12. Accessibility

### 12.1 Reduced Transparency

When `prefers-reduced-transparency` is active, all glass surfaces in this spec resolve to opaque equivalents per card-glass §5.2:
- Frosted cards → opaque `surface_elevated` (dark: #23262D, light: #EDEFF3).
- Liquid glass chrome → opaque `surface` with 1 px `divider` border.
- Clear gutters → opaque `surface`.
- All blur, saturation, tint, noise, rim highlights removed.
- Shadows removed.
- Text tokens switch to opaque-pane variants.
- Coherence glow line remains (it is a functional indicator, not decorative glass).

### 12.2 Reduced Motion

All animations set to 0 ms duration. State changes are instant. Progress bars remain linear. Pulse animations disabled (status dots static).

### 12.3 Keyboard Navigation

Every screen is fully keyboard-navigable:
- Tab order follows visual reading order (top-left to bottom-right).
- Arrow keys navigate within lists, grids and segmented controls.
- Enter/Space activates buttons, toggles and selections.
- Escape closes wizards, returns to previous step, or exits fullscreen.
- Focus ring always visible on focused element (2 px inset, `focus_ring` token).

### 12.4 Screen Reader

All elements expose accessible labels:
- VM list rows: "{name}, {OS}, {status}, {resources}".
- Wizard tiles: "{title}. {caption}. {selected/unselected}."
- Settings controls: Standard Sankasi accessibility bindings.
- Coherence windows: "{app name} (Windows application)".
- Status dots: "Running", "Stopped", "Error" — not just colour.

---

## 13. New Tokens Required

Add to `sankasi-themes.json` for both Obsidian Black and Sankasi Silver:

```
vm_accent                    // §2 primary VM action colour
vm_accent_fg                 // §2 label on vm_accent fill
vm_status_running            // §2 running state
vm_status_stopped            // §2 stopped/suspended state
vm_status_error              // §2 error state
vm_iso_badge                 // §2 ISO download badge
vm_coherence_glow            // §2 coherence indicator
```

These are additive. No existing tokens are modified. Contrast validation required for all new tokens against their intended backgrounds per card-glass §4.1 and depth-text-glass §2.

---

## Appendix A — Builder Checklist

| Area | Item | Spec Section | Acceptance |
|---|---|---|---|
| compositor/vm | VM list card material matches card-glass §1.1 | §6.1 | Exact blur/tint/sat/rim per theme |
| compositor/vm | VM list row states (hover/select/focus) | §6.2, §11 | Duration and curve match tables |
| compositor/vm | Status dot pulse animation | §6.2, §5 | 2000 ms sine loop; disabled in reduced-motion |
| compositor/vm | Wizard sidebar step indicators | §7.2 | Circle states (active/future/completed) exact |
| compositor/vm | Wizard tile selection states | §7.3 | Rim + shadow + left bar animate together 140 ms |
| compositor/vm | Wizard step transitions | §7.8 | 280 ms cross-fade + 12 px slide |
| compositor/vm | Settings sidebar nav states | §8.2 | Selected fill + left bar; hover fill |
| compositor/vm | Console window chrome material | §9.2 | Liquid glass e4/e3 per active/inactive |
| compositor/vm | Console fullscreen floating toolbar | §9.3 | Auto-hide 2 s; hover reveal 120 ms |
| compositor/vm | Coherence chrome materialisation | §10.2 | Liquid glass + 2 px coherence glow line |
| compositor/vm | Coherence enter/exit animation | §10.6 | 320 ms enter / 280 ms exit |
| compositor/vm | Launcher tiles for Windows apps | §10.3 | 64×64, 16 px radius, coherence dot |
| compositor/vm | Dock tiles for Windows apps | §10.4 | Coherence glow running indicator |
| compositor/vm | Alt+Tab interleaving | §10.5 | Windows apps mixed with native; "(Windows)" suffix |
| theme/token | All vm_* tokens present | §13 | Both themes; contrast validated |
| a11y | Reduced transparency fallback | §12.1 | Opaque equivalents; no glass effects |
| a11y | Reduced motion fallback | §12.2 | All durations 0 ms |
| a11y | Full keyboard navigation | §12.3 | Tab/arrows/enter/escape/focus ring |
| a11y | Screen reader labels | §12.4 | All elements labelled; status not colour-only |
| icons | All icons flat vector | §4 | No gloss/glare/specular; 1.5 px stroke |

## Appendix B — Relationship to Existing Specs

| Existing Spec | How This Spec Relates |
|---|---|
| `card-glass.md` | All in-window cards use §1.1 parameters exactly; gutters per §2.1; states per §5.1 |
| `owner-reference/liquid-glass.md` | Chrome, launcher tiles, dock tiles use liquid glass material; rim light mandatory |
| `depth-text-glass.md` | Elevation assignments (e3/e4); text contrast tokens; active/inactive window shadow cross-fade |
| `bl1236-motion.md` | All durations and curves reference standard easing; no invented timings |
| `look-and-feel.md` §11 | No gloss/glare/specular on icons; rim highlight is perimeter definition, not catch-light |
| `fluid.md` Appendix C | Cards are cost class 3; adjacent cards do not merge (gutters maintained) |
| `switcher-tiles.md` | Alt+Tab tiles for Windows apps follow standard tile sizing and behaviour |
| `dark-elevation.md` | Card e1 shadow and tint lift per addenda 2 and 4 |

## Appendix C — Design Decisions Log

| Decision | Rationale |
|---|---|
| Slate & Signal Blue palette | Professional/technical feel appropriate for VM management; avoids purple/indigo default; harmonises with Windows identity without copying |
| Coherence glow line (2 px) | Minimal differentiator; power users can identify Windows apps; casual users undistracted; functional not decorative |
| Wizard as fixed-size window | Prevents layout thrashing during step transitions; 720×520 fits all steps comfortably at 1× |
| Settings as resizable window | Users may need to see long lists (snapshots, USB devices, port forwards); resizable accommodates varying content |
| Console canvas opaque background | Prevents wallpaper bleed-through behind non-fullscreen guest; maintains visual hierarchy |
| Windows apps interleaved in Alt+Tab | Reinforces coherence principle; separate grouping would undermine first-class citizenship |
| Flat Windows glyph (not official logo) | Avoids trademark issues; consistent with Sankasi flat icon style; recognisable without being branded |
| Unattended install opt-in with expanded fields | Balances simplicity (one-click for most users) with control (power users can customise) |
| Snapshot restore as inline confirmation | Avoids modal dialog disruption in settings context; consistent with Sankasi inline-confirmation pattern |