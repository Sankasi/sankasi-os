# Sankasi OS — Keyboard Shortcuts Spec (Windows-Aligned)

**Design decision, 1 Dec 2026:** Sankasi OS follows **Windows keyboard shortcuts**.
The Super key acts as the Windows key (`Win`). Ctrl remains the application modifier
(no Ctrl/Cmd swap). The visual language stays Mac-like Fluid per `look-and-feel.md`.

This document is the single source of truth for all system-level keyboard bindings.
It supersedes any conflicting binding in `shortcuts.txt`, `shortcut-overlay.md`, or
per-app keymaps. Where a current binding differs from this spec, the "Change" column
states the required action.

---

## 1. Full Shortcut Table

### System

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Lock screen | Win+L | Win+L | Ctrl+Alt+L | **Rebind** to Win+L primary; keep Ctrl+Alt+L as alias |
| Show desktop / toggle | Win+D | Win+D | Super+D | Keep (Super = Win) |
| Open Settings | Win+I | Win+I | — | **Add** |
| Quick settings panel | Win+A | Win+A | — | **Add** |
| Notification centre | Win+N | Win+N | — | **Add** |
| Emoji & symbol picker | Win+. | Win+. | — | **Add** |
| Run command dialog | Win+R | Win+R | Alt+F2 | **Rebind** Alt+F2 → Win+R; keep Alt+F2 as alias |
| System monitor / task manager | Ctrl+Shift+Esc | Ctrl+Shift+Esc | — | **Add** |
| Focus top bar / system tray | Win+B | Win+B | Super+Space | **Rebind** Super+Space → Win+B |
| Calculator | Win+Calc | Win+Calc | Super+Calc | Keep (Super = Win) |

### Windows (Window Management)

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| App switcher | Alt+Tab | Alt+Tab | — | **Add** (currently only Super+Tab exists) |
| Window overview / Task View | Win+Tab | Win+Tab | Super+Tab | **Rebind** Super+Tab → Win+Tab |
| Snap window left | Win+← | Win+← | Super+Left | Keep (Super = Win) |
| Snap window right | Win+→ | Win+→ | Super+Right | Keep (Super = Win) |
| Maximise window | Win+↑ | Win+↑ | Super+Up | Keep (Super = Win) |
| Minimise / restore window | Win+↓ | Win+↓ | Super+Down | Keep (Super = Win) |
| Move window to next monitor | Win+Shift+→ | Win+Shift+→ | — | **Add** |
| Move window to previous monitor | Win+Shift+← | Win+Shift+← | — | **Add** |
| Close active window | Alt+F4 | Alt+F4 | — | **Add** |
| Toggle maximised state (legacy) | — | — | Alt+F5 | **Remove** (no Windows equivalent; redundant with Win+↑/↓) |

### Workspaces (Virtual Desktops)

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Switch to previous virtual desktop | Win+Ctrl+← | Win+Ctrl+← | — | **Add** |
| Switch to next virtual desktop | Win+Ctrl+→ | Win+Ctrl+→ | — | **Add** |
| Create new virtual desktop | Win+Ctrl+D | Win+Ctrl+D | — | **Add** |
| Close current virtual desktop | Win+Ctrl+F4 | Win+Ctrl+F4 | — | **Add** |

### Apps

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Launch pinned app 1–9 | Win+1 … Win+9 | Win+1 … Win+9 | — | **Add** |
| Open terminal | Ctrl+Alt+T | *(extra, no Win equiv)* | Ctrl+Alt+T | Keep |
| New window (app-scoped) | Ctrl+N | Ctrl+N | Ctrl+N | Keep |
| New incognito/private window | Ctrl+Shift+N | Ctrl+Shift+N | Ctrl+Shift+N | Keep |

### Screenshots

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Area / region screenshot | Win+Shift+S | Win+Shift+S | — | **Add** |
| Full-screen capture | PrtSc | PrtSc | PrtSc | Keep |

### Accessibility

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Magnifier toggle | Win++ / Win+- | Win++ / Win+- | — | **Add** |
| High contrast toggle | Left Alt+Left Shift+PrtSc | Left Alt+Left Shift+PrtSc | — | **Add** |
| Narrator / screen reader | Win+Ctrl+Enter | Win+Ctrl+Enter | — | **Add** |

