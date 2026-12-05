# Installer: Install alongside and Manual partitioning (BL4471)

Designed by design (via Reviewer), 5 Dec 2026. Source: /srv/sankasi/design-review/installer-partitions-20261205-1004/partition-spec.md. Implemented in apps/installer/src/partition_screens.rs; deviations are listed on the BL4471 row.

Use the existing `background`, `surface`, `divider`, `text_primary`, `text_secondary`, `accent`, `accent_fg`, `selected`, and `danger` tokens; inherit radius `md`. No enclosing panel, shadow, logo, step dots, or keyboard-hint line.

All bounds below are **(x, y, width, height)** in logical px. Text dimensions describe its layout box.

## 1. Shared layout and states

At **1920×1080**, the column is **(720, 120, 480, 638)**.

| Element | Bounds | Typography / colour |
|---|---|---|
| Title | (720, 120, 480, 34) | Centred, **28/34, 650**, `text_primary` |
| Subtitle | (720, 162, 480, 22) | Centred, **15/22**, `text_secondary`; exactly one line |
| Primary: “Next” | (880, 680, 160, 40) | **15/22, 600**, `accent` fill, `accent_fg`, radius `md` |
| Back | (720, 736, 480, 22) | Centred **15/22**, `text_secondary`; no fill or border |

Shared interaction treatment:

- **Fields/pickers:** `surface`, 1 px `divider`; hover border `text_secondary`; focus has a **2 px inset `accent` ring**. Error border `danger`, with explanatory text.
- **Selected options:** `selected` fill plus a checked radio or selection mark. Focus remains a separate inset ring.
- **Next:** hover adds a 1 px inset `accent_fg` outline; focus uses a 2 px inset `accent_fg` ring. Disabled uses `selected` fill and `text_secondary`, with disabled semantics.
- **Back:** hover `text_primary` plus underline; focus adds a 2 px inset `accent` outline.
- Static labels have no hover treatment. Tooltips appear on pointer hover **and keyboard focus** when text is truncated.

### Install alongside

**Title:** “Install alongside”  
**Subtitle:** “Keep your existing system and make room for Sankasi OS.”

| Element | Bounds | Content / styling |
|---|---|---|
| System picker | (720, 208, 480, 64) | Two lines, `surface`, radius `md`; whole control opens detected-system list |
| System name | (732, 216, 420, 22) | “Windows 11”; **15/22**, `text_primary` |
| Device and capacity | (732, 242, 420, 18) | “/dev/nvme0n1p3 · 600.0 GiB”; **13/18**, `text_secondary` |
| Picker chevron | (1168, 230, 16, 16) | `text_secondary` |
| Allocation label | (720, 296, 480, 22) | “Space for Sankasi OS”; **15/22**, `text_primary` |
| Editable size | (720, 328, 160, 40) | **15/22**, tabular numerals; number region **104 px**, separate “GiB” suffix **28 px**, 12 px side padding |
| Field error slot | (720, 376, 480, 18) | **13/18**, `danger`; blank when valid |
| Slider | (720, 408, 480, 24) | Track **8 px**, centred vertically; **20 px** thumb; selected track `accent`, remaining track `divider` |
| Current-layout label | (720, 456, 480, 18) | “Now · Windows 11 · 600.0 GiB”; **13/18**, `text_secondary` |
| Allocation bar | (720, 484, 480, 24) | One bar; segment treatment below |
| After legend | (720, 520, 480, 48) | Two **22 px** rows with **4 px** gap; **13/18** |
| Limits | (720, 584, 480, 44) | Two **15/22** lines, `text_secondary` |
| Next / Back | Shared bounds above | Next enabled only for a valid allocation |

Example limits:

> Windows 11 must keep at least 100.0 GiB.  
> Sankasi OS needs at least 16.0 GiB.

The Windows minimum is supplied by the resize calculation. For this example, the permitted allocation is **16.0–500.0 GiB**.

**Sizing and interaction**

