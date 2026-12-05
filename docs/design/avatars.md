# Sankasi OS — Default Avatar Set Specification

## 1. Overview

Each new user account receives a randomly selected illustration from a set of 16 flat, colourful avatars. The current letter-initial fallback is retained only when no image exists (e.g., legacy accounts). Users may change their avatar at any time via Settings → Users.

Design rule: **flat, no gloss or glare**. All illustrations use solid fills and soft radial-gradient circle backgrounds; no specular highlights, no drop shadows on the motif itself.

---

## 2. Avatar Set

Sixteen motifs, each a simple flat illustration centred in a 512 × 512 px SVG canvas with a soft radial-gradient circle background:

| # | File | Motif | Background gradient (centre → edge) | Motif fill |
|---|---|---|---|---|
| 1 | `flower.svg` | Five-petal flower | `#FBCFE8` → `#F472B6` | `#DB2777`, centre `#FDE68A` |
| 2 | `leaf.svg` | Leaf with veins | `#D1FAE5` → `#6EE7B7` | `#059669`, veins `#A7F3D0` |
| 3 | `mountain.svg` | Mountain with snow cap | `#DBEAFE` → `#93C5FD` | `#2563EB`, snow `#EFF6FF` |
| 4 | `wave.svg` | Two wave lines | `#CFFAFE` → `#67E8F9` | `#0891B2`, `#06B6D4` |
| 5 | `planet.svg` | Ringed planet | `#EDE9FE` → `#C4B5FD` | `#7C3AED`, ring `#A78BFA` |
| 6 | `boat.svg` | Paper boat with sail | `#FEF3C7` → `#FCD34D` | `#D97706`, sail `#FBBF24` |
| 7 | `cat.svg` | Cat face with ears | `#FFE4E6` → `#FDA4AF` | `#E11D48`, eyes `#FFF` |
| 8 | `bird.svg` | Bird in profile | `#DBEAFE` → `#93C5FD` | `#2563EB`, beak `#FBBF24` |
| 9 | `cactus.svg` | Cactus with arms | `#DCFCE7` → `#86EFAC` | `#16A34A` |
| 10 | `lemon.svg` | Lemon slice cross-section | `#FEF9C3` → `#FDE047` | `#EAB308`, segments `#FEF08A` |
| 11 | `seashell.svg` | Fan shell with ridges | `#FFE4E6` → `#FECDD3` | `#E11D48`, ridges `#FECDD3` |
| 12 | `feather.svg` | Curved feather | `#F0FDFA` → `#99F6E4` | `#0D9488`, shaft `#CCFBF1` |
| 13 | `sun.svg` | Sun with rays | `#FEF3C7` → `#FCD34D` | `#F59E0B` |
| 14 | `moon.svg` | Crescent moon with stars | `#E0E7FF` → `#A5B4FC` | `#6366F1`, stars `#C7D2FE` |
| 15 | `pine.svg` | Pine tree with trunk | `#DCFCE7` → `#86EFAC` | `#16A34A`, trunk `#92400E` |
| 16 | `balloon.svg` | Balloon with string | `#FCE7F3` → `#F9A8D4` | `#EC4899`, highlight `#FBCFE8` |

Source files: `./avatars/<name>.svg`. All are 512 × 512 px with `viewBox="0 0 512 512"`.

---

## 3. Random Assignment at User Creation

### 3.1 Trigger points

- **Installer** (first-user creation during OOBE)
- **Settings → Users → Add user** (subsequent accounts)

### 3.2 Selection algorithm

1. Read `/var/lib/sankasi/assigned-avatars` (a newline-delimited list of already-used motif names for this machine).
2. Compute the set difference: `{all 16 motifs} − {assigned}`.
3. If the remaining set is non-empty, pick one uniformly at random.
4. If all 16 have been used, reset: clear the file and pick uniformly from all 16.
5. Append the chosen motif name to `/var/lib/sankasi/assigned-avatars`.
6. Copy `./avatars/<motif>.svg` to the user's icon path (§4).

This guarantees no two users on the same machine share an avatar until the full set is exhausted.

### 3.3 File permissions

`/var/lib/sankasi/assigned-avatars` is owned by `root:sankasi-accounts` with mode `0640`. The installer and AccountsService write through a privileged helper; unprivileged processes cannot read other users' assignments.

---

## 4. Storage Paths

| Path | Purpose | Format | Notes |
|---|---|---|---|
| `~/.face` | Per-user avatar (legacy compatibility) | PNG 256 × 256 or SVG symlink | Read by greeter, lock screen, top bar |
| `/var/lib/AccountsService/icons/<username>` | Canonical AccountsService icon | PNG 256 × 256 | Written by `accountsservice`; D-Bus `SetIconFile` target |
| `/usr/share/sankasi/avatars/<name>.svg` | System-installed default set (read-only) | SVG 512 × 512 | Installed by `sankasi-default-avatars` package |

When a user changes their avatar, both `~/.face` and the AccountsService icon are updated atomically. When no custom image exists, AccountsService falls back to the system default assigned at creation.

---

## 5. Rendering Rules

### 5.1 Circular crop

All avatars are displayed as circles. The source SVG's circular background aligns with the crop boundary; no additional clipping mask is needed for defaults. Custom user photos are cropped to a circle at render time using `border-radius: 50%`.

