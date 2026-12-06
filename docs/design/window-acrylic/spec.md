# Design v7 — bright wallpaper acrylic

v7 replaces the neutral grey frost with luminous, saturated wallpaper acrylic. Files, the rear Preview window, top bar, dock and View options popover all sample the same screen-aligned backdrop. The wallpaper is an original vector Sankasi folded bloom, in Azure and pastel Daylight variants. The original Sankasi folder, document, picture and music glyphs come from `glass-mock.svg`; the dock uses Sankasi names and simple native glyphs throughout.

The owner frost photograph supplies the fine-grain and soft-cloudiness direction. Its grey colour and v6’s 0.8% wallpaper transmission are superseded. The Windows 11 brightness direction is interpreted from the owner’s supplied description; this is not a pixel comparison with a supplied Start menu image.

## v7 material tokens

| Token | Azure / dark | Daylight / light |
|---|---|---|
| Backdrop | Original blue Sankasi bloom | Original pastel cyan / lilac Sankasi bloom |
| Blur | Gaussian σ36 native px | Gaussian σ36 native px |
| Saturation | 1.6×, before tint and luminosity lift | 1.6×, before tint and luminosity lift |
| Wallpaper contribution | 60% saturated blurred wallpaper | 66% saturated blurred wallpaper |
| Acrylic tint | 40% RGB (27, 82, 186) | 34% RGB (184, 214, 250) |
| Luminosity lift | Mix result with 10% white | Mix result with 12% white |
| Azure hue pull | Blue channel at least 1.70× green before luminance limiting | None; preserve pastel wallpaper hues |
| Luminosity protection | Scale linear RGB together above relative luminance .170, preserving the resulting chromaticity | No upper limit needed with dark text |
| Soft clouds | Seed 23, 48 × 28 monochrome noise field, bicubic enlargement, σ24 px; gain .075 | Same; gain .055 |
| Acrylic grain | Independent seed 42, monochrome, 1 native px, σ .85 / 255 | Same |
| Primary and secondary text | #FFFFFF, full opacity | #102C50, full opacity |
| Dense text backing | Sidebar #061F5C at 18% | Sidebar #21518C at 10% |
| Selected row | #061D69 at 16%; sidebar 15% | #3673C8 at 14% |
| Popover selection | #061D69 at 14% | #3673C8 at 14% |
| Footer | #061F5C at 22% | #21518C at 12% |
| Footer height | Files 36 px; Preview 40 px; popover 48 px | Same |
| Separators | White at 16% | #102C50 at 16% |
| Rim | 1 px white at 64%, centred on a half-pixel inset | 1 px white at 78%, same inset |
| Corners | 16 px on windows, dock and popover | Same |
| Shadow | #021337 at 40%, y +12 px, σ18 px | #021337 at 22%, same geometry |
| Gloss band | None | None |

The luminosity treatment is implemented as a deterministic baked backdrop: blur → saturation → wallpaper/tint mix → white luminosity lift → cloud field → hue-preserving linear-light luminance cap (Azure) → monochrome grain. This is the raster equivalent used for this mockup, rather than a CSS `mix-blend-mode: luminosity` operation. All five surfaces reuse that backdrop at their actual desktop coordinates; they do not use unrelated flat gradients. Rounded shapes clip the backdrop, and footer and sidebar tints sit above it. Wallpaper folds remain softly perceptible through the windows.

## Colour and contrast verification

Native-pixel samples of the final acrylic, before local sidebar/footer/selection overlays:

| Screen point | Azure | Daylight |
|---|---|---|
| 310, 260 | #2750B8 | #C7DCFF |
| 550, 330 | #2174CF | #BBE2FF |
| 800, 500 | #2172D0 | #C8DFFE |
| 1300, 750 | #1D72D2 | #CFE4FB |
| 1500, 100 | #1F6AE2 | #BDD6FA |

WCAG relative luminance uses linearized sRGB. Across every pixel of the full-screen material, including grain, white text has a minimum **4.55:1** contrast in Azure; the median is **4.85:1**. Daylight’s #102C50 text has a minimum **9.04:1** against the base material. Azure local fills only darken the text background. For Daylight, even conservatively combining the strongest local dark fills retains more than 4.5:1 contrast. Text is fully opaque. These ratios describe the foreground/background colours, not antialiased edge pixels; coloured decorative app artwork is separate from text.

## Render review

Both themes were rendered and opened at 1920 × 1080. Pass 1 established the shared material, grain, bloom, popover and rim, but Azure leaned too cyan and its white selection fills weakened contrast. Pass 2 pulled the material toward azure and changed selected rows to darker local blue. Both final compositions were opened again to check brightness, colour transmission, readable text, footer separation and the absence of a gloss band. A final small icon correction separates the Files folder colour from its dock tile.

Pass 1 images are preserved in `v7-iterations/`. The previous specification is preserved as `spec-v6.md`.

## Artifacts and reproduction