- Picker text remains inside its two reserved lines. Names and device identifiers use middle ellipsis when necessary; the tooltip exposes the full name, device, and capacity. The example strings fit without truncation.
- The size field holds **“9999999.9”** without colliding with “GiB”. Larger supported values must widen the numeric region within the 480 px row.
- Use **0.1 GiB** increments. Left/Right changes one increment; Home/End selects the minimum/maximum. Expose these through slider accessibility metadata, without a visible hint line.
- Valid typing updates the slider, bar, and labels immediately. Slider movement updates the field.
- Preserve invalid typed text for correction; mark the preview as the last valid allocation and disable Next. Do not silently clamp on blur.
- With one detected system, keep it selected. The picker exposes its selected state; its menu is useful when more systems exist.

### Manual partitioning

**Title:** “Set up your partitions”  
**Subtitle:** “Nothing changes until you confirm the installation.”

| Element | Bounds | Content / styling |
|---|---|---|
| Disk map | (720, 208, 480, 24) | One proportional bar |
| Map legend viewport | (720, 244, 480, 72) | Three **24 px** rows; scrolls for additional partitions |
| Partition-list viewport | (720, 332, 480, 260) | Vertical scrolling; reserve **16 px** for scrollbar |
| Validation | (720, 608, 480, 44) | Two **15/22** lines; `danger` for missing requirements, otherwise `text_secondary` |
| Next / Back | Shared bounds above | Next enabled only when all required assignments are valid |

Each partition is a **464×160 px** flat group, separated from the next by **12 px**. Use a bottom `divider`, without a surrounding card border. Let its top be **t**:

| Element | Bounds | Typography / content |
|---|---|---|
| Device | (732, t+8, 284, 22) | **15/22**, `text_primary`; fits `/dev/nvme0n1p3` |
| Size | (1032, t+8, 140, 22) | Right-aligned **15/22**, tabular numerals; fits `9999999.9 GiB` |
| Current type | (732, t+32, 440, 18) | **13/18**, `text_secondary`; e.g. “Current type: EFI system · FAT32” |
| File-system label | (732, t+56, 214, 18) | **13/18**, `text_secondary` |
| Mount-point label | (958, t+56, 214, 18) | **13/18**, `text_secondary` |
| File-system picker | (732, t+78, 214, 32) | **15/22**, `text_primary`; vfat, ext4, btrfs, swap, none |
| Mount-point picker | (958, t+78, 214, 32) | **15/22**, `text_primary`; none, /, /boot/efi, /home, swap |
| “Data” label | (732, t+120, 56, 22) | **13/22**, `text_secondary` |
| Format radio | (796, t+116, 184, 32) | **15/22**; explicit labelled radio |
| Keep radio | (988, t+116, 184, 32) | **15/22**; explicit labelled radio |

**Text and selection rules**

- Device identifiers use middle ellipsis beyond **284 px**; full identifier appears in the tooltip and accessible name.
- Current type uses end ellipsis beyond **440 px**, with the full value in its tooltip.
- Each picker reserves **174 px** for text, **16 px** for its chevron, and **12 px** side padding. The longest required mount value, **`/boot/efi`**, fits completely.
- Never shrink type to make content fit. Long device/type strings truncate inside their own boxes.
- Format and Keep form one radio group per partition. Exactly one is explicitly checked; use **Keep initially**. Selecting Format uses `danger` for its text and checked radio, plus `selected` fill.
- Selecting a row or changing one of its controls selects its map segment. Preserve field focus; selection never changes another partition’s settings.

## 2. Maps and attached labels

### Alongside: one bar showing the transition

The full bar represents the selected partition’s original **600.0 GiB**. The “Now” label sits directly above it.

After allocation, the same bar contains:

- Windows: **304 px**, `text_secondary`.
- Sankasi OS: **176 px**, `accent`.

These widths represent **380.0 + 220.0 GiB**. Use full-precision proportions before pixel rounding.

The two legend rows directly below are:

- Matching swatch + **“After · Windows 11”** + right-aligned **“380.0 GiB”**
- Matching swatch + **“Sankasi OS”** + right-aligned **“220.0 GiB”**