### Text Editing (App-Level, Standard)

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Copy | Ctrl+C | Ctrl+C | Ctrl+C | Keep |
| Paste | Ctrl+V | Ctrl+V | Ctrl+V | Keep |
| Select all | Ctrl+A | Ctrl+A | Ctrl+A | Keep |
| Undo | Ctrl+Z | Ctrl+Z | Ctrl+Z | Keep |
| Find | Ctrl+F | Ctrl+F | Ctrl+F | Keep |
| Save | Ctrl+S | Ctrl+S | Ctrl+S | Keep |
| Open file | Ctrl+O | Ctrl+O | Ctrl+O | Keep |
| Close tab/document | Ctrl+W | Ctrl+W | Ctrl+W | Keep |
| Clipboard history | Win+V | Win+V | — | **Add** |
| Italic (rich text) | Ctrl+I | Ctrl+I | Ctrl+I | Keep |

### Files (File Manager)

| Action | Sankasi Binding | Windows Equivalent | Current Binding | Change |
|---|---|---|---|---|
| Open file manager | Win+E | Win+E | — | **Add** |
| Rename selected item | F2 | F2 | F2 | Keep |
| New folder | Ctrl+Shift+N | Ctrl+Shift+N | Ctrl+Shift+N | Keep |
| Address bar focus | Ctrl+L / Alt+D | Ctrl+L / Alt+D | Ctrl+L | Keep |

---

## 2. Conflict Resolution

Bindings present in `current-bindings.txt` that conflict with the Windows model:

| Current Binding | Conflict With | Resolution |
|---|---|---|
| `Super+Tab` (window overview) | Win+Tab replaces it | Rebind to Win+Tab; remove Super+Tab |
| `Super+Space` (focus top bar) | No Windows equivalent at this position | Rebind to Win+B (standard Windows tray focus) |
| `Alt+F2` (run command) | Win+R is the Windows standard | Rebind primary to Win+R; retain Alt+F2 as legacy alias |
| `Alt+F5` (toggle maximised) | Redundant with Win+↑/↓; no Windows equivalent | Remove binding entirely |
| `Ctrl+Alt+L` (lock screen) | Win+L is the Windows standard | Demote to alias; Win+L becomes primary |
| `Ctrl+Shift` (partial, lines 3/4/32/41/3020) | Not a complete binding; likely chord prefix | Audit each call site; ensure no conflict with Ctrl+Shift+Esc or Ctrl+Shift+N |
| `Ctrl+Space` (input method / completion) | No direct conflict but verify against Win+Space (input method on Windows) | If used for IME switching, rebind to Win+Space to match Windows convention |

---

## 3. Shortcut Overlay — Updated Content

The overlay retains the visual design from `shortcut-overlay.md` (BL2641–BL2645):
548 × 320 px container, 4-column grid, 120 × 80 px cards, 12 px gap, material.popover
glass, dark theme. Only the **content** and **glyph style** change.

### 3.1 Glyph Style Decision: ⊞ (U+229E) for Super/Win

**Use ⊞ (U+229E SQUARED PLUS) instead of ⌘ (U+2318).**

Rationale:
- ⌘ is universally recognised as the macOS Command key. Using it on a Windows-model
  shortcut set creates cognitive dissonance for users migrating from Windows and
  misleads macOS users who expect Cmd behaviour.
- ⊞ is the Unicode approximation of the Windows logo key used in Linux documentation,
  WINE, and cross-platform keyboard references. It is visually distinct from both ⌘
  and ⇧.
- Physical keyboards sold for Windows/Linux use the ⊞ glyph or a branded variant;
  matching the physical keycap reduces translation effort.
- The compositor already embeds Inter up to weight 600 (CG6); ⊞ renders cleanly at
  13 px / 600 weight within the 32 × 32 px keycap.

All other modifier glyphs remain unchanged: Ctrl (text), Alt (text), ⇧ (U+21E7).

### 3.2 Overlay Grid Content (4 × 4 = 16 Shortcuts)

Expand from 4×3 (12 cards) to **4×4 (16 cards)**. Container height increases from
320 px to **412 px** (4×80 + 3×12 + 2×16 padding + 12 link row = 412). Width stays
548 px. This fits within the 440 px maximum noted in coordinator notes when the
link row uses compact spacing.

Reading order, top-to-bottom, left-to-right:

| Row | Col 1 | Col 2 | Col 3 | Col 4 |
|---|---|---|---|---|
| 1 | ⊞+D Show Desktop | ⊞+E File Manager | ⊞+Tab Task View | Alt+Tab App Switcher |
| 2 | ⊞+← Snap Left | ⊞+→ Snap Right | ⊞+↑ Maximise | ⊞+↓ Minimise |
| 3 | ⊞+L Lock Screen | ⊞+R Run | ⊞+Shift+S Screenshot | PrtSc Capture |
| 4 | ⊞+I Settings | ⊞+V Clipboard | Ctrl+Alt+T Terminal | Alt+F4 Close |

