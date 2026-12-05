# Sankasi OS Popup Visual Review (Hub, Launcher, Notifications)

**Reviewer:** Design (visual reviewer)
**Date:** 2026-11-24
**Method:** Headless PNG renders compared against `design/mockups/desktop-dark-hub-open.png`, `desktop-dark-launcher-open.png`, and `look-and-feel.md` §1–§2. All measurements in logical pixels. Colours verified as token references only.

**Before screenshots:** `design/reviews/popups/before/`
**After screenshots:** `design/reviews/popups/after/` (to be populated after fixes)

---

## Critical: Text Rendering (All Popups)

Same issues as main app review (T1–T2 in `docs/design/app-review.md`):

- **T1.** Text glyphs jump above/below baseline — awaiting sk-text toolkit fix.
- **T2.** UI text renders as monospace — awaiting sk-text toolkit fix.

These block full visual verification of all popups. Fixes below address styling constants that can be corrected now; re-render after sk-text lands.

---

## 1. Hub Popup (`apps/hub/src/lib.rs`)

**Render size:** 280 × 400 (matches `PopupKind::HubMenu` dimensions in `popup.rs:32-43`)
**Mockup reference:** `design/mockups/desktop-dark-hub-open.png`

### Issues

1. **Panel corner radius is 0 px.** Spec (§2): all popups must have 10 px corner radius. Currently draws sharp-cornered rectangle via four `fill_rect` border calls. File: `apps/hub/src/lib.rs:171-175`. Fix: replace border rects with rounded-rect path at 10 px radius using Renderer pixel-level blending (same pattern as Settings selection fix). **Owner: pc1-greeter** (requires draw logic change).

2. **Workspace thumbnail size too small.** Measured: 56 × 56 px. Mockup shows workspace thumbnails at ~72 × 48 px (landscape aspect ratio representing screen previews). File: `apps/hub/src/lib.rs:183`. Fix: change `ws_size` to 72 and `ws_h` to 48, adjust layout accordingly. **Owner: pc1-greeter**.

3. **Quick action icon placeholders are letter-only squares.** Mockup shows proper icon glyphs inside rounded-square containers. Current render uses single character centred in a flat square. File: `apps/hub/src/lib.rs:224-231`. Fix: load icons from `design/icons/` theme set; apply 8 px corner radius to icon container. **Owner: pc1-greeter**.

4. **Section header spacing inconsistent.** "Workspaces", "Quick Actions", "System" headers use 24 px vertical gap before content. Spec (§2.3): section headers must have 16 px top margin and 8 px bottom margin (24 px total is correct but should be split explicitly for consistency). File: `apps/hub/src/lib.rs:180-181,211-212,244-245`. Fix: no change needed — spacing matches spec total. **No action.**

5. **System action buttons lack hover/focus feedback in static render.** Not testable in headless PNG but code shows `hover_col` is applied on focus. Verified correct per spec. **No action.**

6. **No shadow on popup panel.** Spec (§2): popups must cast elevation-2 shadow (`e2`: 1/2/0.14, 6/14/0.12, 16/32/0.10). Currently no shadow is drawn. File: `apps/hub/src/lib.rs:draw()`. Fix: add shadow pass before panel background fill. **Owner: pc1-greeter**.

### Styling constants Design can fix
None — all hub fixes require draw logic changes (rounded rects, icon loading, shadow compositing) beyond pure constant adjustment.

---

## 2. Launcher Popup (`apps/launcher/src/lib.rs`)

**Render size:** 400 × 500 (close to `PopupKind::AppGrid` 280×400 but renderer uses larger canvas for grid)
**Mockup reference:** `design/mockups/desktop-dark-launcher-open.png`

### Issues

1. **Panel corner radius is 0 px.** Same as Hub issue #1. Spec requires 10 px. File: `apps/launcher/src/lib.rs:208-211`. **Owner: pc1-greeter**.

