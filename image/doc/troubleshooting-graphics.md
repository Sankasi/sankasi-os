# Graphics acceleration unavailable

The top bar shows "Graphics acceleration unavailable — performance reduced" when Sankasi OS could not use the graphics card (GPU) and draws the desktop on the processor (CPU) instead.

## What changes

- The desktop is drawn on the CPU. Windows move and redraw more slowly, most on large or high-resolution screens.
- Frosted glass panels are drawn as solid colour, and animations are off.
- Everything keeps working. The warning stays until you log out; it cannot be dismissed. It goes away on the next login if the GPU works then.

The switch happens within 3 seconds of the failure.

## Check the driver

1. Is the graphics card seen at all? `ls /dev/dri` should list `card0` (or `card1`) and `renderD128`. If the folder is missing, no graphics driver is loaded.
2. Which driver is the card using? `lspci -k | grep -A3 -E "VGA|3D|Display"` shows a "Kernel driver in use" line. No such line means no driver is attached.
3. What did the compositor say? `journalctl -b | grep -E "GPU_FALLBACK|STARTUP PROBE"` prints the reason, for example the failing driver call, and how many milliseconds the switch took.
4. Was the driver blocked? Look for the driver (`amdgpu`, `i915`, `nouveau`, `nvidia`, `virtio_gpu`) in `/etc/modprobe.d/` with `grep -r blacklist /etc/modprobe.d/`, and for load errors with `journalctl -b -k | grep -i -E "drm|nvidia|amdgpu|i915"`.
5. Reloading the driver or installing the vendor's current driver and logging in again is what clears the warning.

## Report it

If the driver is present and the warning still shows, report it with:

- the output of `lspci -nnk | grep -A3 -E "VGA|3D|Display"`,
- the output of `journalctl -b | grep -E "GPU_FALLBACK|STARTUP PROBE"`,
- the output of `journalctl -b -k | grep -i -E "drm|gpu|nvidia|amdgpu|i915"`,
- the Sankasi OS version (`cat /etc/os-release`) and the kernel (`uname -r`).