**Why these 16:** They cover the highest-frequency actions across all eight spec
categories (System, Windows, Workspaces, Apps, Screenshots, Accessibility is
represented via Settings entry point, Text editing via clipboard, Files via ⊞+E).
Workspaces (⊞+Ctrl+arrows) are excluded from the overlay because they require three
modifiers and don't fit the card format well; they remain documented in Settings →
Keyboard → Shortcuts.

### 3.3 Contextual App Section

Unchanged from `shortcut-overlay.md` §5.2: up to 4 app-specific cards below the
universal grid when the focused app exports XDG shortcut metadata. Same card style,
same ⊞ glyph convention if the app uses Super-key bindings.

### 3.4 Customise Link

Unchanged position and style (§5.3). Opens Settings → Keyboard → Shortcuts where
the full table from §1 is editable.

### 3.5 Accessibility Updates

- Screen reader announcement on open: "Shortcut overlay opened, 16 shortcuts".
- Each card announced as "<modifier> <key>, <action>" using "Win" spoken form for ⊞
  (e.g., "Win D, Show Desktop").
- High-contrast and reduce-motion overrides unchanged from §6 of `shortcut-overlay.md`.

---

## 4. Implementation Work Items

Each item maps to specific files from `files-with-bindings.txt` and includes test scope.

### WI-1: Rebind Super+Tab → Win+Tab in compositor input handler
- **Files:** `compositor/src/input/bl2528_tests.rs`, `compositor/src/backend/mod.rs`
- **Action:** Replace `Super+Tab` dispatch with `Win+Tab`; add `Alt+Tab` as separate app-switcher binding alongside it.
- **Tests:** Update existing Super+Tab tests to assert Win+Tab triggers task view; add Alt+Tab app-switcher test; verify Super+Tab no longer fires.

### WI-2: Rebind lock screen to Win+L primary, retain Ctrl+Alt+L alias
- **Files:** `compositor/src/desk_state.rs`, `apps/greeter/src/ui.rs`, `apps/settings/tests/bl1148_keyboard_shortcuts_overlay.rs`
- **Action:** Add Win+L as primary lock trigger; keep Ctrl+Alt+L as secondary. Update greeter to accept both.
- **Tests:** Lock-trigger unit test for both bindings; integration test verifying screen locks within 200 ms of either combo.

### WI-3: Add Win+E, Win+I, Win+A, Win+N, Win+R, Win+., Win+V shell bindings
- **Files:** `compositor/src/backend/mod.rs`, `compositor/src/config/platform_files.rs`, `apps/settings/src/desktop_config.rs`
- **Action:** Register seven new global bindings in the compositor's keymap table. Wire Win+E → launch Files, Win+I → launch Settings, Win+A → quick-settings panel, Win+N → notification centre, Win+R → run dialog, Win+. → emoji picker, Win+V → clipboard history daemon.
- **Tests:** One integration test per binding asserting correct target launches; negative test that old Alt+F2 still works as alias for Win+R.

### WI-4: Add Win+Ctrl+Arrow / Win+Ctrl+D / Win+Ctrl+F4 virtual desktop bindings
- **Files:** `compositor/src/desk_state.rs`, `compositor/src/bl1825_tests.rs`, `compositor/src/bl1827_tests.rs`
- **Action:** Implement four workspace management bindings in the desk-state module.
- **Tests:** Navigation test cycling through ≥3 desktops; creation test verifying new desktop appears; close test verifying focus moves to adjacent desktop; boundary test at first/last desktop.

### WI-5: Add Win+Shift+Arrow monitor-move bindings
- **Files:** `compositor/src/backend/mod.rs`, `compositor/src/bl1825_tests.rs`
- **Action:** Implement window-to-monitor transfer for Win+Shift+← and Win+Shift+→.
- **Tests:** Multi-monitor test harness: move window left/right across two monitors; verify geometry updates; no-op on single-monitor config.

### WI-6: Add Alt+F4 close-window binding
- **Files:** `compositor/src/backend/mod.rs`, `compositor/src/input/bl2528_tests.rs`
- **Action:** Register Alt+F4 as global close-window accelerator; send WM_CLOSE to focused toplevel.
- **Tests:** Close-window test with save-dialog-capable app (verify dialog appears); close test with unsaved-state-free app (verify immediate close); no-op when no window focused.

