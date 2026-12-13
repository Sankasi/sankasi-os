# the build host test VMs (BL5589)

Two Sankasi OS test VMs run on the build host under KVM/QEMU, so a review loop can run a screen tour on each in parallel and put them back to a clean
desktop in seconds. They never touch the test machine or the test laptop. Everything goes through one script, `tools/vm/pc1-test-vm.sh`.

| | |
|---|---|
| Where | the build host only. Images and state in `/srv/sankasi/test-vms` (override `TESTVM_DIR`) |
| Guest | the installed Sankasi OS (alpha ISO), UEFI, virtio-gpu 1920x1080, virtio keyboard and tablet |
| Size | 4 vCPU, 8 GB RAM each (`TESTVM_SMP`, `TESTVM_MEM`); disk 24 GB qcow2 overlay on the shared base |
| Priority | every QEMU runs under `nice -n 10`, so the builders stay fast |
| Network | QEMU user-mode net (guest can reach the internet for apt); ssh forwarded to `127.0.0.1:2231` (VM 1) and `127.0.0.1:2232` (VM 2) |
| Login | user `sankasi`, ssh key `/srv/sankasi/test-vms/id_ed25519` (no password login over ssh); the session auto-logs in |

## Commands

```
tools/vm/pc1-test-vm.sh base [--iso PATH]      # once: install the ISO onto a blank qcow2 and make it scriptable
tools/vm/pc1-test-vm.sh init [1|2]             # cold-boot, wait for the desktop, save the clean snapshot "base"
tools/vm/pc1-test-vm.sh up [1|2]               # start (restores snapshot base when there is one)
tools/vm/pc1-test-vm.sh down [1|2]
tools/vm/pc1-test-vm.sh reset [1|2]            # back to snapshot base: empty overlay + restored RAM
tools/vm/pc1-test-vm.sh install <debs-dir> [1|2]   # dpkg the loop's debs into the VM and restart the session
tools/vm/pc1-test-vm.sh tour <out-dir> [1|2]   # tools/pc3/screen-tour.sh inside; PNGs copied to <out-dir>/vmN/
tools/vm/pc1-test-vm.sh status | shot <n> <file.png> | ssh <n> [cmd]
```

A loop lane is: `reset` -> `install <loop debs>` -> `tour <dir>`. With no VM number the command runs on both VMs (the tour runs on both at once).

## How it works

* **Base image** (`base`): the release ISO boots in QEMU, the unattended installer (`sankasi-installer --unattended --offline`, the same path as
  `tools/vm/check-ca5-install.sh`) installs onto a blank 24 GB qcow2. Then, from the live root shell and a chroot on the installed root
  (`tools/vm/pc1_vm_setup.py`): openssh-server and grim are installed, the test key is authorised, `sankasi` gets passwordless sudo, `_greetd`
  joins `dialout`, `/etc/sankasi/autologin` and a greetd `initial_session` log `sankasi` straight into the Sankasi session, and a
  `pam_permit` rule in `/etc/pam.d/sankasi-login` lets greetd's `pam_setcred` accept that auto-login (stock Debian PAM answers `PERM_DENIED`).
  That rule makes the VM accept any password: they are throwaway test VMs, never put one on a network that matters.
* **Snapshot "base"** (`init`): each VM boots from its own qcow2 overlay of the base image. At the settled desktop the VM is paused, its RAM is
  saved with QMP `migrate exec:` to `vmN/snap-base/state.mig`, and the overlay becomes `vmN/snap-base/disk.qcow2` (with the OVMF variables).
* **Reset**: stop the QEMU pid we started (from its pidfile; never `pkill`), create a new empty overlay backed by the snapshot disk, and start QEMU
  with `-incoming exec:cat state.mig`. The guest resumes at the clean desktop; the clock is then set from the host.
* **install**: copies the `*.deb` files (not `-dbgsym`) over scp, `apt-get install` them (dependencies come over the user-mode net), re-applies the
  auto-login PAM rule if the package replaced it, and restarts greetd so the new binaries run.
* **tour**: copies `tools/pc3` into the VM and runs `screen-tour.sh` with `TOUR_UID/TOUR_USER/TOUR_HOME` set for the VM user, then copies
  `~/tour/*.png` back.

## Rules