- `glass-mock-v7.png`: Azure, 1920 × 1080.
- `glass-mock-v7-light.png`: Daylight, 1920 × 1080.
- Matching `.svg` files: self-contained composition, editable text and vectors, embedded baked wallpaper and acrylic.
- `wallpaper-v7.svg` / `wallpaper-v7-light.svg`: editable original bloom artwork.
- `build-glass-v7.py`: deterministic source; Pillow, NumPy and `rsvg-convert` required.

```sh
python3 build-glass-v7.py
```

## Compositor implementation notes (BL4411, builder A4)

Rulings of the coordinator and the owner reference (macOS Tahoe call window) that supersede or extend the table above for WINDOWS:

- **Corner radius 22 px** for windows (between this spec's 16 and the owner's macOS reference of about 28). `windows::WINDOW_RADIUS` is `window_acrylic::CORNER_RADIUS`. Dock and popover keep 16.
- **One pane.** The compositor's title bar is part of the same acrylic as the body: no tint and no blur of its own, the acrylic lies under the title, the controls and the body as one continuous pane. The body shows it where the app leaves its pixels translucent (toolkit BL4412); a window whose body is opaque still gets the acrylic as its title bar.
- **The backdrop is everything behind the window**, the windows under it as well as the wallpaper (owner reference), blurred at half resolution with sigma 36 native px. The wallpaper's brightness and tint carry through whenever the wallpaper is what lies behind. The blur is made once per window and kept while what is behind it and its place are unchanged.
- **Daylight luminance floor (added by BL4411, not in the table above).** Azure caps the relative luminance of the material at .170 so white text keeps 4.5:1 over any wallpaper. Daylight had no such guard: over a dark wallpaper the material fell to 2.7:1 for #102C50 text. The compositor lifts Daylight toward white, in linear light, to relative luminance .47 where the material falls below it (the spec's pastel wallpaper is above it everywhere, so the mock is unchanged); #102C50 then keeps 7:1.
- **Inactive windows** move 45% toward the solid fallback (more opaque). **Reduce transparency** is that solid fallback for every window: the tint lifted, a flat colour of the same hue.
- The shadow tokens are left as the theme has them (ruling 4); windows with a frosted sidebar declared through the vibrancy protocol keep the vibrancy material until their app is migrated.

### v7 clear-glass tokens (BL4411, owner's pick of variant C, 4 Dec): these replace the table above for windows

The first v7 values read as "bluish, not glassy". the maintainers chose the clearest of three variants. Windows now use: saturation 1.30x; wallpaper 88% / tint 12% (Azure RGB (27, 82, 186), Daylight (184, 214, 250)); white lift 8%; blur radius 18 (a half-size box of about 8, so shapes behind stay recognisable); soft clouds gain .0375 (Azure) / .0275 (Daylight); no Azure hue pull; Azure luminance cap .30 (white text is 3.0:1 at the very brightest; the text halo below adds the rest), Daylight floor .47 kept; 1 px rim white at 95%; a light catch along the top edge (white up to 65%, fading over 7 px); a faint bright band inside the edge (white up to 16%, 12 px); toolkit cards are the navy at 8% (subtle glass). The Reduce transparency fallback is the tint lifted 10% toward white. Corners 22 px, shadow tokens unchanged.

**Text halo (BL4411, coordinator ruling).** White ink on the glass has a soft dark halo laid under it by the app (toolkit `vibrancy::text_halo`: the light ink shifted 1 px down, blurred about 3 px, black at 40%, under the frame only where it is not already opaque), so the glass is not dimmed for readability. Measured over `fjord.jpg` with Settings (the contrast of the white ink against what lies directly behind it, glass and halo): minimum 3.1:1, 10th percentile 3.55:1, median 4.2:1 at the .30 cap. Dense text (lists, body text) stays on the subtle card backing.

### Thick frost (BL4418, design review 4 Dec 17:31 on the test laptop; design approved): these replace the clear-glass tokens for windows

The owner: "with frosted glass i dont want to see transparent desktop. make it thicker." Windows are now a thick, neutral frost, like macOS window chrome or the Windows 11 Mica/Acrylic panes: what lies behind reads only as soft colour, never as shapes, edges, text or icons. Design (Reviewer, agent runner down) rejected a first candidate (wallpaper 40%, blur 54) as still showing terrain masses, and approved these values over fjord.jpg with a Files window and its text behind Settings, dark and light, GPU and CPU (renders and verdicts: `/srv/sankasi/design-review/thick-glass-0040/`).