### WI-7: Add Win+Shift+S area screenshot binding
- **Files:** `compositor/src/capture.rs`, `compositor/src/capture_flow_tests.rs`, `compositor/src/consent.rs`
- **Action:** Wire Win+Shift+S to the existing area-capture flow (currently only PrtSc-triggered). Ensure consent prompt appears on first use.
- **Tests:** Area-capture trigger test via Win+Shift+S; consent-flow test; verify PrtSc full-capture still works independently.

### WI-8: Add Ctrl+Shift+Esc system monitor binding
- **Files:** `compositor/src/backend/mod.rs`, `compositor/src/config/platform_files.rs`
- **Action:** Register Ctrl+Shift+Esc to launch the system monitor app.
- **Tests:** Launch test; verify no conflict with existing Ctrl+Shift chords in terminal (`apps/terminal/src/keymap.rs`).

### WI-9: Remove Alt+F5 and rebind Super+Space → Win+B
- **Files:** `compositor/src/backend/mod.rs`, `compositor/src/input/bl2528_tests.rs`
- **Action:** Delete Alt+F5 binding. Replace Super+Space (top-bar focus) with Win+B.
- **Tests:** Verify Alt+F5 no longer triggers any action; verify Win+B focuses top bar; verify Super+Space is unbound.

### WI-10: Update shortcut overlay to 4×4 grid with ⊞ glyph and Windows content
- **Files:** `apps/settings/tests/bl1148_keyboard_shortcuts_overlay.rs`, `apps/settings/src/bl3108-shortcuts_editor.rs`, `apps/settings/src/panels/keyboard.rs`
- **Action:** Change overlay grid from 4×3 to 4×4; update container height to 412 px; replace ⌘ glyph with ⊞; populate 16 cards per §3.2; update screen-reader announcements.
- **Tests:** Visual regression test for 4×4 layout; glyph assertion (⊞ not ⌘); card-count assertion (16); accessibility tree audit for new card names; high-contrast and reduce-motion revalidation.

### WI-11: Update i18n strings for new shortcut labels
- **Files:** `apps/files/i18n/files.pot`, `apps/settings/i18n/settings.pot`, `apps/terminal/i18n/terminal.pot`, `apps/help/src/lib.rs`
- **Action:** Add translatable strings for all new actions ("File Manager", "Task View", "Clipboard History", "Emoji Picker", etc.); update overlay card labels; update help documentation.
- **Tests:** i18n completeness check (no untranslated keys); snapshot test of overlay in en-US locale.

### WI-12: Audit and resolve Ctrl+Shift / Ctrl+Space partial bindings
- **Files:** `apps/terminal/src/keymap.rs`, `apps/terminal/src/tabs.rs`, `compositor/src/ime/mod.rs`, `apps/files/src/shortcuts.rs`
- **Action:** Grep all `Ctrl+Shift` and `Ctrl+Space` entries from `current-bindings.txt` (lines 3, 4, 32, 41, 3020, 2493, 2497); classify each as intentional chord prefix or stale binding; rebind Ctrl+Space IME switching to Win+Space if applicable; document findings.
- **Tests:** Regression test for each surviving chord; IME switching test if rebinding occurs; terminal keymap unit tests pass.

---

## 5. Key Design Principles

1. **Windows parity first.** When a Windows equivalent exists, Sankasi uses it
   verbatim. Deviations require explicit owner approval and are documented in the
   "Change" column with rationale.
2. **Aliases for muscle memory.** Legacy Sankasi/GNOME bindings (Ctrl+Alt+L, Alt+F2)
   persist as secondary aliases during transition. They appear in Settings but not
   in the overlay. Removal is a future milestone.
3. **Ctrl stays Ctrl.** No Ctrl/Cmd swap. Ctrl+C is copy, Ctrl+S is save, always.
   This matches Windows and avoids the confusion of Linux distros that adopt macOS
   conventions.
4. **Overlay shows the essentials.** 16 shortcuts maximum. The overlay is a glance
   reference, not documentation. Everything else lives in Settings → Keyboard →
   Shortcuts.
5. **⊞ not ⌘.** The glyph must match the mental model. Sankasi is Windows-model;
   the keycap says so.

---

*Spec version: 1.0 — 2 Dec 2026. Owner-approved Windows alignment decision dated
1 Dec 2026. Supersedes all prior shortcut specifications.*