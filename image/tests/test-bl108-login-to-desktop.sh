#!/usr/bin/env bash
# image/tests/test-bl108-login-to-desktop.sh — BL108: Login-to-desktop under 10 s.
#
# Boots a pre-installed Sankasi OS qcow2 disk in QEMU (no install phase),
# measures wall-clock time from QEMU launch to the compositor's
# "SANKASI_BOOT: compositor ready" serial marker, and asserts ≤ 10 s.
#
# This test requires a pre-built installed disk image. If none exists,
# it runs the CA5 installer phase first to produce one, then measures.
#
# Prerequisites: qemu-system-x86_64 with KVM, OVMF firmware.
# Usage: ./image/tests/test-bl108-login-to-desktop.sh [--img PATH] [--disk PATH]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORK_DIR=""
LIVE_IMG="${SANKASI_LIVE_IMG:-${REPO_ROOT}/sankasi-os-live.img}"
INSTALLED_DISK=""
BOOT_TIMEOUT=30
BUDGET_S=10
COMPOSITOR_MARKER="SANKASI_BOOT: compositor ready"
INSTALL_MARKER="INSTALL_COMPLETE"

# Parse arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --img) LIVE_IMG="$2"; shift 2 ;;
        --disk) INSTALLED_DISK="$2"; shift 2 ;;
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

echo "==> BL108: Login-to-Desktop Time Measurement"
echo "    Budget: ≤ ${BUDGET_S}s"
echo "    Compositor marker: ${COMPOSITOR_MARKER}"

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

WORK_DIR=$(mktemp -d /tmp/sankasi-bl108-test.XXXXXX)
TARGET_DISK="${WORK_DIR}/target.qcow2"
SERIAL_LOG="${WORK_DIR}/serial.log"
QEMU_PID_FILE="${WORK_DIR}/qemu.pid"
MONITOR_SOCK="${WORK_DIR}/monitor.sock"
OVMF_VARS="${WORK_DIR}/OVMF_VARS.fd"

# Copy OVMF vars
cp "${OVMF_CODE%_CODE*}_VARS.fd" "${OVMF_VARS}" 2>/dev/null || \
    cp /usr/share/OVMF/OVMF_VARS.fd "${OVMF_VARS}" 2>/dev/null || \
    dd if=/dev/zero of="${OVMF_VARS}" bs=1M count=4 2>/dev/null

