# Sankasi OS — Smart-Card Unlock Visual Rulings (BL1216)

Owner: design. All values are exact logical px at 1×; compositor scales uniformly.
Colours are token names from `sankasi-themes.json` unless a literal hex is given for
an identity colour. Where this spec conflicts with `rows.txt`, **this spec wins** and
the ruling rationale is quoted. This spec extends `lock-screen.md`; all lock-screen
tokens, typography, elevation and motion rules apply unless overridden here.

---

## 0. Scope and integration with the password path

### 0.1 Ruling: automatic switch, not tabs

`rows.txt` BL1216 requires PKCS#11 smart-card authentication on the lock screen.
The existing lock card (`lock-screen.md`, `lock-switch-user.md`) presents a single
password field centred in the card. Adding a tab bar to switch between "Password"
and "Smart Card" would introduce a second interactive region above the field,
breaking the vertical rhythm established by `lock-screen.md` §1.2 (clock baseline
120 px above centre) and adding a focus target that competes with the credential
input during the critical unlock moment.

**Ruling: the lock card uses automatic mode switching, not tabs.**

- When no smart card is present, the card shows the password field exactly as
  specified in `lock-switch-user.md`.
- When a card is inserted and recognised by `pam_pkcs11`, the password field
  crossfades to the PIN field over `motion.duration.fast` (140 ms, standard ease;
  `look-and-feel.md` §9). No user action is required.
- When the card is removed, the PIN field crossfades back to the password field
  over the same duration. Any partially entered PIN is cleared immediately on
  removal (security: never retain partial credentials).
- If both methods are available, the card method takes priority because it is the
  stronger factor. The password path remains reachable only after card removal or
  after an explicit "Use password instead" ghost link that appears below the PIN
  field when a valid card is present but unreadable (see §5.4).

This matches the owner's flat/no-gloss rule: no additional chrome, no tab bar,
no segmented control. State is communicated through content replacement, not
through navigation widgets.

### 0.2 Lock card dimensions (unchanged)

The smart-card states reuse the existing lock card container from
`lock-switch-user.md`:

| Property | Value | Source |
|---|---|---|
| Card width | 320 px | lock-screen.md §3.2 (notification card width adopted for lock card column) |
| Card radius | `xl` (20 px) | look-and-feel.md §7 radius.xl ("dialog, sheet, launcher, lock card") |
| Card material | Darkened glass overlay (lock-screen context) | lock-screen.md §6.3 |
| Vertical position | Centred on screen, clock 120 px above centre | lock-screen.md §1.2 |
| Internal padding | `space.6` (24 px) horizontal, `space.6` (24 px) vertical | look-and-feel.md §6 |

---

## 1. Card-inserted state (detected → reading)

### 1.1 Detection indicator

When the kernel reports a card present but PKCS#11 has not yet completed
certificate enumeration, the lock card shows a transient "Reading card…" state.