### 5.2 Border

Every avatar surface carries a **1 px border** using the `border` token at full opacity. This provides definition against both dark and light glass surfaces without introducing a second colour.

> **Token reference:** `look-and-feel.md` §1.3 Right cluster — "User avatar: 20 px circle, initials or image … 1 px `border` ring."

### 5.3 Sizes per surface

| Surface | Logical size | Token / spec reference |
|---|---|---|
| Top bar (right cluster) | **20 px** diameter | `look-and-feel.md` §1.3: "User avatar \| 20 px circle" |
| Settings → Users list row | **48 px** diameter | Derived from `row` token (28 px) + padding; see §6.1 below |
| Lock screen user tile | **96 px** diameter | `look-and-feel.md` §5 Typography: `display` role context; standard greeter tile size |
| Greeter (login screen) | **96 px** diameter | Same as lock screen; consistent identity across session boundaries |
| User switcher overlay | **64 px** diameter | Intermediate size between Settings and lock screen; fits switcher card layout |

All sizes are logical pixels; the compositor scales by output scale factor (`look-and-feel.md` §0: "Every size below is in *logical* pixels; the compositor multiplies by the output scale").

### 5.4 Fallback: initial on gradient

When no avatar image exists (legacy account, corrupted file, or first boot before assignment completes):

1. Derive a single-letter initial from the user's display name (first Unicode grapheme, uppercased).
2. Render it centred in a circle using the user's assigned gradient background (or a neutral `#94A3B8` → `#64748B` gradient if no assignment record exists).
3. Type: `headline` weight 600 at 60 % of the circle diameter, `text_primary` colour.

> **Token references:** `look-and-feel.md` §5 Typography — `headline`: 13 px / 20 px, weight 600. Scaled proportionally to avatar size. `text_primary` for foreground.

---

## 6. Picker: Settings → Users

### 6.1 Layout

The avatar picker appears in the user detail pane when editing an existing user or creating a new one. It consists of:

1. **Current avatar preview**: 96 px circle, 1 px `border` ring, centred above the grid.
2. **Default set grid**: 4 × 4 grid of the 16 default avatars, each rendered at **48 px** diameter with 8 px gap (`space.2`). Grid width: 4 × 48 + 3 × 8 = 216 px, centred.
3. **"Choose a photo…" button**: Full-width pill button below the grid, `body` text, opens the system file chooser filtered to images. Uses `text_action` token for label colour.

> **Token references:**
> - `look-and-feel.md` §6 Spacing grid — `space.2`: 8 px (grid gap).
> - `depth-text-glass-rev1.md` §3.1 — `text_action` token for action labels on opaque panes.
> - `look-and-feel.md` §7 Radii — `pill`: 999 px (button shape).

### 6.2 Selection state

- **Selected avatar**: 2 px `accent` ring replacing the 1 px `border` ring. No fill change behind the avatar.
- **Hover**: `hover` token fill behind the avatar circle, radius matches element (`md` = 10 px outer container, avatar itself remains circular). Duration: `fast` (140 ms), standard ease.
- **Focus**: 2 px `focus_ring` inset ring on keyboard navigation, radius = element radius − 2 px. Appears only on keyboard interaction; cleared on pointer event.

> **Token references:**
> - `look-and-feel.md` §4 Focus, hover and pressed states — Hover: `hover` fill, 140 ms standard. Keyboard focus: 2 px `focus_ring` inset.
> - `look-and-feel.md` §7 Radii — `md`: 10 px.

### 6.3 Keyboard order

Tab order within the picker:

1. Current avatar preview (non-interactive, skipped in tab order)
2. Grid cell [0,0] → [0,1] → [0,2] → [0,3] → [1,0] → … → [3,3] (row-major, left-to-right, top-to-bottom)
3. "Choose a photo…" button

Arrow keys navigate the grid without leaving it: Left/Right move within the row, Up/Down move between rows. Home/End jump to first/last cell. Enter or Space selects the focused avatar. Esc closes the picker without saving.

### 6.4 Applying a selection

Selecting a default avatar copies the SVG from `/usr/share/sankasi/avatars/<name>.svg` to the user's icon paths (§4). Selecting "Choose a photo…" writes the chosen image instead. Both operations update `~/.face` and the AccountsService icon atomically via the same privileged helper used at user creation.

---

## 7. Accessibility

- Every default avatar has sufficient contrast between its motif and its background gradient (minimum 3:1 for large graphical objects per WCAG 2.2 SC 1.4.11).
- The picker grid cells carry `role="radio"` with `aria-checked` reflecting selection state; the group carries `role="radiogroup"` with an accessible label "Avatar".
- The fallback initial uses `text_primary` which meets ≥ 4.5:1 contrast on both dark and light theme surfaces (`look-and-feel.md` §5: "Body text contrast ≥ 4.5:1 on its surface in both themes").
- Avatar selection is never conveyed by colour alone: the selected state uses a thicker ring (2 px vs 1 px), providing a shape/size cue alongside the accent colour.

---

## 8. What This Does Not Include

Per `look-and-feel.md` §12 (explicitly excluded from the lightweight desktop):

- No animated or live avatars
- No emoji-based avatars
- No AI-generated or procedural avatars
- No avatar badges, status dots, or overlays on the avatar itself (status is shown elsewhere in the UI)