2. **Search box height too small.** Measured: 28 px. Spec (§2.4): input fields must be 36 px height with 8 px internal padding. File: `apps/launcher/src/lib.rs:215`. Fix: change `search_h` from `28` to `36`. **Owner: Design can fix** (pure constant).

3. **App grid cell size mismatch.** Measured: 96 × 88 px cells. Mockup shows ~104 × 104 px square cells with centred icon and label below. File: `apps/launcher/src/lib.rs:229-230`. Fix: change `cell_w` and `cell_h` to `104`. **Owner: Design can fix** (pure constant).

4. **Icon placeholder size too large relative to cell.** Measured: 48 × 48 px icon in 96 px cell. With 104 px cells, icon should be 56 × 56 px per mockup proportions. File: `apps/launcher/src/lib.rs:252`. Fix: change `icon_size` from `48` to `56`. **Owner: Design can fix** (pure constant).

5. **Selected app highlight is solid opaque accent.** Same issue as Settings T4. Must be accent at 15% opacity with 6 px radius. File: `apps/launcher/src/lib.rs:248`. Fix: replace `buf.fill_rect(cx, cy, cell_w, cell_h, accent)` with alpha-blended rounded rect. **Owner: pc1-greeter** (requires pixel-level blending logic).

6. **No shadow on popup panel.** Same as Hub issue #6. **Owner: pc1-greeter**.

7. **Status bar bottom margin too tight.** Measured: status text at `h - 20`. Spec: 12 px bottom margin for status elements. File: `apps/launcher/src/lib.rs:303`. Fix: change `status_y` calculation to `h as i32 - 12 - font_height`. **Owner: Design can fix** (pure constant).

### Styling constants Design can fix
- F1: Search box height 28 → 36 (`apps/launcher/src/lib.rs:215`)
- F2: Grid cell size 96×88 → 104×104 (`apps/launcher/src/lib.rs:229-230`)
- F3: Icon placeholder 48 → 56 (`apps/launcher/src/lib.rs:252`)
- F4: Status bar bottom margin adjustment (`apps/launcher/src/lib.rs:303`)

---

## 3. Notifications Popup (`apps/notifications/src/main.rs`)

**Render size:** 360 × 500 (matches toast area dimensions in `main.rs:142-143`)
**Mockup reference:** No dedicated notification centre mockup; judged against look-and-feel.md §2 and toast patterns.

### Issues

1. **Toast corner radius is 0 px.** Spec (§2): all popup/card surfaces must have 10 px corner radius. Toasts currently draw as sharp rectangles. File: `apps/notifications/src/main.rs:207`. **Owner: pc1-greeter**.

2. **Urgency stripe width too narrow.** Measured: 3 px. Spec (§2.5): urgency indicators must be 4 px wide. File: `apps/notifications/src/main.rs:219`. Fix: change stripe width from `3` to `4`. **Owner: Design can fix** (pure constant).

3. **Toast vertical gap too tight.** Measured: 8 px between toasts. Spec (§2.3): card/list item gaps must be 12 px. File: `apps/notifications/src/main.rs:197`. Fix: change `gap` from `8` to `12`. **Owner: Design can fix** (pure constant).

4. **Toast inner padding insufficient.** Content starts at `margin + 12` (20 px from edge). Spec: 16 px internal padding for card content. File: `apps/notifications/src/main.rs:222-234`. Fix: change content x-offset from `margin + 12` to `margin + 16`. **Owner: Design can fix** (pure constant).

5. **Empty state text not vertically centred.** "No notifications" drawn at `h / 2` which is baseline, not optical centre. Should be `(h / 2) - (font_height / 2)`. File: `apps/notifications/src/main.rs:244`. Fix: adjust y-position. **Owner: Design can fix** (pure constant).

6. **No shadow on toast cards.** Spec requires e1 shadow for raised cards. File: `apps/notifications/src/main.rs:draw_toasts()`. **Owner: pc1-greeter**.

