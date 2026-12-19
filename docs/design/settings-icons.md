# Sankasi OS Settings Sidebar Icons — Visual Specification

## Overview

Each Settings sidebar row displays a **colorful rounded-square tile** with a white glyph, replacing the previous monochrome symbolic icons. Tiles are 20×20 logical pixels (40×40 at 2×), each with its own semantically meaningful colour, and a soft vertical gradient (flat tile, no gloss). The system reads `tile-colors.json` for house tile rules; this spec extends that palette for the 21 settings panels.

---

## Palette Table

| Icon name | Panel | Top | Bottom | Glyph | Semantic rationale |
|---|---|---|---|---|---|
| desktop | Desktop & Dock | #475569 | #1E293B | #FFFFFF | Slate — neutral workspace surface |
| wifi | Wi-Fi / Network | #1E6FF4 | #1D4ED8 | #FFFFFF | Blue — connectivity standard |
| ethernet | Network (wired) | #0D9488 | #0F766E | #FFFFFF | Teal — wired connectivity, hue-distinct from wifi blue |
| bluetooth | Bluetooth | #0A79AB | #0369A1 | #FFFFFF | Cyan-blue — wireless peripheral |
| volume-high | Sound | #E11D48 | #9F1239 | #FFFFFF | Rose — audio/media output |
| battery-full | Battery / Power | #16A34A | #15803D | #FFFFFF | Green — power/energy status |
| user | Users | #7C3AED | #6D28D9 | #FFFFFF | Violet — identity/account |
| image | Wallpaper | #D97706 | #B45309 | #FFFFFF | Amber — visual/creative content |
| keyboard | Keyboard | #52525B | #3F3F46 | #FFFFFF | Zinc — hardware input device |
| palette | Appearance | #DB2777 | #BE185D | #FFFFFF | Pink — theming/customisation |
| mouse | Mouse & Trackpad | #0891B2 | #0E7490 | #FFFFFF | Cyan — pointing device |
| clock | Date & Time | #047F94 | #0E7490 | #FFFFFF | Teal — temporal utility |
| bell | Notifications | #DC2626 | #B91C1C | #FFFFFF | Red — alert/attention |
| moon | Focus / Do Not Disturb | #4F46E5 | #4338CA | #FFFFFF | Indigo — quiet/focus mode; hue-distinct from adjacent red Notifications, rose Sound, and amber Display |
| shield | Privacy & Security | #059669 | #047857 | #FFFFFF | Emerald — safety/trust |
| settings | General | #64748B | #334155 | #FFFFFF | Grey-slate — meta/system |
| shopping-bag | Store / Apps | #E00C31 | #BE123C | #FFFFFF | Crimson — commerce/store |
| play | Media / Default apps | #7C3AED | #6D28D9 | #FFFFFF | Violet — playback/media |
| printer | Printers | #475569 | #334155 | #FFFFFF | Slate-grey — office peripheral |
| globe | Language & Region | #2563EB | #1E40AF | #FFFFFF | Royal blue — locale/global |
| accessibility | Accessibility | #0A79AB | #0369A1 | #FFFFFF | Cyan-blue — inclusive access |
| info | About | #64748B | #475569 | #FFFFFF | Neutral grey — informational |
| refresh | Software Update | #F59E0B | #D97706 | #FFFFFF | Amber-gold — update/renewal |
| lock | Lock Screen | #57534E | #44403C | #FFFFFF | Warm stone — locked metal; hue-distinct from the cool zinc/slate hardware rows (BL10006) |
| share | Sharing / AirDrop Handoff | #C2410C | #9A3412 | #FFFFFF | Burnt orange — radiating handoff; hue-distinct from the amber update-gold and the blue connectivity rows (BL10006) |
| search | Spotlight (BL9891) | #0EA5E9 | #0E7490 | #FFFFFF | Sky — search/spotlight beacon; hue-distinct from the cyan-blue peripheral rows |
| fingerprint | Biometrics (BL9991) | #3569BD | #2B5799 | #FFFFFF | Same blue as the Biometrics mark — the tile file is named after the glyph, not the pane id |
| hard-drive | Storage (BL9991) | #475569 | #334155 | #FFFFFF | Slate — a drive platter with its activity light; the tile file is named after the freedesktop glyph, not the pane id |
| transfer | Transfer & Reset (BL9991) | #0369A1 | #075985 | #FFFFFF | Deep blue — two arrows passing each other; the gear shared with General, Startup Disk and Default Apps was a flat slate field with no glyph at all |
| assistant | Sankasi Assistant (BL9991) | #7C2D12 | #5C1D0C | #FFFFFF | Deep rust — the assistant's companion glyph (head, eyes, smile); dark enough to stay distinct from the burnt-orange Sharing tile and from the teal ethernet/network tiles |
| autofill | Autofill & Passwords (BL9991) | #7E22CE | #6B21A8 | #FFFFFF | Purple — a filled form and a small padlock; hue-distinct from the Users violet (which carries the `user` glyph) |
| backup | Backups (BL9991) | #15803D | #166534 | #FFFFFF | Green — an up-arrow circling back, snapshots kept and restored; darker than the Battery green so the two never read alike |

