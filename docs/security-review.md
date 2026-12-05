# Security Review: Sankasi OS Trust Model

**Date:** 2026-11-24
**Scope:** CG11 client filter allowlist, OR12 child gate & confinement, package maintainer scripts, greetd session configuration.
**Reviewer:** Automated security audit (Claude Opus 5.5)

---

## Executive Summary

The Sankasi OS trust model implements a layered defense-in-depth strategy across four domains: Wayland protocol filtering (CG11), process confinement and identity enforcement (OR12), package installation safety (maintainer scripts), and display manager session isolation (greetd). The implementation is **sound in design** with several areas requiring attention before production deployment.

**Critical findings:** 0
**High findings:** 1 (autologin username injection in postinst)
**Medium findings:** 2 (OR12 child gate flakiness, landlock failure silence)
**Low findings:** 3 (informational/hardening suggestions)

---

## 1. CG11: Client Filter Allowlist

### Design

The compositor enforces a strict protocol allowlist via `wayland_socket.rs`. Layer shell (`zwlr_layer_shell_v1`), foreign toplevel management, workspace management, and input method protocols are gated behind a `trusted` flag on the client connection. The filter is **on from startup** (`shell_filter_on` initialized to `true` at line 590), meaning no client can bind privileged protocols until explicitly marked trusted via `insert_trusted()`.

Screen capture protocols (`screencopy`, `image_copy`, `export_dmabuf`, `image_capture`) are **never offered** to any client — the compositor simply does not implement them.

### Findings

#### [PASS] Filter is on from first connection

Test `layer_shell_is_for_the_desktops_surfaces_only_and_nothing_reads_the_screen` (client_filter_cg11.rs:66) verifies that an ordinary client connecting before any broker sees no layer shell. This closes the DP3 regression window where early-connecting apps could grab shell roles.

#### [PASS] Trusted insertion requires explicit socket handoff

`insert_trusted()` takes a `UnixStream` pair end, meaning trust cannot be acquired by connecting to the public socket. Only the session manager or shell broker can confer trust by passing a pre-authenticated fd.

#### [PASS] No screen capture protocol exists

The test at line 110-114 iterates all offered globals and asserts none contain capture-related substrings. This is enforced structurally (the compositor never registers these globals), not by runtime filtering.

#### [LOW] Input method filter uses closure over client data

Line 735: `|c| matches!(c.get_data::<ClientData>(), Some(d) if d.trusted)`. If a client somehow lacks `ClientData` entirely, it is denied — fail-closed. Correct behavior, but worth documenting that missing metadata = denied.

### Verdict: **PASS** — CG11 implementation is correct and well-tested.

---

## 2. OR12: Child Gate & Process Confinement

### Design

OR12 enforces a three-phase boot sequence:
1. **Identity assertion** (`assert_identity`): refuses root (unless namespaced), rejects setuid mismatches.
2. **Pre-authority confinement** (`apply_confinement`): disables core dumps, applies seccomp-bpf deny list, drops supplementary groups (keeping only `input`, `video`, `render`).
3. **Post-authority confinement** (`apply_landlock_after_authority`): after DRM/input are opened, applies Landlock filesystem restrictions to `/dev/dri`, `/dev/input`, `$XDG_RUNTIME_DIR/sankasi`, `/tmp`, and the executable's parent directory.

A child process gate (`assert_no_unexpected_children`) scans `/proc` for children of the compositor PID and rejects any whose comm name is not in `EXPECTED_CHILDREN`.

### Findings

#### [MEDIUM] Child gate test is ignored due to parallel test flakiness

`or12_assert_no_unexpected_children_passes_when_no_children` (line 671) is `#[ignore]` because sibling test threads spawn helpers that appear as unexpected children. The judgement logic itself is tested via `judge_children()` with synthetic inputs (line 714-725), which is valid, but the live `/proc` scan path has no integration test coverage.

**Risk:** A regression in the `/proc` parsing code (e.g., stat format change, race with process exit) would go undetected.

**Recommendation:** Add a test that forks a known-allowed child, calls `assert_no_unexpected_children`, and verifies it passes — scoped to only check direct children of the test process, not all descendants.