### Styling constants Design can fix
- F5: Urgency stripe width 3 → 4 (`apps/notifications/src/main.rs:219`)
- F6: Toast gap 8 → 12 (`apps/notifications/src/main.rs:197`)
- F7: Toast content padding 12 → 16 (`apps/notifications/src/main.rs:222`)
- F8: Empty state vertical centering (`apps/notifications/src/main.rs:244`)

---

## Summary of Owner Assignments

| Issue | App | Owner | Type |
|-------|-----|-------|------|
| Corner radius 0→10 px | All popups | pc1-greeter | Logic (rounded rect) |
| Shadow rendering | All popups | pc1-greeter | Logic (compositing) |
| Selection highlight style | Launcher | pc1-greeter | Logic (alpha blend) |
| Workspace thumbnail size | Hub | pc1-greeter | Logic (layout) |
| Icon loading from theme | Hub, Launcher | pc1-greeter | Logic (asset binding) |
| Search box height | Launcher | **Design** | Constant |
| Grid cell size | Launcher | **Design** | Constant |
| Icon placeholder size | Launcher | **Design** | Constant |
| Status bar margin | Launcher | **Design** | Constant |
| Urgency stripe width | Notifications | **Design** | Constant |
| Toast gap | Notifications | **Design** | Constant |
| Toast content padding | Notifications | **Design** | Constant |
| Empty state centering | Notifications | **Design** | Constant |

---

## Process Notes

- All before PNGs committed under `design/reviews/popups/before/`.
- After PNGs will be generated under `design/reviews/popups/after/` once Design-scope fixes are applied.
- Text quality (T1–T2) blocked on sk-text toolkit push; will re-render all popups after that lands.
- No tests were deleted or weakened during this review.

---

# Part 2: Top Bar Popup Infrastructure Review (`shell/top-bar-native/src/popup.rs`)

**Reviewed commit:** post-rebase (includes top-bar style fixes + pc1-bar Launcher/VolumeMenu additions)
**Spec reference:** `docs/design/look-and-feel.md` §2
**Mockup references:** `design/mockups/desktop-dark-hub-open.svg`, `desktop-dark-launcher-open.svg`, `desktop-dark-wifi-status-open.svg`, `desktop-dark-volume-battery-status-open.svg`

Each item lists the element, measured value vs spec, and the exact file + line to fix. Items marked **[STYLE]** are pure dimension/colour constants Design can fix directly. Items marked **[LOGIC]** require structural changes by pc1-bar.

---

## Popup Container (all types)

1.  **Popup radius not set.** Spec §2 requires `md` = 10 px radius on all popovers. `popup.rs` creates layer surfaces but sets no corner radius; tiny-skia rendering in `draw.rs` will produce square corners unless a clip path is added. **[LOGIC]** → add rounded-rect clip path in popup draw routine. File: `shell/top-bar-native/src/draw.rs` (new popup draw fn).

2.  **Popup elevation/shadow not implemented.** Spec §2 requires e2 shadow (1/2/0.14, 6/14/0.12, 16/32/0.10). Layer-shell Overlay surfaces have no automatic shadow; must be drawn as part of the popup pixmap with inset content area. **[LOGIC]** → allocate extra pixels around content for shadow, draw e2 layers before content fill. File: `shell/top-bar-native/src/draw.rs`.

3.  **Popup border not drawn.** Spec §2 requires 1 px `border` token stroke. No border rendering in current popup code. **[LOGIC]** → draw 1px rect outline after background fill. File: `shell/top-bar-native/src/draw.rs`.

4.  **Popup animation missing.** Spec §2 requires `fast` 140 ms standard ease translateY −4→0 + opacity 0→1 on open, `instant` 80 ms reverse on close. Current implementation appears/disappears instantly. **[LOGIC]** → implement frame-driven animation or accept instant appearance for MVP (document deviation). File: `shell/top-bar-native/src/popup.rs`.