Never use `pkill`/`killall`: the script kills only the QEMU pid in `vmN/pid`. Never run the tools against the test machine or the test laptop. Snapshots are rebuilt
with `init` after a new base image; `reset` and `up` never change the base.

## Measured (the build host, 11 Dec 2026, alpha.8 base, two VMs, builders running)

| Step | Time |
|---|---|
| `base` (unattended install of the alpha.8 ISO, chroot setup, first boot) | 3 min 6 s, once |
| Cold boot to the desktop (`init`, per VM) | 5.7 s |
| `reset` (new overlay + restored RAM state, per VM) | 1.2 to 3.4 s |
| `install <alpha.8 debs>` (25 debs, both VMs in parallel, includes reboot and session restart) | 2 min 50 s |
| `tour` (both VMs in parallel) | 10 min 12 s, 43 screenshots per VM (37 of the 46 manifest steps; the rest are `-settled` pairs) |
| Snapshot size | 1.1 GB RAM state per VM |

## What the VM tour needed (found while closing BL5589)

Most of it was the tour scripts, which also affects the test machine: loop 59 on the test machine misses the same eight 04-bar captures and the overview.

* `screen-tour.sh` bar steps clicked the icon and then called `cap_reset_retry`, whose first action is `clean_up` (Escape closes every open popover), so
  every bar capture found the bare desktop. The click is now the setup of the capture (`bar_open`).
* `tour-state.py` looked for the Overview group under `tree`; the compositor reports it under `window_management`. The overview was open in the
  screenshot but reported closed, so the tour toggled it shut.
* `sk-click.py` used `socket` without importing it (the pointer daemon never started), and its pointer verbs never used the daemon; on a host where
  `/dev/uinput` is root-only (the VMs) a per-click device cannot even be created. The verbs now go through the daemon when it runs.
* The Alt+Tab switcher and the Super shortcut overlay held their modifier with a per-call uinput keyboard (`sk-click.py seq`) or with a `--hold` the
  key daemon ignores. They now use the daemon's HOLD/RELEASE verbs. `sk-press` gives a chord's keys a longer gap when `/etc/sankasi/test-vm` exists:
  the CPU compositor logs "event processing lagging behind by 90ms".
* VM side (base image): polkit lets the test user lock and unlock the session over ssh (`Interactive authentication required` otherwise, and a
  locked session made every later step fail); a second account (`ann`) so the lock screen offers Switch User; two keyboard layouts; `python3-pil`
  for the motion steps; `grim`, `python3-evdev`, `/etc/sankasi/test-input`.

## The VM tour with the full app set (12 Dec 2026)

The base image has only Files; `install <debs-dir>` with a loop's debs (for example `/srv/sankasi/loop62-debs`) adds Settings, Terminal, Store,
Firefox and the rest, and then a freshly built top bar, compositor and greeter can be copied over `/usr/bin` (`tools/vm/deploy2.sh <target-debug-dir>
<debs-dir> 1 2` does reset, install, overlay and reboot). `TOUR_STEPS=id1,id2 pc1-test-vm.sh tour <out> 1` runs only those steps.
Result of the last full tour, on both VMs: 45 of 46 steps captured. What had to be fixed to get there: the bell popover was opened before its own
cleanup closed it; `reduce on` needed a `begin`; the typing and browsing proofs read a guessed socket path and used keys (`-`, `.`, `:`) sk-press did
not know, and proved nothing about a client's text (they now check what the typed text DID: a file the shell creates, a request the browser makes
to the tour's own server, `tour-web.py`); the Tab and Alt+F4 taps used a uinput device made per call, which a VM does not attach in time (they go
through the key daemon on a VM); apps of earlier steps stayed open behind later captures (killed at each step's start, except for the switcher
steps, which use the two windows of the step before); the VM's offline chip (`sankasi-network-tooltip`) is not a popover a step opened.

Not captured: `50-browse` passes alone and after the motion steps, but not after `44-snap-preview` or `45-alt-tab` (the typed address never reaches
Firefox; cause not found). Captured but identical to each other, so reported as duplicates: `40-motion-window-open` / `-settled`, `41`, `42`, `43` (the
timed mid-animation grabs land after the animation on a CPU-rendered VM), `10-files-sidebar` on one VM, `12-store-grid` on one VM.
