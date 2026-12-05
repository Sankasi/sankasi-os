# Unauidited Apps UX Spec — 2 Dec 2026

Owner goal: premium macOS-level polish, colourful flat icons everywhere (no gloss).
Specs: look-and-feel.md, dark-elevation addendum 4 (cards = page_Y + 0.028 linear,
text canvases ≤ 0.012 Y), palette-addendum-1.md (14-hue tiles, white glyph ≥ 3:1),
§9 motion tokens only. All checks at 900×508 scale 2. No items from ux-audit-2dec.md.

## Calculator
CLI-only REPL; no GUI exists. Needs full `sankasi_appui` frontend before any
visual spec applies. Out of scope for this pass; file as BL-new.

WORK: apps/calculator — Scaffold GUI shell with empty-state cyan tile icon and "Enter an expression" headline 13/20 w600; defer to new ticket.

## Calendar
Search empty state uses title3 (18 px) with no icon. Mini-calendar cells lack
keyboard focus rings. Event chips use hardcoded alpha instead of relative lift.

WORK: apps/calendar/src/ui.rs:383 — Replace title3 empty text with headline 13/20 w600 "No events found" plus indigo 24×24 search tile icon centred 8 px above.
WORK: apps/calendar/src/ui.rs:432 — Draw 2 px focus_ring inset on mini-calendar cells; radius = cell_radius − 2, min 2 px.
WORK: apps/calendar/src/ui.rs:524 — Replace rrect_a alpha 0.2 chip fill with page_Y + 0.028 relative lift via elevation API.

## Camera
Shutter ring uses generic accent instead of magenta hue. Thumbnail shadow is
hardcoded black 20 % alpha. Recording dot may not map to coral.

