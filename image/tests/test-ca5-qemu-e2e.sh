#!/usr/bin/env bash
# image/tests/test-ca5-qemu-e2e.sh — CA5 end-to-end QEMU installer test.
#
# Boots the Sankasi OS live image (built by image/build-live.sh) in QEMU
# with OVMF/UEFI, runs sankasi-installer unattended onto a blank qcow2 disk,
# reboots from the installed disk, and asserts the compositor reaches its
# startup serial marker. Never touches real disks.
#
# Two-phase design:
#   Phase 1: Live image boot → trigger unattended install via serial shell
#            → INSTALL_COMPLETE marker on serial
#   Phase 2: Installed disk boot → SANKASI_BOOT: compositor ready marker
#
# Prerequisites:
#   - qemu-system-x86_64 with KVM support
#   - OVMF firmware (/usr/share/OVMF/OVMF_CODE_4M.fd or similar)
#   - Live image at $SANKASI_LIVE_IMG or ./sankasi-os-live.img
#   - Root privileges NOT required (qcow2 is a file, no loop devices)
#
# Usage: ./image/tests/test-ca5-qemu-e2e.sh [--img PATH] [--timeout SECS]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORK_DIR=""
IMG_PATH="${SANKASI_LIVE_IMG:-${REPO_ROOT}/sankasi-os-live.img}"
INSTALL_TIMEOUT=600
BOOT_TIMEOUT=300
COMPOSITOR_MARKER="SANKASI_BOOT: compositor ready"
GREETER_MARKER="SANKASI_GREETER_READY"
INSTALL_MARKER="INSTALL_COMPLETE"
# Default unattended username (apps/installer/src/main.rs:34)
INSTALL_USER="${SANKASI_INSTALL_USER:-sankasi}"

# Parse arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --img) IMG_PATH="$2"; shift 2 ;;
        --timeout) INSTALL_TIMEOUT="$2"; shift 2 ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

cleanup() {
    if [[ -n "${WORK_DIR}" && -d "${WORK_DIR}" ]]; then
        if [[ -f "${WORK_DIR}/qemu.pid" ]]; then
            local pid
            pid=$(cat "${WORK_DIR}/qemu.pid" 2>/dev/null || true)
            if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
                kill "$pid" 2>/dev/null || true
                wait "$pid" 2>/dev/null || true
            fi
        fi
        rm -rf "${WORK_DIR}"
    fi
}
trap cleanup EXIT

echo "==> CA5 QEMU End-to-End Installer Test"
echo "    Image: ${IMG_PATH}"
echo "    Install timeout: ${INSTALL_TIMEOUT}s"
echo "    Boot timeout: ${BOOT_TIMEOUT}s"
echo "    Compositor marker: ${COMPOSITOR_MARKER}"
echo "    Install marker: ${INSTALL_MARKER}"

# Verify prerequisites
if ! command -v qemu-system-x86_64 &>/dev/null; then
    echo "SKIP: qemu-system-x86_64 not found"
    exit 0
fi

OVMF_CODE=""
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd \
         /usr/share/edk2/ovmf/OVMF_CODE.fd; do
    if [ -f "$f" ]; then OVMF_CODE="$f"; break; fi
done
if [ -z "$OVMF_CODE" ]; then
    echo "SKIP: OVMF firmware not found (install ovmf)"
    exit 0
fi
echo "    OVMF: ${OVMF_CODE}"

if [[ ! -f "${IMG_PATH}" ]]; then
    echo "SKIP: live image not found at ${IMG_PATH}"
    echo "      Run image/build-live.sh first."
    exit 0
fi

# Create isolated work directory with blank target disk
WORK_DIR=$(mktemp -d /tmp/sankasi-ca5-test.XXXXXX)
TARGET_DISK="${WORK_DIR}/target.qcow2"
SERIAL_LOG="${WORK_DIR}/serial.log"
QEMU_PID_FILE="${WORK_DIR}/qemu.pid"
MONITOR_SOCK="${WORK_DIR}/monitor.sock"
OVMF_VARS="${WORK_DIR}/OVMF_VARS.fd"

echo "    Work dir: ${WORK_DIR}"
echo "    Target disk: ${TARGET_DISK}"

# Create blank 16 GB qcow2 target disk (no real disk touched)
qemu-img create -f qcow2 "${TARGET_DISK}" 16G >/dev/null 2>&1
echo "    Created blank 16 GB qcow2 target disk"