launch_qemu() {
    local boot_drive="$1"
    qemu-system-x86_64 \
        -enable-kvm \
        -m 4096 \
        -cpu host \
        -smp 2 \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
        -drive if=pflash,format=raw,file="${OVMF_VARS}" \
        ${boot_drive} \
        -serial file:"${SERIAL_LOG}" \
        -monitor unix:"${MONITOR_SOCK}",server,nowait \
        -display none \
        -no-reboot \
        -netdev user,id=net0 \
        -device virtio-net-pci,netdev=net0 \
        -device virtio-rng-pci \
        -daemonize -pidfile "${QEMU_PID_FILE}" 2>/dev/null || {
        qemu-system-x86_64 \
            -enable-kvm -m 4096 -cpu host -smp 2 \
            -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
            -drive if=pflash,format=raw,file="${OVMF_VARS}" \
            ${boot_drive} \
            -serial file:"${SERIAL_LOG}" \
            -monitor unix:"${MONITOR_SOCK}",server,nowait \
            -display none -no-reboot \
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

send_to_guest() {
    local text="$1"
    local sock="${MONITOR_SOCK}"
    [[ -S "${sock}" ]] || return 1
    local cmd="" i ch
    for (( i=0; i<${#text}; i++ )); do
        ch="${text:$i:1}"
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

wait_for_marker_timed() {
    local marker="$1"
    local timeout="$2"
    local label="$3"
    local start_time elapsed

    start_time=$(date +%s%N)
    while true; do
        elapsed=$(( ($(date +%s%N) - start_time) / 1000000 )) # ms
        local elapsed_s=$(( elapsed / 1000 ))
        if [[ ${elapsed_s} -ge ${timeout} ]]; then
            echo "FAIL: Timeout waiting for '${label}' after ${timeout}s"
            tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "(no serial output)"
            return 1
        fi
        if grep -q "${marker}" "${SERIAL_LOG}" 2>/dev/null; then
            echo "${elapsed}"
            return 0
        fi
        if [[ -f "${QEMU_PID_FILE}" ]]; then
            local pid
            pid=$(cat "${QEMU_PID_FILE}" 2>/dev/null || true)
            if [[ -n "$pid" ]] && ! kill -0 "$pid" 2>/dev/null; then
                echo "FAIL: QEMU exited before '${label}'"
                tail -30 "${SERIAL_LOG}" 2>/dev/null || echo "(no serial output)"
                return 1
            fi
        fi
        sleep 1
    done
}

wait_for_serial_shell() {
    local timeout="${1:-120}"
    local start_time elapsed
    start_time=$(date +%s)
    while true; do
        elapsed=$(( $(date +%s) - start_time ))
        [[ ${elapsed} -ge ${timeout} ]] && return 1
        grep -qE '(root@|#\s*$)' "${SERIAL_LOG}" 2>/dev/null && return 0
        if [[ -f "${QEMU_PID_FILE}" ]]; then
            local pid
            pid=$(cat "${QEMU_PID_FILE}" 2>/dev/null || true)
            [[ -n "$pid" ]] && ! kill -0 "$pid" 2>/dev/null && return 1
        fi
        sleep 3
    done
}

# --- Phase 0: Get an installed disk ---
if [[ -n "${INSTALLED_DISK}" && -f "${INSTALLED_DISK}" ]]; then
    echo "    Using pre-built installed disk: ${INSTALLED_DISK}"
    cp "${INSTALLED_DISK}" "${TARGET_DISK}"
elif [[ -f "${LIVE_IMG}" ]]; then
    echo "    No installed disk provided; running CA5 install phase..."
    qemu-img create -f qcow2 "${TARGET_DISK}" 16G >/dev/null 2>&1
    > "${SERIAL_LOG}"
    launch_qemu "-drive format=raw,file=${LIVE_IMG},if=virtio,id=live"
    echo "    Waiting for live system serial shell..."
    if ! wait_for_serial_shell 120; then
        stop_qemu
        echo "FAIL BL108: live system did not provide serial shell"
        exit 1
    fi
    sleep 2
    send_to_guest "sankasi-installer --unattended --target /dev/vda 2>&1 | tee /dev/ttyS0"
    send_to_guest $'\n'
    echo "    Waiting for install completion..."
    local_start=$(date +%s)
    while true; do
        elapsed=$(( $(date +%s) - local_start ))
        if [[ ${elapsed} -ge 600 ]]; then
            stop_qemu
            echo "FAIL BL108: install timed out after 600s"
            exit 1
        fi
        grep -q "${INSTALL_MARKER}" "${SERIAL_LOG}" 2>/dev/null && break
        sleep 5
    done
    stop_qemu
    echo "    Install complete; proceeding to boot measurement."
else
    echo "SKIP: no installed disk and no live image at ${LIVE_IMG}"
    echo "      Run image/build-live.sh first, or pass --disk <path>."
    exit 0
fi

# --- Phase 1: Measure boot-to-desktop ---
echo ""
echo "==> Measuring login-to-desktop time..."
> "${SERIAL_LOG}"

BOOT_START_NS=$(date +%s%N)
launch_qemu "-drive file=${TARGET_DISK},format=qcow2,if=virtio"

ELAPSED_MS=$(wait_for_marker_timed "${COMPOSITOR_MARKER}" "${BOOT_TIMEOUT}" "compositor ready")
RESULT=$?
stop_qemu

if [[ ${RESULT} -ne 0 ]]; then
    echo "FAIL BL108: compositor did not reach ready marker within ${BOOT_TIMEOUT}s"
    exit 1
fi

ELAPSED_S=$(echo "${ELAPSED_MS}" | awk '{printf "%.2f", $1 / 1000}')
echo ""
echo "    Login-to-desktop: ${ELAPSED_S}s (${ELAPSED_MS} ms)"
echo "    Budget:           ≤ ${BUDGET_S}s"

if (( $(echo "${ELAPSED_S} ${BUDGET_S}" | awk '{print ($1 <= $2) ? 1 : 0}') )); then
    echo "PASS BL108 login-to-desktop ${ELAPSED_S}s ≤ ${BUDGET_S}s"
else
    echo "FAIL BL108 login-to-desktop ${ELAPSED_S}s > ${BUDGET_S}s budget"
    echo ""
    echo "=== Slowest systemd units (from serial log) ==="
    grep -E '^\s+[0-9.]+s\s+' "${SERIAL_LOG}" 2>/dev/null | head -10 || echo "(no systemd-analyze blame output in serial)"
    exit 1
fi