Each row reserves **20 px** for its swatch, **12 px** gap, **280 px** for its name, **12 px** gap, and **156 px** for its size. Long names ellipsize with a full tooltip. No text sits inside a narrow segment.

### Manual: numbered legend

Segments use actual disk proportions, including unallocated space. A **1 px `background` separator** distinguishes neighbours without changing their underlying capacities.

Each legend row uses the same **20 / 12 / 280 / 12 / 156 px** allocation:

**numbered swatch · device identifier · size**

Numbers also identify the corresponding partition groups. Full device names remain available through tooltips.

- Click a segment or legend row to select its partition and scroll its group into view.
- Selected segment: **2 px inset `accent_fg` outline**. Selected legend: `selected` fill and **2 px `accent` left rule**.
- The map is one keyboard tab stop; Left/Right selects adjacent segments.
- Segments narrower than **24 px** remain proportional; their legend rows provide the pointer target. Never create overlapping enlarged hit areas.

## 3. Empty and error states

| State | Exact presentation / behaviour |
|---|---|
| No other system | Replace alongside body with “No other system found.” at **(720,208,480,22)**, **15/22**, `text_primary`; then “Go back to choose another installation option.” at **(720,238,480,44)**, **15/22**, `text_secondary`. Hide allocation controls; Next disabled; Back active. |
| Root missing | Validation line: **“Assign / to a partition.”** in `danger`; Next disabled. |
| EFI missing | Validation line: **“Assign /boot/efi to a vfat EFI partition.”** in `danger`; Next disabled. |
| Both missing | Show both validation lines in the reserved **44 px** area. |
| Valid manual setup | **“Root and EFI partitions are assigned.”** in `text_secondary`; Next enabled if all other assignments are valid. |
| Sankasi size below minimum | Field border `danger`; **“Enter at least 16.0 GiB.”** in its error slot; Next disabled. |
| Existing-system minimum breached | **“Enter 500.0 GiB or less to keep Windows usable.”** for the example; derive the maximum from actual limits. |
| No feasible alongside allocation | **“There isn’t enough space to install alongside.”** and **“Sankasi OS needs at least 16.0 GiB.”**; allocation disabled, Next disabled. |
| No partitions | Manual list shows **“No partitions found on this disk.”**; both requirement errors remain visible; Next disabled. |

Next carries the proposed settings forward. Disk writes occur only after the later explicit installation confirmation.

## 4. Responsive bounds and acceptance checks

At **1280×720**, retain **480 px width**, typography, controls, and horizontal spacing. Translate x coordinates by **−320 px**.

Use these explicit vertical positions:

| Element | 1280×720 position |
|---|---|
| Title / subtitle | y **32 / 74** |
| Alongside body | Every body element moves **−88 px** |
| Manual map / legend | y **120 / 156** |
| Manual partition viewport | **(400,244,480,294)** |
| Manual validation | **(400,554,480,44)** |
| Next | **(560,626,160,40)** |
| Back | **(400,682,480,22)** |

Tests must assert:

- At both resolutions, every rendered text box is contained by its parent and clear of neighbouring text/control boxes. List content is clipped to its scrolling viewport.
- Fixture strings include `/dev/nvme0n1p3`, `/boot/efi`, `9999999.9 GiB`, and long mapper identifiers and OS names. Long strings trigger the specified ellipsis and full tooltip.
- No horizontal scrolling; every partition and legend entry is reachable vertically and by keyboard.
- Map labels never share a box or overlap; selection agrees across segment, legend, and partition group.
- Valid field edits and slider changes produce identical allocations to **0.1 GiB**; segment totals equal the original capacity.
- Invalid allocation disables Next and exposes an associated error; both lower and upper limits are tested.
- Every partition has exactly one checked **Format/Keep** radio. Changing selection or returning with Back preserves that choice.
- Missing root, missing EFI, and both missing produce the specified validation and disable Next.
- Exactly one filled primary button, **40 px** tall; Back remains a text link **16 px** below it.
- Proceeding with Next performs **zero disk writes**.