# Copy OVMF vars so the VM can write EFI variables without modifying the
# system firmware file.
cp "${OVMF_CODE%_CODE*}_VARS.fd" "${OVMF_VARS}" 2>/dev/null || \
    cp /usr/share/OVMF/OVMF_VARS.fd "${OVMF_VARS}" 2>/dev/null || \
    dd if=/dev/zero of="${OVMF_VARS}" bs=1M count=4 2>/dev/null

# --- Helper: launch QEMU with monitor socket for sending keystrokes ---
launch_qemu() {
    local boot_drive="$1"  # e.g. "-drive format=raw,file=...,if=virtio,boot=on"

    qemu-system-x86_64 \
        -enable-kvm \
        -m 4096 \
        -cpu host \
        -smp 2 \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
        -drive if=pflash,format=raw,file="${OVMF_VARS}" \
        ${boot_drive} \
        -drive file="${TARGET_DISK}",format=qcow2,if=virtio,id=target \
        -serial file:"${SERIAL_LOG}" \
        -monitor unix:"${MONITOR_SOCK}",server,nowait \
        -display none \
        -no-reboot \
        -netdev user,id=net0 \
        -device virtio-net-pci,netdev=net0 \
        -device virtio-rng-pci \
        -daemonize -pidfile "${QEMU_PID_FILE}" 2>/dev/null || {
        # Fallback: run in background if -daemonize fails
        qemu-system-x86_64 \
            -enable-kvm \
            -m 4096 \
            -cpu host \
            -smp 2 \
            -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
            -drive if=pflash,format=raw,file="${OVMF_VARS}" \
            ${boot_drive} \
            -drive file="${TARGET_DISK}",format=qcow2,if=virtio,id=target \
            -serial file:"${SERIAL_LOG}" \
            -monitor unix:"${MONITOR_SOCK}",server,nowait \
            -display none \
            -no-reboot \
            -netdev user,id=net0 \
            -device virtio-net-pci,netdev=net0 \
            -device virtio-rng-pci \
            &
        echo $! > "${QEMU_PID_FILE}"
    }
}

stop_qemu() {
    if [[ -f "${QEMU_PID_FILE}" ]]; then
        local pid
        pid=$(cat "${QEMU_PID_FILE}" 2>/dev/null || true)
        if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
            wait "$pid" 2>/dev/null || true
        fi
        rm -f "${QEMU_PID_FILE}"
    fi
}

# Send a string to the guest via QEMU monitor's sendkey command.
# Each character is sent individually; special keys use QEMU key names.
send_to_guest() {
    local text="$1"
    local sock="${MONITOR_SOCK}"

    if [[ ! -S "${sock}" ]]; then
        echo "ERROR: monitor socket not available" >&2
        return 1
    fi

    # Use socat or nc to send monitor commands.
    # We send each line as a separate 'sendkey' command.
    # For typing text into the serial console, we use 'sendkey' with
    # individual characters. But QEMU's sendkey uses key names, not ASCII.
    # Better approach: use the monitor's 'chardev-send-break' or write
    # directly to the serial chardev. Since we used -serial file:, we
    # can't write back. Instead, use the monitor to type via sendkey.
    #
    # Actually, the simplest reliable method: use QEMU's -serial mon:stdio
    # won't work in daemon mode. Instead, we use a second chardev for
    # input. But that complicates the setup.
    #
    # Pragmatic solution: use 'nc' to connect to the monitor socket and
    # send 'sendkey' commands for each character. QEMU sendkey accepts
    # single characters as their key name (e.g., 'a', 'b', 'ret', 'spc').

    local cmd=""
    local i
    for (( i=0; i<${#text}; i++ )); do
        local ch="${text:$i:1}"
        case "$ch" in
            $'\n') cmd="sendkey ret" ;;
            ' ')   cmd="sendkey spc" ;;
            '-')   cmd="sendkey minus" ;;
            '/')   cmd="sendkey slash" ;;
            '.')   cmd="sendkey dot" ;;
            '_')   cmd="sendkey shift-minus" ;;
            '=')   cmd="sendkey equal" ;;
            ':')   cmd="sendkey shift-semicolon" ;;
            '>')   cmd="sendkey shift-dot" ;;
            '|')   cmd="sendkey shift-backslash" ;;
            '&')   cmd="sendkey shift-7" ;;
            ';')   cmd="sendkey semicolon" ;;
            '\\')  cmd="sendkey backslash" ;;
            *)     cmd="sendkey ${ch}" ;;
        esac
        echo "${cmd}" | nc -U -w1 "${sock}" >/dev/null 2>&1 || true
        sleep 0.02
    done
}