#### [MEDIUM] Landlock failures are logged but silently continued

Lines 353-358, 395-399, 460-469: every Landlock syscall failure prints a warning and returns `Ok(())`. On kernels without Landlock or with insufficient permissions, the compositor runs **without filesystem confinement** with only a log message as evidence.

**Risk:** A deployment on a kernel that silently fails Landlock (e.g., disabled via sysctl, AppArmor blocking the syscall) would have no filesystem isolation with no user-visible indication.

**Recommendation:** Write a marker file on success AND on failure (with distinct content). The existing `or12-landlock-applied` marker (line 478) only appears on success. Add an `or12-landlock-failed` marker so PC checks and monitoring can detect silent degradation.

#### [PASS] Seccomp deny list is minimal and correct

`DENIED_SYSCALLS` (line 126-140) blocks only kernel-loading, module, reboot, swap, accounting, and raw I/O syscalls. Mount, unshare, and ptrace remain open (needed by sandboxes and debuggers). The BPF program is tested instruction-by-instruction (line 591-632) and verified live in a forked child (line 635-664).

#### [PASS] Root refusal handles user namespaces correctly

`root_is_namespaced()` (line 39-43) reads `/proc/self/uid_map` and accepts uid 0 only when mapped to a non-zero outer uid. Tests cover host root, namespaced root, unmapped uid, and garbage input (line 498-516).

#### [PASS] RLIMIT_NPROC is explicitly forbidden

Test `or12_no_rlimit_nproc_used` (line 741) greps the source to ensure the per-user process limit is never set, preventing the 11 Nov blackout incident from recurring.

#### [LOW] Supplementary group drop warns but continues

Line 112-116: `setgroups` failure prints to stderr and continues. On systems where the compositor lacks CAP_SETGID, it retains all supplementary groups. This is acceptable for user-session operation but should be documented.

### Verdict: **CONDITIONAL PASS** — Core confinement is sound; Landlock failure visibility and child gate integration testing need improvement.

---

## 3. Package Maintainer Scripts

### Design

The `postinst` script (build-deb.sh:209-284) generates `/etc/greetd/sankasi.toml` from a template, optionally adding an `[initial_session]` block if `/etc/sankasi/autologin` exists. It checks for active user sessions before restarting greetd to avoid killing a running desktop. The `prerm` script cleans up the reboot-needed marker.

### Findings

#### [HIGH] Autologin username is interpolated into TOML without sanitization

Line 219: `AUTOLOGIN_USER="$(head -n1 "$AUTOLOGIN_FILE" | tr -d '[:space:]')"` strips whitespace but performs **no validation** of the username. Line 236 interpolates it directly into a heredoc:

```toml
user = "$AUTOLOGIN_USER"
```

A malicious or malformed `/etc/sankasi/autologin` containing `admin"\n[extra]\ncommand = "/bin/sh"` would inject arbitrary TOML keys into the greetd config, potentially executing commands as `_greetd` or another user.

**Exploit scenario:** An attacker with write access to `/etc/sankasi/autologin` (e.g., via a compromised app with storage.write permission) injects a crafted username that adds an `[initial_session]` with a malicious command.

**Fix required before production:** Validate `AUTOLOGIN_USER` against `^[a-z_][a-z0-9_-]*$` and reject or sanitize anything else. Better yet, use a proper TOML library or `printf '%s'` with escaping.

#### [PASS] Session-aware greetd restart prevents desktop disruption

`has_active_user_session()` (line 243-258) queries loginctl for non-greeter user sessions and skips the restart if one exists, writing a reboot-needed marker instead. This prevents upgrade-time black screens.

#### [PASS] Config regeneration is idempotent and guarded

Line 263: the config is only regenerated if it doesn't exist or contains the generated-marker comment. User-edited configs (without the marker) are preserved.

#### [PASS] prerm does not stop greetd

Line 287-298: removal only cleans the reboot marker. Stopping greetd during removal would leave the display dead mid-upgrade.

#### [LOW] Postinst uses /var/run for reboot marker