| Token | Azure / dark | Daylight / light |
|---|---|---|
| Saturation | 1.00 (none) | 1.00 |
| Wallpaper (what is behind) | 18% | 18% |
| Tint | 82% RGB (28, 32, 40) | 82% RGB (244, 246, 250) |
| White lift | 2% | 2% |
| Blur radius | 60 native px, made at 1/4 resolution | Same |
| Soft clouds gain | .005 | .005 |
| Luminance cap | .18 (white text at least 4.57:1 over anything) | none |
| Luminance floor | none | .47 (#102C50 text at least 7:1) |
| Rim | 1 px white at 20% (a restrained edge); BL4438: 4% on dark (design 5 Dec) | 1 px white at 20% |
| Top light catch, inner bright band | none | none |
| Corners, shadow | 22 px; #021337 at 40%, y +12, sigma 18 (unchanged) | 22 px; #021337 at 22% (unchanged) |

**Edge.** Design weighed its 17:39 the test machine review ("replace the luminous rim with a restrained edge and soft layered elevation") against the owner's earlier bright rim and chose the restrained edge: 1 px white at 20%, no catch, no inner band. Window separation is kept by the frost's tone and the unchanged shadow (no shadow change in BL4418).

**Cost.** The wide blur is made at a quarter of the pixels (GPU `Scene::blur_scene_down`, CPU `glass::blurred_region_down`, `window_acrylic::BLUR_DOWNSAMPLE` = 4): per native pixel its box passes read fewer texels than the 18 px half-resolution blur they replace, so the Intel UHD 620 budget is kept. Other glass (bar, popovers, vibrancy) keeps its half-resolution blur.

**Text halo.** With the .18 cap, white text keeps 4.5:1 on the material alone; the halo the apps lay under white ink (toolkit `vibrancy::text_halo`) is no longer needed for contrast and can be removed in the apps (not part of this compositor change).

### Visible glass (BL4477, design review 5 Dec on the test laptop; design approved): these replace two of the thick-frost values

The owner, on the test laptop in the light theme over a warm, busy wallpaper: "but where is glassy window?" At 18% the frost read as white paper. The middle ground: what lies behind shows through clearly as soft, blurred shapes and colour (it reads as glass), but no text, icon or edge behind is legible. Design (Reviewer) chose candidate 2 for both themes over fjord.jpg with Files behind Settings, GPU and CPU (renders and verdict: `/srv/sankasi/design-review/visible-glass-bl4477/`):

| Token | Azure / dark | Daylight / light |
|---|---|---|
| Saturation | 1.15 | 1.15 |
| Wallpaper (what is behind) | 38% | 38% |
| Tint | 62% RGB (28, 32, 40) | 62% RGB (244, 246, 250) |

The dark luminance cap is .15 (with more of the backdrop through, .18 let white text fall to 4.45:1 over the brightest desktops); white text keeps 4.5:1. The light luminance floor is .35 (#102C50 text at least 5.3:1): at .47 it flattened the backdrop's midtones back into paper. Everything else in the thick-frost table stays (lift 2%, blur 60 px at 1/4 resolution, clouds .005; rim, corners, shadow).

**Legibility rule (coordinator ruling, 5 Dec).** The owner's request supersedes BL4418's "nothing behind legible": shapes and colour show through as a soft blur, but no text or fine edge behind is legible. Tests: a page of text behind leaves under 1.05:1 of local contrast in any 16 px patch; a hard edge behind changes under 5% of luminance over any 8 px.

### Design rulings, 5 Dec (BL4415; renders and verdict: `/srv/sankasi/design-review/bl4415-design-0421/`)

**Tiled title bars.** Side-by-side tiled windows share one fully opaque, 1 logical px divider. Its RGB is [48,54,64] for dark glass, [63,66,74] for the dark opaque fallback, and [232,235,240] for both light modes. Reduce transparency and Increase contrast use the opaque fallback. The divider differs from each adjacent title bar by an absolute RGB channel-difference sum of at least 30 (the earlier chrome's "at least 60" is replaced); for backdrop variation it is adjusted only as far as needed to keep that separation. (Implemented: `window_acrylic::TILED_DIVIDER_DARK_SOLID`, test `bl4415_tiled_title_bars_keep_a_visible_shared_edge_over_the_acrylic`.)

**Active window perimeter.** The acrylic does not relax BL4139's limit: the final edge luminance must not exceed the local interior luminance beside it by more than 0.010 of relative Y (linearized sRGB, 0.2126 / 0.7152 / 0.0722), after ring, rim and anti-aliasing, corners included. One perimeter treatment, including along glass title bars above opaque clients: the nominal 20% white rim is the maximum and is reduced to meet the limit, and it never stacks with the edge ring. For the dark reference surfaces the edge is white at 4% effective encoded-sRGB alpha over the local inside surface (title bar [31,34,41] -> [40,43,50], page [19,25,35] -> [28,34,44]). Windows with an opaque body get the rim along their exposed glass title-bar boundary, replacing the ring there. The line under the title bar is an internal separator, outside the perimeter limit. (Measured before this ruling: +0.0146 Y over the title bar, from the bar's own 1 px inner top highlight and the edge ring; the rim was drawn only for glass bodies.)

**Implemented (BL4438).** Dark rim token 4% (light keeps 20%). A dark window with an acrylic title bar (not under Increase contrast, which keeps the ring) has no edge ring and no bar highlight; its rim goes round the whole window over its own finished pixels: round a glass body as before, and for an opaque body along the glass title bar and down the sides, replacing the ring (page [19,25,35] -> [28,34,44], bar [31,34,41] -> [40,43,50], GPU = CPU). The bar's inner top highlight is off under the acrylic in both looks (no light catch). Measured on the two-windows screen: perimeter peaks 0.0062 (sides, bottom) and 0.0083-0.0085 (title bar) of Y, under the 0.010 limit (bl4438_the_active_window_perimeter_with_the_acrylic_stays_a_faint_contact_line).