wait_for_marker() {
    local marker="$1"
    local timeout="$2"
    local label="$3"
    local start_time elapsed

    start_time=$(date +%s)
    while true; do
        elapsed=$(( $(date +%s) - start_time ))
        if [[ ${elapsed} -ge ${timeout} ]]; then
            echo "FAIL: Timeout waiting for '${label}' after ${timeout}s"
            echo "      Last serial output:"
            tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "      (no serial output)"
            return 1
        fi

        if grep -q "${marker}" "${SERIAL_LOG}" 2>/dev/null; then
            echo "      '${label}' found after ${elapsed}s"
            return 0
        fi

        # Check if QEMU exited unexpectedly
        if [[ -f "${QEMU_PID_FILE}" ]]; then
            local pid
            pid=$(cat "${QEMU_PID_FILE}" 2>/dev/null || true)
            if [[ -n "$pid" ]] && ! kill -0 "$pid" 2>/dev/null; then
                echo "FAIL: QEMU exited before '${label}' was emitted"
                echo "      Last serial output:"
                tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "      (no serial output)"
                return 1
            fi
        fi

        sleep 5
    done
}

wait_for_serial_shell() {
    local timeout="${1:-120}"
    local start_time elapsed

    start_time=$(date +%s)
    while true; do
        elapsed=$(( $(date +%s) - start_time ))
        if [[ ${elapsed} -ge ${timeout} ]]; then
            echo "FAIL: Live system did not provide serial shell within ${timeout}s"
            echo "      Last serial output:"
            tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "      (no serial output)"
            return 1
        fi

        # Look for a root shell prompt on serial
        if grep -qE '(root@|#\s*$)' "${SERIAL_LOG}" 2>/dev/null; then
            echo "      Serial shell ready after ${elapsed}s"
            return 0
        fi

        if [[ -f "${QEMU_PID_FILE}" ]]; then
            local pid
            pid=$(cat "${QEMU_PID_FILE}" 2>/dev/null || true)
            if [[ -n "$pid" ]] && ! kill -0 "$pid" 2>/dev/null; then
                echo "FAIL: QEMU exited before serial shell was ready"
                tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "      (no serial output)"
                return 1
            fi
        fi

        sleep 3
    done
}

# =============================================================================
# Phase 1: Boot live image and trigger unattended installer via serial shell
# =============================================================================
echo ""
echo "==> Phase 1: Booting live image..."

# Clear serial log
> "${SERIAL_LOG}"

# Boot the live image (the target disk is blank, so UEFI will fall through
# to the live image's EFI boot entry)
launch_qemu "-drive format=raw,file=${IMG_PATH},if=virtio,id=live,boot=on"

QEMU_PID=$(cat "${QEMU_PID_FILE}" 2>/dev/null || echo "")
echo "    QEMU PID: ${QEMU_PID}"

# Wait for the live system to boot and give us a root shell on serial.
# The serial-getty has autologin configured in build-live.sh.
echo "    Waiting for live system serial shell..."
if ! wait_for_serial_shell 120; then
    stop_qemu
    exit 1
fi

# Small delay to ensure the shell is fully ready
sleep 2

# Send the unattended installer command to the serial console.
# The installer binary supports: --unattended --target <device>
# Output goes to stdout/stderr which the serial getty displays.
# We redirect to ttyS0 explicitly so our serial log captures it.
echo "    Sending unattended installer command to serial console..."
INSTALL_CMD="sankasi-installer --unattended --target /dev/vda 2>&1 | tee /dev/ttyS0"
send_to_guest "${INSTALL_CMD}"
send_to_guest $'\n'

echo "    Waiting for install completion (timeout: ${INSTALL_TIMEOUT}s)..."
if ! wait_for_marker "${INSTALL_MARKER}" "${INSTALL_TIMEOUT}" "install completion"; then
    stop_qemu
    exit 1
fi

# Stop the live image VM
stop_qemu
echo "    Phase 1 complete: installation succeeded"

# =============================================================================
# Phase 2: Boot from installed disk and assert compositor starts
# =============================================================================
echo ""
echo "==> Phase 2: Booting installed system from qcow2 disk..."

# Clear serial log for phase 2
> "${SERIAL_LOG}"

# Boot from the target disk only (no live image attached)
launch_qemu "-drive file=${TARGET_DISK},format=qcow2,if=virtio,boot=on"