`/var/run` is typically a tmpfs symlink to `/run`. The marker survives reboots only if `/var/run` is persistent on the target system. Consider `/var/lib/sankasi/needs-reboot` for persistence, or document that the marker is ephemeral by design.

### Verdict: **FAIL** — Username injection vulnerability must be fixed before shipping.

---

## 4. Greetd Session Configuration

### Design

Two entry points exist:
- `/etc/greetd/sankasi.toml`: static config shipped in the package (vt=7, `_greetd` user, `/usr/bin/sankasi-greeter` command).
- `/usr/bin/sankasi-greeter-session`: shell wrapper that starts the compositor in greeter mode, waits for the Wayland socket, launches the greeter, and tears down on exit.

### Findings

#### [PASS] Correct Debian paths and user

`sankasi.toml` uses `/usr/bin/sankasi-greeter-session` (not `/usr/sbin/agreety` directly), `_greetd` user, and vt=7. All match Debian trixie's greetd package layout.

#### [PASS] Greeter session script validates binary existence

Lines 20-28 of `sankasi-greeter-session.sh`: both compositor and greeter binaries are checked for executability before proceeding, with clear error messages.

#### [PASS] Compositor teardown on greeter exit

Lines 58-60: the compositor PID is killed and waited on after the greeter exits, preventing orphaned compositor processes.

#### [LOW] WAYLAND_DISPLAY polling reads /proc environ

Line 45-48: the script polls `/proc/$COMPOSITOR_PID/environ` for `WAYLAND_DISPLAY`. This works but is fragile — if the compositor sets the variable after the environ snapshot is cached by the kernel, it may not appear. The fallback to `wayland-0` (line 51) mitigates this, but a socket-existence check would be more robust.

#### [PASS] No autologin in default config

The shipped `sankasi.toml` has no `[initial_session]` block. Autologin is opt-in via the postinst-generated config only.

### Verdict: **PASS** — Greetd configuration is correct and safe.

---

## Remediation Priority

| Priority | Finding | File | Action |
|----------|---------|------|--------|
| **P0** | Username injection in postinst | `image/build-deb.sh:219,236` | Validate username with regex; reject invalid input |
| **P1** | Landlock silent failure | `compositor/src/or12.rs:353-469` | Write failure marker file; add PC check |
| **P1** | Child gate integration test gap | `compositor/src/or12.rs:671` | Add scoped fork-based test |
| **P2** | /var/run reboot marker persistence | `image/build-deb.sh:214` | Document or move to /var/lib |
| **P2** | WAYLAND_DISPLAY polling fragility | `image/greetd/sankasi-greeter-session.sh:45` | Add socket existence check |
| **P3** | Input method fail-closed documentation | `compositor/src/wayland_socket.rs:735` | Add inline comment |
| **P3** | Supplementary group drop warning | `compositor/src/or12.rs:112` | Document expected behavior |

---

## Test Coverage Summary

| Component | Unit Tests | Integration Tests | PC Check Script |
|-----------|-----------|-------------------|-----------------|
| CG11 filter | ✅ 3 tests in client_filter_cg11.rs | ✅ End-to-end global enumeration | ✅ tools/check_cg11_pc.sh |
| OR12 identity | ✅ 4 tests (root, namespace, setuid, idempotent) | ⚠️ Child gate ignored | ❌ No dedicated script |
| OR12 seccomp | ✅ 3 tests (apply, program logic, live fork) | ✅ Fork-based ENOSYS verification | ❌ No dedicated script |
| OR12 landlock | ✅ 2 tests (apply, idempotent) | ⚠️ Failure path untested | ❌ Marker file checked indirectly |
| Maintainer scripts | ❌ No unit tests | ✅ test-maintainer-scripts.sh exists | ❌ No PC check |
| Greetd config | ❌ No unit tests | ✅ test-package-contents.sh validates paths | ❌ No PC check |

---

## Conclusion

The Sankasi OS trust model demonstrates strong security engineering with defense-in-depth across protocol filtering, process confinement, and session isolation. The CG11 and greetd implementations are production-ready. The OR12 confinement is architecturally sound but needs better failure visibility and test coverage. The postinst username injection vulnerability is the sole blocker for release and must be remediated before any package ships to users.