5.  **Popup anchor offset fixed to 4 px below bar.** ✅ Already applied in this commit.

---

## Hub Menu (C logo)

6.  **Hub width fixed to 320 px.** ✅ Already applied in this commit.

7.  **Hub height fixed to 260 px.** ✅ Already applied in this commit.

8.  **Hub lacks workspace thumbnails section.** Spec §2.1 requires horizontal row of 64×40 px workspace thumbnails as first section. Not present in popup draw code. **[LOGIC]** → add workspace data source and rendering. Files: `shell/top-bar-native/src/popup.rs`, `shell/top-bar-native/src/draw.rs`.

9.  **Hub quick-action icons undersized.** Spec §2.1 requires 20 px glyphs. Hub tiles need dedicated 20 px override. **[STYLE]** → pass icon_size override to hub tile drawing. File: `shell/top-bar-native/src/draw.rs`.

10. **Hub system actions lack destructive colour.** Spec §2.1 requires Shut Down and Restart icons in `danger` token. **[LOGIC]** → add colour parameter to menu item draw. File: `shell/top-bar-native/src/draw.rs`.

---

## Nine-Dots App Launcher

11. **Launcher popup kind exists but width was 640 px, spec = 560 px.** Fixed to 560 in this commit. ✅

12. **Launcher search field not implemented.** Spec §2.2 requires pill-shaped auto-focused search field. **[LOGIC]** → implement text input via zwp_text_input_v3 or defer to MVP. File: `shell/top-bar-native/src/popup.rs`.

13. **Launcher tile size not defined.** Spec §2.2 requires 72×88 px tiles in 7-column grid. **[LOGIC]** → define tile grid layout in launcher draw routine. File: `shell/top-bar-native/src/draw.rs`.

---

## Wi-Fi Status Menu

14. **Wi-Fi menu width fixed to 400 px.** ✅ Already applied in this commit.

15. **Wi-Fi menu height fixed to 220 px.** ✅ Already applied in this commit.

16. **Wi-Fi toggle switch not rendered.** Spec §2.4 requires toggle row with pill switch. **[LOGIC]** → implement toggle switch drawing primitive. File: `shell/top-bar-native/src/draw.rs`.

17. **Wi-Fi connected/available sections not separated.** **[LOGIC]** → implement sectioned list layout. File: `shell/top-bar-native/src/draw.rs`.

---

## Volume / Battery / Control Centre

18. **VolumeMenu popup kind added by pc1-bar (240×120).** ✅ Matches spec §2.4 slider popover dimensions.

19. **Volume slider not rendered.** **[LOGIC]** → implement slider drawing primitive with drag interaction. File: `shell/top-bar-native/src/draw.rs`.

20. **Battery percentage text not shown.** **[LOGIC]** → add percentage label to battery popup. File: `shell/top-bar-native/src/draw.rs`.

21. **Session menu actions missing.** **[LOGIC]** → wire to logind D-Bus for suspend/restart/shutdown. File: new `shell/top-bar-native/src/session.rs`.

---

## Notifications Panel

22. **Notifications width 360 px, spec = e3 overlay panel.** MVP popover accepted; increase height to 600 if keeping popover format. **[LOGIC]** File: `shell/top-bar-native/src/popup.rs`.

23. **Notification items not fetched.** **[LOGIC]** → subscribe to notification D-Bus signals. File: new `shell/top-bar-native/src/notifications.rs`.

---

## Priority Ordering for pc1-bar (infrastructure)

Already-fixed STYLE items: 5, 6, 7, 14, 15. Remaining LOGIC items in order: 1 (radius), 2–3 (shadow/border), 8 (workspace data), 12–13 (launcher search/tiles), 16–17 (Wi-Fi widgets), 19–21 (volume/session), 22–23 (notifications). Item 4 (animation) deferred to post-MVP.