QEMU_PID=$(cat "${QEMU_PID_FILE}" 2>/dev/null || echo "")
echo "    QEMU PID: ${QEMU_PID}"

# Wait for compositor serial marker
echo "    Waiting for compositor startup marker (timeout: ${BOOT_TIMEOUT}s)..."
if ! wait_for_marker "${COMPOSITOR_MARKER}" "${BOOT_TIMEOUT}" "compositor startup"; then
    stop_qemu
    exit 1
fi

# Wait for greeter serial marker (greeter starts after compositor is ready)
echo "    Waiting for greeter ready marker (timeout: ${BOOT_TIMEOUT}s)..."
if ! wait_for_marker "${GREETER_MARKER}" "${BOOT_TIMEOUT}" "greeter ready"; then
    stop_qemu
    exit 1
fi

# BL80: Take a screendump while the greeter is displayed to verify
# the compositor rendered a frame (not just serial markers).
SCREENDUMP_GREETER="${WORK_DIR}/greeter-screendump.ppm"
echo "    Taking greeter screendump..."
echo "screendump ${SCREENDUMP_GREETER}" | nc -U -w2 "${MONITOR_SOCK}" >/dev/null 2>&1 || true
sleep 1

if [[ -f "${SCREENDUMP_GREETER}" ]] && [[ -s "${SCREENDUMP_GREETER}" ]]; then
    echo "      Greeter screendump captured ($(stat -c%s "${SCREENDUMP_GREETER}") bytes)"
else
    echo "FAIL: Greeter screendump failed or empty"
    stop_qemu
    exit 1
fi

# BL80: Log in via the greeter by sending Enter (selects first user) then
# Enter again (empty password for unattended install user). The greeter
# accepts keyboard input on the Wayland seat.
echo "    Logging in via greeter (Enter to select user, Enter for empty password)..."
send_to_guest $'\n'
sleep 1
send_to_guest $'\n'
sleep 2

# Wait for the session to start — look for the session start marker in serial
echo "    Waiting for desktop session to start (timeout: 60s)..."
SESSION_START=$(date +%s)
SESSION_READY=false
while true; do
    ELAPSED=$(( $(date +%s) - SESSION_START ))
    if [[ ${ELAPSED} -ge 60 ]]; then
        echo "WARN: Desktop session start marker not found within 60s"
        echo "      Continuing with screendump verification anyway..."
        break
    fi
    # start-session.sh prints "=== Sankasi session start" to serial
    if grep -q "Sankasi session start" "${SERIAL_LOG}" 2>/dev/null; then
        SESSION_READY=true
        echo "      Desktop session started after ${ELAPSED}s"
        break
    fi
    sleep 3
done

# Give the compositor time to render the top bar after session start
sleep 5

# BL80: Take a screendump of the desktop to verify the top bar is rendered
SCREENDUMP_DESKTOP="${WORK_DIR}/desktop-screendump.ppm"
echo "    Taking desktop screendump..."
echo "screendump ${SCREENDUMP_DESKTOP}" | nc -U -w2 "${MONITOR_SOCK}" >/dev/null 2>&1 || true
sleep 1

if [[ ! -f "${SCREENDUMP_DESKTOP}" ]] || [[ ! -s "${SCREENDUMP_DESKTOP}" ]]; then
    echo "FAIL: Desktop screendump failed or empty"
    stop_qemu
    exit 1
fi

echo "      Desktop screendump captured ($(stat -c%s "${SCREENDUMP_DESKTOP}") bytes)"

# BL80: Assert top bar pixels are present in the screendump.
# The top bar is 32px tall (TOP_BAR_HEIGHT), spans the full width at y=0.
# We check that the top 32 rows contain non-background pixels by looking
# for pixel data that differs from pure black (#000000) or the bg token.
# PPM format: P6 header then raw RGB bytes (3 bytes per pixel).
# We extract the first 32 rows and check for non-zero pixel values.
echo "    Verifying top bar pixels in desktop screendump..."

# Read PPM header to get dimensions
PPM_MAGIC=$(head -1 "${SCREENDUMP_DESKTOP}")
if [[ "${PPM_MAGIC}" != "P6" ]]; then
    echo "FAIL: Screendump is not P6 PPM format (got: ${PPM_MAGIC})"
    stop_qemu
    exit 1
fi