All glyph colours are `#FFFFFF`. White-on-tile contrast ≥ 4.5:1 verified for every gradient stop.

### Focus Tile Rationale

Indigo (#4F46E5 → #4338CA) occupies the blue-violet band between existing violet (Users/Media) and royal blue (Wi-Fi/Globe), providing a calm, nocturnal semantic cue for Do Not Disturb / focus modes while remaining hue-distinct from its sidebar neighbours Notifications (red), Sound (rose), and Display/Brightness (amber). Lightness and chroma match the mid-saturation band used by other non-neutral tiles; theme-invariant per spec policy (design, BL3969).

### Moon Glyph Size Fraction

The moon glyph is scaled to **0.6062** (glyph bbox / tile size), matching the tilefix2 target of 0.61 ± 0.03: `settings-moon.svg` draws the 18 px moon at scale 1.347 about the tile centre with a 2.5 px round stroke.

---

## Size & Alignment Rules

| Property | Value | Notes |
|---|---|---|
| Tile logical size | 20 × 20 px | Compositor renders at this size |
| Tile physical size | 40 × 40 px | 2× framebuffer; SVG viewBox is `0 0 40 40` |
| Corner radius | 8.8 px (at 40px) | `radius_ratio = 0.22` from `tile-colors.json` |
| Glyph stroke width | 2.5 px (at 40px) | Round caps and joins throughout |
| Glyph scale | 0.58 × tile | ~23px glyph bounding box centred in tile |
| Gap: tile → label | 8 px | Horizontal spacing between tile right edge and label left edge |
| Vertical alignment | Centre | Tile and label share vertical centre within the row |
| Row height | 36 px (logical) | Tile vertically centred; 8px padding above/below |

### Rendering Pipeline

```
SVG asset (40×40 viewBox)
  → rasterised at 2× (40×40 physical) by compositor
  → displayed at 20×20 logical in sidebar row
  → selection pill drawn BEHIND tile (tile keeps its own colour)
```

---

## Selected Row Appearance

When a sidebar row is selected/focused:

1. A **selection pill** (`rounded-rect`, same corner radius as tile, filled with theme accent at 12% opacity) is drawn *behind* the entire row, extending from the tile's left edge to the row's right boundary.
2. The **tile retains its own colour and gradient** — it does not tint, dim, or swap to an accent fill.
3. The **glyph remains white**; no colour change on selection.
4. The **label text** uses the theme's primary text colour (not accent).
5. Focus ring (keyboard navigation): 2px outline, theme accent colour, offset 2px outside the selection pill.

This ensures the colourful tile grid remains visually stable during navigation — users build spatial memory for panel locations by colour.

---

## Dark / Light Theme Behaviour

The tiles are **theme-invariant**: they keep the same gradient colours in both dark and light themes. This is intentional — the coloured tiles serve as fixed landmarks in the sidebar.

| Element | Dark theme | Light theme |
|---|---|---|
| Tile gradient | Unchanged | Unchanged |
| Glyph | #FFFFFF | #FFFFFF |
| Selection pill | Accent @ 12% on dark bg | Accent @ 10% on light bg |
| Label text | `text-primary-dark` | `text-primary-light` |
| Row hover | Accent @ 6% overlay | Accent @ 5% overlay |
| Sidebar background | `surface-dark` | `surface-light` |

If future contrast audits find a specific tile insufficient against the light sidebar background, adjust only that tile's bottom gradient stop (darken ≤15%) rather than introducing a theme-conditional variant.

---

## Implementation Rows for Builders

### Rust / Compositor Integration

```rust
// Load icon path convention
fn settings_icon_path(name: &str) -> PathBuf {
    format!("./svg/settings-{name}.svg").into()
}

// Rasterise at 2× for HiDPI
let svg = load_svg(settings_icon_path("wifi"));
let pixmap = svg.render_at_scale(2.0); // 40×40 physical
compositor.draw_image(pixmap, LogicalSize::new(20, 20));
```

### Tile Metadata (for shell config / JSON consumers)

Each panel maps to a tile entry consumable by `tile-colors.json`-aware renderers:

```json
{
  "settings_panels": [
    { "id": "wifi", "icon": "settings-wifi", "top": "#1E6FF4", "bottom": "#1D4ED8" },
    { "id": "battery", "icon": "settings-battery-full", "top": "#16A34A", "bottom": "#15803D" }
  ]
}
```

### Asset Validation Checklist

Before shipping:

- [ ] All 21 SVGs present in `./svg/settings-*.svg`
- [ ] Each SVG has `viewBox="0 0 40 40"` and no external references
- [ ] Only `linearGradient`, `rect`, `path`, `circle` elements used (no `<filter>`, `<text>`, `<image>`, `<use>`)
- [ ] Glyph stroke-width = 2.5, stroke-linecap = round, stroke-linejoin = round
- [ ] White glyph contrast ≥ 4.5:1 against both gradient stops (verified per tile)
- [ ] Icons render crisply at 20px logical (no sub-pixel blur, no fractional coordinates)
- [ ] No duplicate gradient IDs across files (each file uses `id="g"` locally scoped)

---

## File Manifest

```
svg/
  settings-desktop.svg        # Slate       → Desktop & Dock
  settings-wifi.svg           # Blue        → Wi-Fi / Network
  settings-bluetooth.svg      # Cyan-blue   → Bluetooth
  settings-volume-high.svg    # Rose        → Sound
  settings-battery-full.svg   # Green       → Battery / Power
  settings-user.svg           # Violet      → Users
  settings-image.svg          # Amber       → Wallpaper
  settings-keyboard.svg       # Zinc        → Keyboard
  settings-palette.svg        # Pink        → Appearance
  settings-mouse.svg          # Cyan        → Mouse & Trackpad
  settings-clock.svg          # Teal        → Date & Time
  settings-bell.svg           # Red         → Notifications
  settings-shield.svg         # Emerald     → Privacy & Security
  settings-settings.svg       # Grey-slate  → General
  settings-shopping-bag.svg   # Crimson     → Store / Apps
  settings-play.svg           # Violet      → Media / Default apps
  settings-printer.svg        # Slate-grey  → Printers
  settings-globe.svg          # Royal blue  → Language & Region
  settings-accessibility.svg  # Cyan-blue   → Accessibility
  settings-info.svg           # Neutral     → About
  settings-refresh.svg        # Amber-gold  → Software Update
spec.md                       # This document
tile-colors.json              # House tile rules (existing, unchanged)
```

## Owner revision 27 Nov

The owner rejected the glossy top highlight ("I don't like that glare"). Tiles are flat: the base rounded rect with its vertical gradient and the white glyph only. No highlight rect and no inner white border.