| Property | Value | Source |
|---|---|---|
| Icon | Smart-card outline glyph, 24 × 24 viewBox, `currentColor` | New glyph; matches shell glyph stroke weight (1.5 px) per lock-screen.md §5.2 |
| Icon colour | `text_secondary_on_glass` (#C8CCD2 dark / #3E4450 light) | lock-screen.md §2 table; glass surface token |
| Label | "Reading card…" | body 13 px / 18 px, weight 400 |
| Label colour | `text_secondary_on_glass` | Same as icon |
| Spinner | 16 × 16 circular arc, 2 px stroke, `accent` (#3569BD), rotating clockwise | look-and-feel.md §2.4 spinner convention |
| Layout | Icon left, 8 px gap (`space.2`), label right; vertically centred in card | look-and-feel.md §6 |
| Duration shown | Until PKCS#11 returns success or error; minimum 400 ms to prevent flash | Perceptual minimum; prevents subliminal state flicker |
| Entry animation | Opacity 0 → 1 over `motion.duration.fast` (140 ms), standard ease | look-and-feel.md §9 fast token |
| Exit animation | Crossfade to next state over `motion.duration.fast` (140 ms) | look-and-feel.md §9; consistent with §0.1 mode switch |

### 1.2 Keyboard behaviour during reading

No interactive element is focused during the reading state. Tab keypresses are
captured but do not move focus (there is nothing to focus). Escape cancels the
reading state and returns to the password field if one was previously active;
otherwise it does nothing. This prevents accidental focus trapping.

---

## 2. PIN prompt state

### 2.1 PIN field

| Property | Value | Source |
|---|---|---|
| Field width | 200 px, centred in card | Fits within 320 px card minus 2 × 24 px padding = 272 px available; 200 px leaves margin |
| Field height | 36 px | `row` token (28 px) + 8 px vertical padding = 36 px; matches password field height in lock-switch-user.md |
| Field radius | `md` (10 px) | look-and-feel.md §7 radius.md ("control, field") |
| Field background | `surface_glass_hover` rgba(255,255,255,0.06) dark / rgba(0,0,0,0.04) light | Glass field treatment per lock-switch-user.md §5.2 hover state reused as resting field bg |
| Field border | 1 px `border` token at 40 % opacity | Consistent with glass field convention |
| Text role | `figure` (32 px / 36 px, weight 500, tabular-nums) | look-and-feel.md §5 figure row; PIN digits are hero numbers |
| Text colour | `text_primary_on_glass` (#F1F3F4 dark / #1A1D23 light) | lock-screen.md §2 |
| Masking | Digits displayed as filled circles (●) 12 px diameter, `text_primary_on_glass` | Security: never show plaintext PIN; circle size matches caption scale |
| Placeholder | "PIN" in `text_muted`, body 13 px | look-and-feel.md §5 body row; disappears on first keystroke |
| Focus ring | 2-colour: outer `focus_ring_outer` (#FFFFFF dark / #000000 light) + inner `focus_ring_inner` (#0A1828 dark / #F0F4FA light); radius = 10 − 1 = 9 px | focus-ring-and-rulings.md §2.2; glass surface values from §2.3 table |
| Auto-focus | Yes, on entry to PIN state | Reduces interaction cost at unlock moment |
| Input type | Numeric only; non-digit keys ignored except Enter, Backspace, Delete, Escape | PKCS#11 PINs are numeric; prevents accidental alpha entry |
| Max length | 8 digits (configurable via PAM module; UI caps at 8) | Common PKCS#11 PIN maximum |
| Submit | Enter key or reaching max length triggers authentication | Immediate submit on max length avoids extra keystroke |

### 2.2 Attempts-left indicator

| Property | Value | Source |
|---|---|---|
| Position | 8 px below PIN field bottom edge (`space.2`) | look-and-feel.md §6 |
| Text | "N attempts remaining" where N ∈ {3, 2, 1} | caption 12 px / 16 px, weight 400 |
| Text colour (N ≥ 2) | `text_secondary_on_glass` | Normal secondary emphasis |
| Text colour (N = 1) | `danger` (#D94F4F dark / #C53030 light) | Accessibility: colour + text convey urgency; never colour alone per look-and-feel.md §5 |
| Entry animation | Opacity 0 → 1 over `motion.duration.instant` (80 ms) after failed attempt | look-and-feel.md §9 instant token; immediate feedback |
| Shake on failure | Horizontal translate ±4 px, 3 cycles, 180 ms total, standard ease | Shell error-feedback convention; duration matches dismiss animation in lock-screen.md §3.3 |

### 2.3 Lockout state (after 3 failed attempts)

| Property | Value | Source |
|---|---|---|
| Trigger | 3 consecutive failed PIN verifications for the same card certificate | PKCS#11 CKA_ALWAYS_AUTHENTICATE policy |
| PIN field | Disabled: 40 % opacity, no focus ring, pointer-events none | look-and-feel.md §4 disabled state |
| Lock icon | Padlock closed glyph, 24 × 24, `danger` colour, centred above message | Identity glyph; danger conveys blocked state |
| Message | "Card locked. Use password or contact administrator." | body 13 px / 18 px, `text_primary_on_glass` |
| Sub-message | "Lockout resets after 30 seconds." | caption 12 px / 16 px, `text_secondary_on_glass` |
| Countdown | Tabular-nums countdown "0:NN" in `caption`, `text_muted`, updates every second | look-and-feel.md §0 tabular-nums; prevents layout shift |
| Recovery | After countdown expires, PIN field re-enables with 3 attempts restored; crossfade 140 ms | look-and-feel.md §9 fast token |
| Password fallback | "Use password instead" ghost link appears below sub-message during lockout | See §5.4; provides escape hatch without card removal |

### 2.4 Success state (card authenticated)

| Property | Value | Source |
|---|---|---|
| Trigger | PKCS#11 C_Login returns CKR_OK | Backend signal |
| Visual | PIN field replaced by checkmark glyph (24 × 24, `accent` colour) + "Authenticated" label in `text_primary_on_glass`, body 13 px | Positive confirmation before session unlock |
| Duration | 400 ms hold, then session unlock proceeds | Perceptual confirmation window; matches welcome wizard step-hold convention |
| Animation | Checkmark draws in via stroke-dashoffset over `motion.duration.fast` (140 ms); label fades in concurrently | look-and-feel.md §9 fast token; no spring |
| Post-unlock | Lock card dissolves via opacity 1 → 0 over `motion.duration.base` (220 ms) | look-and-feel.md §9 base token; consistent with workspace switch timing |

---

## 3. Card removal during unlock

### 3.1 Removal during PIN entry

| Property | Value | Source |
|---|---|---|
| Trigger | Kernel card-removal event while PIN field is active | Hardware signal |
| Action | Partially entered PIN cleared immediately (within 1 frame) | Security: never persist partial credentials across sessions |
| State transition | PIN field crossfades to password field over `motion.duration.fast` (140 ms) | look-and-feel.md §9; consistent with §0.1 |
| Focus | Password field auto-focused after transition completes | Maintains keyboard flow |
| Attempts counter | Reset to 3 on reinsertion of the same card (same certificate fingerprint) | PKCS#11 session-scoped counter |

### 3.2 Lock-on-removal option

Sankasi OS supports an optional policy: locking the session immediately when the
authenticating card is removed, even after successful unlock. This is configured
in Settings → Privacy → Smart Card and defaults to **off**.

When enabled:

| Property | Value | Notes |
|---|---|---|
| Indicator | Small padlock-with-card glyph (16 × 16) in `text_muted` appears right-aligned in the PIN field row | Communicates active policy without adding chrome |
| Tooltip | "Session locks when card is removed" on hover/focus after 400 ms | look-and-feel.md §3.2 tooltip delay convention |
| Behaviour | On card removal post-authentication, session re-locks instantly (no animation; `motion.duration.instant` 80 ms opacity snap) | Security-critical: no delay |
| Settings path | Settings → Privacy → Smart Card → "Lock session on card removal" toggle | Uses standard 40 × 22 px switch per look-and-feel.md Controls section |

When disabled (default): card removal after successful unlock has no effect;
the session remains unlocked until manual lock or idle timeout.

---

## 4. Error states

All errors replace the PIN field content area. They share a common layout:

| Property | Value | Source |
|---|---|---|
| Icon | 24 × 24 warning triangle (outline), `danger` colour | Shell error glyph convention |
| Title | body 13 px / 18 px, weight 500, `text_primary_on_glass` | Emphasis without heading role |
| Detail | caption 12 px / 16 px, `text_secondary_on_glass`, max 2 lines with ellipsis | Prevents card overflow |
| Action | Ghost button "Try again" or "Use password" per error type; `text_link_on_glass` colour, 120 ms hover ease-out | lock-screen.md §4.4 button state table |
| Entry animation | Opacity 0 → 1 over `motion.duration.fast` (140 ms), standard ease | look-and-feel.md §9 |
| Dismiss | Escape key or action button click returns to appropriate prior state | Keyboard-first recovery |

### 4.1 Unknown card

| Property | Value |
|---|---|
| Title | "Unknown card" |
| Detail | "This card is not enrolled for this device." |
| Action | "Use password" ghost link → switches to password field (§0.1) |
| Cause | Certificate CN/serial not in local trust store |

### 4.2 Expired certificate

| Property | Value |
|---|---|
| Title | "Certificate expired" |
| Detail | "Card certificate expired on YYYY-MM-DD. Contact your administrator." |
| Action | "Use password" ghost link |
| Date format | ISO 8601 date only; tabular-nums for digits per look-and-feel.md §0 |

### 4.3 Reader missing or malfunctioning

| Property | Value |
|---|---|
| Title | "Card reader not found" |
| Detail | "No smart-card reader detected. Connect a reader or use password." |
| Action | "Use password" ghost link |
| Visibility | Shown only when PKCS#11 module loads but returns no slots; suppressed if no reader has ever been connected (avoids noise on reader-less devices) |

### 4.4 Card read failure (transient)

| Property | Value |
|---|---|
| Title | "Could not read card" |
| Detail | "Remove and reinsert the card, or try another reader." |
| Action | "Try again" → re-triggers §1.1 reading state |
| Retry limit | After 2 consecutive read failures, show "Use password" instead of "Try again" | Prevents infinite retry loop |

---

## 5. Coexistence with the password path

### 5.1 Automatic switching (primary mechanism)

Per §0.1, the lock card automatically switches between password and PIN based
on card presence. No tabs, no segmented control, no manual toggle. The
transition is a content crossfade, not a navigation event.

### 5.2 Password field preservation

When the card is removed and the UI switches back to the password field:

- Any previously typed password characters are **not** restored (security).
- The password field starts empty and focused.
- The fail count from the password path is preserved independently of the
  smart-card fail count (`lock-switch-user.md` §8 builder checklist:
  "Activation clears password, preserves fail count").

### 5.3 Simultaneous availability

When a valid card is inserted and the password field was previously visible:

1. Password field content is cleared immediately.
2. Crossfade to PIN prompt over 140 ms.
3. Password fail count is preserved but hidden; it reappears if the card is
   removed before successful authentication.

### 5.4 Explicit fallback link

When a card is present but the user cannot or does not wish to use it (e.g.,
damaged card, forgotten PIN), a ghost link appears below the PIN field or
error message:

| Property | Value | Source |
|---|---|---|
| Label | "Use password instead" | caption 12 px / 16 px, `text_link_on_glass` |
| Position | Centred, 16 px below PIN field or error detail bottom (`space.4`) | look-and-feel.md §6 |
| Hover | `text_link_on_glass_hover` (#A3D1FF dark), 120 ms ease-out | lock-screen.md §4.4 |
| Focus | 2-colour ring per focus-ring-and-rulings.md §2.2; radius = text bounding box − 1 px | Caption-radius adjustment |
| Activation | Click or Enter → crossfade to password field over 140 ms; card remains inserted but ignored until removed | §0.1 |
| Visibility | Always visible when PIN prompt or error state is active; hidden during reading state and success state | Prevents premature escape |

---

## 6. Motion summary

All motion uses `look-and-feel.md` §9 durations and `standard` cubic-bezier(0.2, 0.8, 0.2, 1) easing. **No springs.**

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Reading → PIN prompt crossfade | 140 ms (fast) | standard | look-and-feel.md §9 |
| PIN prompt → password crossfade (card removal) | 140 ms (fast) | standard | look-and-feel.md §9 |
| PIN prompt → success checkmark draw | 140 ms (fast) | standard | look-and-feel.md §9 |
| Success → session unlock dissolve | 220 ms (base) | standard | look-and-feel.md §9 |
| Error state entry | 140 ms (fast) | standard | look-and-feel.md §9 |
| Failed-attempt shake | 180 ms | standard | lock-screen.md §3.3 dismiss duration reused |
| Lockout countdown tick | instant (80 ms) opacity snap | crisp | look-and-feel.md §9 |
| Lock-on-removal re-lock | instant (80 ms) opacity snap | crisp | look-and-feel.md §9; security-critical |
| Fallback link hover fill | 120 ms | ease-out | lock-screen.md §4.4 |
| Reduced motion | All durations → 0 ms; states appear instantly at final position | — | look-and-feel.md §9 prefers-reduced-motion |

---

## 7. Token compliance audit

Every colour reference in this spec resolves to a token defined in
`look-and-feel.md`, `depth-text-glass-rev1.md`, `focus-ring-and-rulings.md`,
or `lock-screen.md`. **`surface.elevated` is not used**; notification cards on
the lock screen use solid `surface.elevated` per `lock-screen.md` §3.2, but the
smart-card UI lives inside the glass lock card and uses glass-surface tokens
exclusively.

| Token used | Defined in | Theme values (dark / light) |
|---|---|---|
| `text_primary_on_glass` | lock-screen.md §2.3 | #F1F3F4 / #1A1D23 |
| `text_secondary_on_glass` | lock-screen.md §2.3 | #C8CCD2 / #3E4450 |
| `text_muted` | look-and-feel.md §5 | theme-derived |
| `text_link_on_glass` | depth-text-glass-rev1.md §2 / Appendix A | #7EB8FF / #0B4F8A |
| `text_link_on_glass_hover` | lock-screen.md §4.4 | #A3D1FF / derived |
| `accent` | look-and-feel.md §4 | #3569BD / #3569BD |
| `danger` | lock-screen.md §5.2 | #D94F4F / #C53030 |
| `focus_ring_outer` | focus-ring-and-rulings.md §2.1 | #FFFFFF / #000000 |
| `focus_ring_inner` | focus-ring-and-rulings.md §2.1 | #0A1828 / #F0F4FA |
| `surface_glass_hover` | lock-screen.md §4.4 | rgba(255,255,255,0.06) / rgba(0,0,0,0.04) |
| `border` | look-and-feel.md §1 | theme-derived |
| `spacing.space.2` | look-and-feel.md §6 | 8 px |
| `spacing.space.4` | look-and-feel.md §6 | 16 px |
| `spacing.space.6` | look-and-feel.md §6 | 24 px |
| `radius.md` | look-and-feel.md §7 | 10 px |
| `radius.xl` | look-and-feel.md §7 | 20 px |
| `motion.duration.instant` | look-and-feel.md §9 | 80 ms |
| `motion.duration.fast` | look-and-feel.md §9 | 140 ms |
| `motion.duration.base` | look-and-feel.md §9 | 220 ms |

---

## 8. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| shell/lock/smartcard | Card insertion triggers reading state with spinner + "Reading card…" label | §1.1 | Glyph, token, animation match |
| shell/lock/smartcard | Reading state auto-transitions to PIN prompt on PKCS#11 success | §1.1, §2.1 | Crossfade 140 ms |
| shell/lock/smartcard | PIN field uses figure role (32/36/500), masked circles, md radius | §2.1 | Font metrics measured |
| shell/lock/smartcard | PIN field focus ring: 2-colour outer+inner, radius 9 px | §2.1 | Matches focus-ring §2.2 glass values |
| shell/lock/smartcard | Attempts-left caption below field; danger colour at N=1 | §2.2 | Token sampled |
| shell/lock/smartcard | Lockout after 3 failures: disabled field, padlock icon, countdown | §2.3 | Timer accurate ±1 s |
| shell/lock/smartcard | Success checkmark draws in 140 ms; 400 ms hold before unlock | §2.4 | Timing verified |
| shell/lock/smartcard | Card removal clears PIN instantly, crossfades to password | §3.1 | No residual digits |
| shell/lock/smartcard | Lock-on-removal policy indicator in PIN row when enabled | §3.2 | Glyph + tooltip present |
| shell/lock/smartcard | Unknown card / expired cert / reader missing / read failure errors | §4 | Each title + detail + action renders |
| shell/lock/smartcard | "Use password instead" fallback link visible in PIN and error states | §5.4 | Link activates crossfade |
| shell/lock/smartcard | No tabs or segmented controls for method switching | §0.1 | Zero tab-bar elements rendered |
| shell/lock/smartcard | All motion uses §9 durations; no springs anywhere | §6 | Animation inspector confirms |
| shell/lock/smartcard | No `surface.elevated` token used in smart-card UI | §7 | Grep confirms zero references |
| shell/lock/smartcard | All colours resolve to listed tokens; no literal hex in render code | §7 | Token audit passes |
| pam/pkcs11 | `set_smart_card_present` and `set_smart_card_authenticated` called from production compositor path, not tests only | rows.txt BL1216 | Integration test asserts non-test call site |