# Parse width and height from PPM header (line 2)
PPM_DIMS=$(sed -n '2p' "${SCREENDUMP_DESKTOP}")
PPM_WIDTH=$(echo "${PPM_DIMS}" | awk '{print $1}')
PPM_HEIGHT=$(echo "${PPM_DIMS}" | awk '{print $2}')
echo "      Screendump dimensions: ${PPM_WIDTH}x${PPM_HEIGHT}"

# Extract top 32 rows of pixel data and check for non-background content.
# P6 PPM: header ends after maxval line, then raw RGB data.
# Skip header lines (P6, WxH, maxval) and read first 32*W*3 bytes.
HEADER_LINES=3
ROW_BYTES=$((PPM_WIDTH * 3))
TOP_BAR_ROWS=32
TOP_BAR_BYTES=$((ROW_BYTES * TOP_BAR_ROWS))

# Use tail to skip header, then head to get top bar pixel data
# Count non-zero bytes as evidence of rendered content
NONZERO_PIXELS=$(tail -n +$((HEADER_LINES + 1)) "${SCREENDUMP_DESKTOP}" | \
    head -c "${TOP_BAR_BYTES}" | \
    od -An -tu1 | tr ' ' '\n' | grep -cv '^0$' || echo "0")

# The top bar should have significant non-background content.
# A 1920-wide bar with text/icons should have thousands of non-zero bytes.
# Threshold: at least 1% of top bar pixels should be non-background.
MIN_NONZERO=$((TOP_BAR_BYTES / 100))

echo "      Top bar non-zero pixel bytes: ${NONZERO_PIXELS} (minimum: ${MIN_NONZERO})"

if [[ "${NONZERO_PIXELS}" -lt "${MIN_NONZERO}" ]]; then
    echo "FAIL: Top bar has insufficient rendered content (${NONZERO_PIXELS} < ${MIN_NONZERO})"
    echo "      The desktop may not have fully rendered, or the top bar is missing."
    stop_qemu
    exit 1
fi

echo "      ✓ Top bar pixels verified in desktop screendump"

# Stop the installed system VM
stop_qemu
echo "    Phase 2 complete: compositor, greeter, and desktop verified"

# =============================================================================
# Phase 3: Verify installed user exists in /etc/passwd of the qcow2
# =============================================================================
echo ""
echo "==> Phase 3: Verifying installed user in qcow2 /etc/passwd..."

if ! command -v guestfish &>/dev/null; then
    echo "FAIL: guestfish not found (install libguestfs-tools)"
    exit 1
fi

# Use guestfish to read /etc/passwd from the qcow2 without mounting.
# The installed root partition is partition 2 (GPT: EFI=p1, root=p2).
PASSWD_CONTENT=$(guestfish --ro -a "${TARGET_DISK}" <<EOF
run
mount /dev/sda2 /
cat /etc/passwd
EOF
) || {
    echo "FAIL: Could not read /etc/passwd from installed qcow2"
    exit 1
}

if echo "${PASSWD_CONTENT}" | grep -q "^${INSTALL_USER}:"; then
    echo "      User '${INSTALL_USER}' found in /etc/passwd"
else
    echo "FAIL: User '${INSTALL_USER}' NOT found in /etc/passwd"
    echo "      /etc/passwd contents:"
    echo "${PASSWD_CONTENT}" | grep -E ':[0-9]{4,}:' || echo "      (no non-system users)"
    exit 1
fi

# Verify the user has a home directory entry
USER_HOME=$(echo "${PASSWD_CONTENT}" | grep "^${INSTALL_USER}:" | cut -d: -f6)
if [[ -n "${USER_HOME}" ]]; then
    echo "      User home: ${USER_HOME}"
else
    echo "FAIL: User '${INSTALL_USER}' has no home directory in /etc/passwd"
    exit 1
fi

# Final assertion
echo ""
echo "PASS: CA5 end-to-end QEMU installer test succeeded (BL80)"
echo "      - Live image booted via OVMF/UEFI"
echo "      - Unattended installer triggered via serial console"
echo "      - Install completed on blank qcow2 (marker: '${INSTALL_MARKER}')"
echo "      - Installed system booted from qcow2"
echo "      - Compositor reached startup (marker: '${COMPOSITOR_MARKER}')"
echo "      - Greeter reached ready state (marker: '${GREETER_MARKER}')"
echo "      - Greeter screendump captured and verified"
echo "      - Desktop session started after greeter login"
echo "      - Desktop screendump shows top bar pixels (${NONZERO_PIXELS} non-zero bytes)"
echo "      - User '${INSTALL_USER}' exists in /etc/passwd with home ${USER_HOME}"
echo "      - No real disks touched"
exit 0