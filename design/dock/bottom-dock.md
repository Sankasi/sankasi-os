# Sankasi Bottom Dock

BL10123 · macOS-style Dock · solid, never glass

The Dock is a separate `zwlr_layer_shell_v1` client anchored to the bottom
edge. It is always visible: there is no auto-hide preference or reveal timer.
The surface has no exclusive zone while it is a floating pill, but the
compositor's maximized-window work area reserves the Dock's 88 logical-pixel
band so a maximized window never covers it.

## Geometry

The pill is centered horizontally, 12 logical px above the output bottom, with
a solid near-black body, 18 logical px radius, and 12 logical px horizontal
padding. Icons are 48 logical px (the size setting clamps to 32–72), with 8 px
gaps. Magnification is off by default. At scale 1, 1.5, and 2 all coordinates
are rounded in logical space before buffer scaling.

```
        [ Files ][ Terminal ][ Settings ][ Store ][ Browser ] | [ Downloads ][ Trash ]
                 48px icons · 8px gaps · running indicator dot below
```

Pinned apps precede the separator. Running applications follow the pinned
section and show a 6 px indicator dot. Downloads and Trash are always last.
Click launches or focuses. Secondary click opens Keep in Dock / Quit / Show in
Files. A drag reorders pinned entries; dragging a pinned item outside the pill
removes it after release.

## Settings and window interaction

Settings > Desktop & Dock exposes Position (Bottom, Left, Right) and Size
(32–72). It does not expose Auto-hide. The default is Bottom, 48 px. The top
bar retains launcher, app menu, tray, and clock; running app icons are not
duplicated there once the Dock is active.

At 1x and 2x the pill remains opaque and the icon raster is selected at the
output scale. No blur, translucency, or wallpaper sampling is used.