WORK: apps/camera/src/ui.rs:541 — Map shutter outer ring to magenta hue (#EB72B8/#DC6AAC); keep white inner disc.
WORK: apps/camera/src/ui.rs:628 — Replace [0,0,0] 0.2 shadow with e1 dark-shadow (contact 1/2/0.18, ambient 4/12/0.16).
WORK: apps/camera/src/ui.rs:586 — Verify danger token resolves to coral (#E87D6E); if not, bind recording dot to coral explicitly.

## Clock
Timer cards use stroke border, no elevation. Lap list has zebra striping that
conflicts with hover-only rule. Alarm errors lack actionable copy pattern.

WORK: apps/clock/src/ui.rs:477 — Replace stroke() card with page_Y + 0.028 lift; remove 1 px border outline.
WORK: apps/clock/src/ui.rs:561 — Remove alternating row fill; apply hover token only on pointer-over row.
WORK: apps/clock/src/ui.rs:682 — Enforce error strings match "{Problem}. {Action}." pattern in validator.

## Document Viewer
Thumbnail scroll uses 150 ms ease-out (non-standard). Placeholder tiles lack
blue hue mapping per files/documents category.

WORK: apps/document-viewer/src/thumbnails.rs:30 — Change SCROLL_DURATION_MS 150→140; replace ease-out quad with cubic-bezier(0.2,0.8,0.2,1).
WORK: apps/document-viewer/src/thumbnails.rs — Render placeholder as blue (#5B9CFC/#5592EC) vertical gradient tile, white page-number glyph.

## Image Viewer
Print checkbox hit target 18×18 (below 28). Empty state uses mono picture_icon.
Focus ring radius formula hardcodes 6/10 instead of element_radius − 2.

WORK: apps/image-viewer/src/ui.rs:839 — Expand print checkbox hit rect to 28×28; visual box centred inside.
WORK: apps/image-viewer/src/ui.rs:1033 — Replace mono picture_icon with rose (#E57C8F/#D67485) 48×48 tile, white glyph.
WORK: apps/image-viewer/src/ui.rs:554 — Focus ring radius = element_render_radius − 2.0, clamped min 2.0.

## Maps
Search icon and offline button are monochrome. Attribution overlay uses
surface_elevated instead of popover glass. Toast dismiss has no animation.

WORK: apps/maps/src/ui.rs:685 — Search leading icon: sky (#4A9FF5/#4594E5) 18×18 tile, white glyph.
WORK: apps/maps/src/ui.rs:1199 — Attribution: material.popover glass (blur 18, sat 0.95, α 0.68) + e2 lift +0.042.
WORK: apps/maps/src/ui.rs:223 — Add toast dismiss fade: opacity 1→0 over fast 140 ms standard ease.

## Media Player
No UI code exists at all. Fullscreen crossfade is 200 ms (not a §9 token).
Cursor reveal/hide has no transition animation.

WORK: apps/media-player/src/ui.rs — Create UI layer: tangerine empty-state tile, "No media open" body 13/18, "Open file…" headline 13/20 w600 button ≥28×28.
WORK: apps/media-player/src/fullscreen.rs:12 — CROSSFADE_DURATION_MS 200→220 (base); standard ease.
WORK: apps/media-player/src/fullscreen.rs — Cursor visibility fade: fast 140 ms standard ease opacity transition.

## Music
Empty state draws mono glyph in text_tertiary instead of tangerine tile. Pressed
state uses ad-hoc mix instead of selected token. Sidebar rows borderline 28 px.

WORK: apps/music/src/ui.rs:1096 — Empty state: tangerine (#D28B59/#C48253) 64×64 tile, white note-double glyph, ≥3:1 contrast.
WORK: apps/music/src/ui.rs:692 — Pressed fill: tok(theme,"selected") snap on pointer-down, instant 80 ms; remove mix().
WORK: apps/music/src/ui.rs:28 — Sidebar ROW 28→32 or expand invisible hit rect to guarantee ≥28 px per item.

## Photos
Print dialog checkbox 18×18, paper buttons 22 px tall. Share sheet and cards use
fixed elevation level integers instead of page_Y + 0.028.

WORK: apps/photos/src/ui.rs:981 — Print checkbox cb_size 18→28; paper-size btn height 22→28.
WORK: apps/photos/src/ui.rs:1032 — Replace elevation::shadow(level=2) with page_Y + 0.028 relative lift for share sheet.

## System Monitor
Performance cards draw flat on surface with no elevation. Disabled End Process
uses mix() not 40 % opacity; focus ring still drawn when disabled. Tab focus
ring radius equals element radius instead of element_radius − 2.

WORK: apps/system-monitor/src/ui.rs:548 — draw_card: apply page_Y + 0.028 lift to card fill; remove flat-on-surface draw.
WORK: apps/system-monitor/src/ui.rs:384 — Disabled: render normal colours at 40 % alpha; suppress focus ring when !enabled.
WORK: apps/system-monitor/src/ui.rs:328 — Tab focus ring radius 10→8 (element_radius − 2).

## Text
Find/replace nav buttons 24×24 (below 28). Canvas bg uses page token, not
Obsidian. No empty state for untitled documents.

WORK: apps/text/src/find_replace.rs — NAV_BTN_SIZE 24→28; adjust BAR_H_COLLAPSED to maintain centring.
WORK: apps/text/src/app.rs:1246 — Canvas fill: window_canvas token (Y ≤ 0.012 dark); fallback [3,3,3] sRGB.
WORK: apps/text/src/app.rs:1243 — Empty doc: cyan 48×48 tile + "Start typing or open a file" headline 13/20 w600; fade slow 360 ms.

## Weather
Hourly cards use mix(panel,fg,0.07) instead of page_Y + 0.028. Retry and
Add-location buttons use radius 8 (invalid). Error/empty states lack icons.

WORK: apps/weather/src/ui.rs:102 — Replace elevated() mix with page_Y + 0.028 relative lift per card.
WORK: apps/weather/src/ui.rs:396,406 — Button radius 8→6 (sm) for retry and Add-location.
WORK: apps/weather/src/ui.rs:384 — Network error: coral (#E87D6E/#D97566) 24×24 tile icon above error text.

## Help
Category icons are emoji chars, not gradient tiles. Search-empty and no-selection
placeholders have no icons. Feedback link has no disabled rendering path.

WORK: apps/help/src/lib.rs:1016 — Replace emoji squares with 24×24 hue-mapped tiles: Getting Started=sky, Apps=violet, Settings=slate, A11y=teal, Troubleshoot=coral.
WORK: apps/help/src/lib.rs:1094,1232 — Add cyan search tile above "No matching topics"; blue document tile above "Select a topic".
WORK: apps/help/src/lib.rs:1241 — Disabled feedback link: render at 40 % opacity of text_action; remove hit rect.

## Logs Viewer
All toolbar icons are mono blits. Empty/error states lack icons and actionable
copy. Priority segments use flat accent instead of coral gradient.

WORK: apps/logs-viewer/src/ui.rs:282 — Replace Self::icon() with hue_icon(); map search=cyan, lock=slate, play=lime, download=blue, x=coral.
WORK: apps/logs-viewer/src/ui.rs:509 — Empty: cyan search tile + text. Error: coral alert tile + "Retry" button ≥28×28 headline 13/20 w600.
WORK: apps/logs-viewer/src/ui.rs:337 — Active priority segment: coral vertical gradient fill replacing flat accent.

## Screenshot
Headless-only; zero draw/render functions outside tests. Needs complete UI layer
before any visual spec can apply.

WORK: apps/screenshot/src/main.rs — Build capture UI: rose mode-selector tiles 28×28, amber delay icon, coral countdown, lime/coral success/error toast tiles.

## Welcome
Disabled buttons substitute muted colour instead of 40 % opacity of normal. Step
label formats "1 of 9" not "Step 1 of 9". Accent swatches are flat fills.

WORK: apps/welcome/src/lib.rs:1560,1586 — Disabled Back/Next: render normal fill+text at 40 % alpha; no hover/focus ring.
WORK: apps/welcome/src/lib.rs:2487 — Format string: "Step {} of {}" (add "Step " prefix).
WORK: apps/welcome/src/lib.rs:1774 — Accent swatches: 14-hue vertical gradient tiles; selected gets 2 px focus_ring inset.