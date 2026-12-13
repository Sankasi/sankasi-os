#!/usr/bin/env bash
# tools/vm/pc1-test-vm.sh (BL5589): two Sankasi OS test VMs on the build host (KVM/QEMU), so review loops run tours in parallel and reset in seconds.
# Never touches the test machine or the test laptop, never uses pkill/killall (it kills only the QEMU pids it started, from pidfiles), runs every VM under nice 10.
#
#   base                 build the base image once: install the alpha ISO onto a blank qcow2 (the unattended installer, as tools/vm/
#                        check-ca5-install.sh), then make it scriptable (ssh, key, sudo, auto-login) from the live shell. [--iso PATH]
#   init [1|2]           cold-boot the VM(s) from the base image, wait for the desktop, save the clean snapshot "base" (RAM + disk)
#   up [1|2]             start the VM(s): restore the "base" snapshot (seconds) when there is one, else cold boot
#   down [1|2]           stop the VM(s)
#   reset [1|2]          throw away everything since the snapshot: new empty overlay + restore RAM state (target: under 30 s)
#   install <debs-dir> [1|2]   copy the *.deb files (not dbgsym) into the VM and install them, then restart the session
#   tour <out-dir> [1|2] run tools/pc3/screen-tour.sh inside the VM and copy the PNGs back to <out-dir>/vmN/ (TOUR_STEPS=id1,id2 runs only those steps)
#   shot <n> <file.png>  a screenshot of VM n
#   status               what is running
#   ssh <n> [cmd...]     a shell (or one command) in VM n
# VM n: 1920x1080 virtio-gpu, 4 vCPU, 8 GB, user-mode net with ssh on 127.0.0.1:2230+n (2231, 2232), user sankasi (key in $TV/id_ed25519).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="${TESTVM_REPO:-$(cd "$HERE/../.." && pwd)}"
TV="${TESTVM_DIR:-/srv/sankasi/test-vms}"
BASE="$TV/base/disk.qcow2"; BASE_VARS="$TV/base/vars.fd"; KEY="$TV/id_ed25519"
OVMF_CODE=/usr/share/OVMF/OVMF_CODE_4M.fd
VMUSER=sankasi; VMPW=sankasi-test
SMP="${TESTVM_SMP:-4}"; MEM="${TESTVM_MEM:-8192}"
NICE="nice -n 10"

die() { echo "pc1-test-vm: $*" >&2; exit 1; }
vmdir() { echo "$TV/vm$1"; }
port() { echo $((2230 + $1)); }   # VM 0 is the one-off first boot of the base image
sshopts=(-i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o BatchMode=yes -o ConnectTimeout=4)
vssh() { local n=$1; shift; ssh "${sshopts[@]}" -p "$(port "$n")" "$VMUSER@127.0.0.1" "$@"; }
vscp() { local n=$1; shift; scp -q "${sshopts[@]}" -P "$(port "$n")" "$@"; }
vms() { case "${1:-all}" in 1|2) echo "$1" ;; all|"") echo "1 2" ;; *) die "VM must be 1 or 2" ;; esac; }
now() { date +%s.%N; }
since() { awk -v a="$1" -v b="$(now)" 'BEGIN { printf "%.1f", b - a }'; }

pid_of() { local f="$(vmdir "$1")/pid"; [ -s "$f" ] && cat "$f"; }
alive() { local p; p=$(pid_of "$1") || return 1; kill -0 "$p" 2>/dev/null; }

qmp() {  # qmp <n> <json>...: sends each command on the VM's QMP socket, prints the returns
    local n=$1; shift
    python3 -I - "$(vmdir "$n")/qmp.sock" "$@" <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(120); s.connect(sys.argv[1]); f = s.makefile("rw"); f.readline()
def call(m):
    f.write(json.dumps(m) + "\n"); f.flush()
    while True:
        r = json.loads(f.readline())
        if "return" in r or "error" in r: return r
call({"execute": "qmp_capabilities"})
for a in sys.argv[2:]:
    print(json.dumps(call(json.loads(a))))
PY
}

start_qemu() {  # start_qemu <n> [incoming-file]
    local n=$1 inc="${2:-}" d; d=$(vmdir "$n")
    rm -f "$d/qmp.sock" "$d/pid"
    local args=(-daemonize -pidfile "$d/pid" -machine q35,accel=kvm -cpu host -smp "$SMP" -m "$MEM" -name "sankasi-test-vm$n"
        -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" -drive "if=pflash,format=raw,file=$d/vars.fd"
        -drive "file=$d/disk.qcow2,format=qcow2,if=none,id=hd0,cache=unsafe" -device virtio-blk-pci,drive=hd0,bootindex=1
        -device virtio-vga,xres=1920,yres=1080 -display none
        -serial "file:$d/serial.log" -qmp "unix:$d/qmp.sock,server,nowait"
        -netdev "user,id=n0,hostfwd=tcp:127.0.0.1:$(port "$n")-:22" -device virtio-net-pci,netdev=n0
        -device virtio-rng-pci -device virtio-tablet-pci -device virtio-keyboard-pci)
    [ -n "$inc" ] && args+=(-incoming "exec:cat $inc")
    $NICE qemu-system-x86_64 "${args[@]}" || die "VM $n: qemu did not start"
}

wait_ssh() {  # wait_ssh <n> <seconds>
    local n=$1 end=$(( $(date +%s) + $2 ))
    while [ "$(date +%s)" -lt "$end" ]; do vssh "$n" true 2>/dev/null && return 0; sleep 1; done
    return 1
}
wait_desktop() {  # the user's compositor is up and its socket exists
    local n=$1 end=$(( $(date +%s) + $2 ))
    while [ "$(date +%s)" -lt "$end" ]; do
        # the session's compositor (pidof matches the full name; pgrep -x only sees the 15-char comm) and its wayland socket
        vssh "$n" 'pidof sankasi-compositor >/dev/null && ls /run/user/$(id -u)/wayland-* >/dev/null 2>&1' 2>/dev/null && return 0
        sleep 2
    done
    return 1
}
sync_clock() { vssh "$1" "sudo date -u -s @$(date +%s) >/dev/null" 2>/dev/null; }

cmd_base() {
    local iso="$TV/dl/sankasi-os-0.1.0-alpha.8-amd64.iso"
    [ "${1:-}" = "--iso" ] && iso="$2"
    [ -s "$iso" ] || die "no ISO at $iso (gh release download v0.1.0-alpha.8 -R Sankasi/sankasi-os -p '*amd64.iso')"
    local B="$TV/base" debs="$TV/dl/debs" inst
    mkdir -p "$B/share" "$B/out" "$B/setup"
    [ -f "$KEY" ] || ssh-keygen -q -t ed25519 -N "" -C sankasi-test-vm -f "$KEY"
    # the installer binary comes from the debs of the same release when given (TV/dl/debs), else from the ISO's own deb tar
    inst=$(ls "$debs"/sankasi-installer_[0-9]*_amd64.deb 2>/dev/null | head -1)
    [ -n "$inst" ] || die "no sankasi-installer deb in $debs (extract the release's *-debs-amd64.tar there)"
    local x; x=$(mktemp -d); dpkg-deb -x "$inst" "$x" && cp "$x/usr/bin/sankasi-installer" "$B/share/" && rm -rf "$x"
    openssl passwd -6 "$VMPW" > "$B/share/password-hash"
    rm -f "$BASE" "$B/out/OVMF_VARS.fd" "$B/setup/OVMF_VARS.fd"
    qemu-img create -f qcow2 "$BASE" 24G > /dev/null
    echo "== installing $iso (unattended)"
    $NICE python3 "$HERE/qemu_drive.py" live-install --iso "$iso" --disk "$BASE" --share "$B/share" --out "$B/out" \
        --kernel-args "console=ttyS0,115200n8 loglevel=5 plymouth.ignore-serial-consoles" --boot-timeout 300 --install-timeout 1500 > "$B/install-result.json" 2> "$B/install.err" < /dev/null
    grep -q '"installer_rc": 0' "$B/install-result.json" || { cat "$B/install-result.json"; die "the install failed"; }
    cp "$B/out/OVMF_VARS.fd" "$BASE_VARS"; cp "$BASE_VARS" "$B/setup/OVMF_VARS.fd"
    echo "== making the installed system scriptable (ssh, key, sudo, auto-login)"
    $NICE python3 "$HERE/pc1_vm_setup.py" --iso "$iso" --disk "$BASE" --out "$B/setup" --pubkey "$KEY.pub" \
        --extra "mkdir -p \$R/etc/sankasi && echo $VMUSER > \$R/etc/sankasi/autologin" \
        --extra "echo uinput > \$R/etc/modules-load.d/uinput.conf" \
        --extra "touch \$R/etc/sankasi/test-input" \
        --extra "chroot \$R useradd -m -s /bin/bash -G video,audio ann && echo ann:$VMPW | chroot \$R chpasswd" \
        --extra "for f in \$R/etc/greetd/config.toml \$R/etc/greetd/sankasi.toml; do printf '\\n[initial_session]\\ncommand = \"/usr/libexec/sankasi/start-session.sh\"\\nuser = \"$VMUSER\"\\n' >> \$f; done" \
        --extra "sed -i '0,/^auth/s//auth sufficient pam_permit.so\\nauth/' \$R/etc/pam.d/sankasi-login" \
        || die "the setup failed"
    echo "== first boot of the installed system (its one-off first-boot work lands in the base, not in every VM)"
    local d; d=$(vmdir 0); mkdir -p "$d"; ln -sf "$BASE" "$d/disk.qcow2"; cp "$BASE_VARS" "$d/vars.fd"
    start_qemu 0
    wait_ssh 0 900 || die "the first boot of the base never answered ssh"
    wait_desktop 0 300 || die "the first boot of the base never reached the desktop"
    # two keyboard layouts, so the bar shows its keyboard switcher (the tour captures it); read at the next session start
    vssh 0 'python3 -c "import json,os;p=os.path.expanduser(\"~/.config/sankasi/desktop.json\");d=json.load(open(p));d[\"keyboard_layouts\"]=[\"us\",\"de\"];json.dump(d,open(p,\"w\"),indent=2)"' > /dev/null 2>&1
    sleep 30; vssh 0 'sudo poweroff' > /dev/null 2>&1
    for _ in $(seq 1 90); do alive 0 || break; sleep 1; done
    alive 0 && cmd_down 0
    cp "$d/vars.fd" "$BASE_VARS"; rm -f "$d/disk.qcow2"
    echo "base image ready: $BASE"
}

fresh_overlay() {  # fresh_overlay <n> <backing>
    local d; d=$(vmdir "$1"); mkdir -p "$d"; rm -f "$d/disk.qcow2"
    qemu-img create -q -f qcow2 -b "$2" -F qcow2 "$d/disk.qcow2"
}

cmd_up() {
    local n t0
    for n in $(vms "${1:-}"); do
        t0=$(now); alive "$n" && { echo "VM $n already running"; continue; }
        mkdir -p "$(vmdir "$n")"
        if [ -s "$(vmdir "$n")/snap-base/state.mig" ]; then
            fresh_overlay "$n" "$(vmdir "$n")/snap-base/disk.qcow2"; cp "$(vmdir "$n")/snap-base/vars.fd" "$(vmdir "$n")/vars.fd"
            start_qemu "$n" "$(vmdir "$n")/snap-base/state.mig"
            # the state was saved with the VM stopped, so it arrives stopped: wait for the load to finish, then run it
            for _ in $(seq 1 120); do qmp "$n" '{"execute":"query-migrate"}' 2>/dev/null | grep -q '"status": "completed"' && break; sleep 0.25; done
            qmp "$n" '{"execute":"cont"}' > /dev/null
            wait_ssh "$n" 60 || die "VM $n: no ssh after restoring the snapshot"; sync_clock "$n"
            echo "VM $n up from snapshot base in $(since "$t0") s (ssh 127.0.0.1:$(port "$n"))"
        else
            [ -s "$BASE" ] || die "no base image: run '$0 base' first"
            fresh_overlay "$n" "$BASE"; cp "$BASE_VARS" "$(vmdir "$n")/vars.fd"
            start_qemu "$n"
            wait_ssh "$n" 240 || die "VM $n: no ssh after booting"
            wait_desktop "$n" 120 || die "VM $n: no desktop (compositor) after booting"
            echo "VM $n cold boot to the desktop in $(since "$t0") s (ssh 127.0.0.1:$(port "$n"))"
        fi
    done
}

cmd_down() {
    local n p
    for n in $(vms "${1:-}"); do
        if alive "$n"; then p=$(pid_of "$n"); kill "$p" 2>/dev/null; for _ in $(seq 1 50); do kill -0 "$p" 2>/dev/null || break; sleep 0.2; done; kill -9 "$p" 2>/dev/null; echo "VM $n stopped"; fi
        rm -f "$(vmdir "$n")/pid"
    done
}

cmd_init() {  # cold boot, settle, save snapshot "base"
    local n d
    for n in $(vms "${1:-}"); do
        d=$(vmdir "$n"); cmd_down "$n" > /dev/null; rm -rf "$d/snap-base"
        cmd_up "$n" || return 1
        sleep 20  # let the session settle (greeter hand-off, first frames)
        mkdir -p "$d/snap-base"
        qmp "$n" '{"execute":"stop"}' > /dev/null
        qmp "$n" "{\"execute\":\"migrate\",\"arguments\":{\"uri\":\"exec:cat > $d/snap-base/state.mig\"}}" > /dev/null
        for _ in $(seq 1 120); do
            qmp "$n" '{"execute":"query-migrate"}' | grep -q '"status": "completed"' && break; sleep 1
        done
        qmp "$n" '{"execute":"quit"}' > /dev/null 2>&1; sleep 1; alive "$n" && cmd_down "$n" > /dev/null
        mv "$d/disk.qcow2" "$d/snap-base/disk.qcow2"; cp "$d/vars.fd" "$d/snap-base/vars.fd"
        [ -s "$d/snap-base/state.mig" ] || die "VM $n: no state saved"
        echo "VM $n: snapshot base saved ($(du -h "$d/snap-base/state.mig" | cut -f1) RAM state)"
    done
}

cmd_reset() {
    local n t0
    for n in $(vms "${1:-}"); do
        t0=$(now); cmd_down "$n" > /dev/null
        [ -s "$(vmdir "$n")/snap-base/state.mig" ] || die "VM $n has no snapshot base: run '$0 init $n'"
        cmd_up "$n" > /dev/null || return 1
        echo "VM $n reset to snapshot base in $(since "$t0") s"
    done
}

install_one() {  # install_one <n> <debs...>: runs in a subshell, so it prints its own result and exits non-zero on failure
    local n=$1; shift
    alive "$n" || { echo "VM $n is not running (up first)"; return 1; }
    vssh "$n" 'rm -rf /tmp/debs && mkdir /tmp/debs' && vscp "$n" "$@" "$VMUSER@127.0.0.1:/tmp/debs/" || { echo "VM $n: copy failed"; return 1; }
    # dpkg -i (not apt-get install ./x.deb): it takes any version, older or newer, and dependencies come from apt afterwards
    vssh "$n" 'export DEBIAN_FRONTEND=noninteractive; D="--force-downgrade --force-confnew"; sudo dpkg -i $D /tmp/debs/*.deb || { sudo apt-get install -f -y -o Dpkg::Options::=--force-confnew && sudo dpkg -i $D /tmp/debs/*.deb; }' > "$(vmdir "$n")/install.log" 2>&1 \
        || { tail -20 "$(vmdir "$n")/install.log"; echo "VM $n: install failed (log $(vmdir "$n")/install.log)"; return 1; }
    # the sankasi-desktop package may rewrite /etc/pam.d/sankasi-login: put the test auto-login rule (any user, no password; a throwaway VM) back
    vssh "$n" "grep -q pam_permit /etc/pam.d/sankasi-login || sudo sed -i '0,/^auth/s//auth sufficient pam_permit.so\\nauth/' /etc/pam.d/sankasi-login"
    # reboot so every new binary runs from a clean session (auto-login brings the desktop back)
    vssh "$n" 'sudo systemctl reboot' > /dev/null 2>&1
    sleep 8; wait_ssh "$n" 180 || { echo "VM $n: no ssh after the install reboot"; return 1; }
    # the first session after an install applies the update (sankasi-update-txn) and logs out, so greetd falls back to the greeter: give it a
    # moment, then restart greetd so the auto-login starts the real session, and make sure that one stays up
    sleep 30
    vssh "$n" 'sudo systemctl restart greetd' > /dev/null 2>&1
    sleep 5; wait_desktop "$n" 120 || { echo "VM $n: no desktop after the install"; return 1; }
    sleep 15; wait_desktop "$n" 30 || { echo "VM $n: the session did not stay up after the install"; return 1; }
    echo "VM $n: installed $# debs"
}

cmd_install() {
    local dir="${1:-}" n f debs=() pids=() ns=() bad=0 i
    [ -d "$dir" ] || die "usage: install <debs-dir> [1|2]"
    for f in "$dir"/*.deb; do case "$f" in *dbgsym*) ;; *) debs+=("$f") ;; esac; done
    [ ${#debs[@]} -gt 0 ] || die "no .deb files in $dir"
    for n in $(vms "${2:-}"); do install_one "$n" "${debs[@]}" & pids+=($!); ns+=("$n"); done  # the VMs install in parallel
    for i in "${!pids[@]}"; do wait "${pids[$i]}" || bad=1; done
    [ "$bad" = 0 ] || die "an install failed"
}

cmd_tour() {
    local out="${1:-}" n cnt
    [ -n "$out" ] || die "usage: tour <out-dir> [1|2]"
    local pids=() ns=()
    for n in $(vms "${2:-}"); do
        alive "$n" || die "VM $n is not running (up first)"
        mkdir -p "$out/vm$n"
        (
            vssh "$n" 'rm -rf ~/pc3-tools ~/tour' && vscp "$n" -r "$REPO/tools/pc3" "$VMUSER@127.0.0.1:pc3-tools" &&
            # TOUR_STEPS="id1,id2": only those steps, in manifest order (fast iterations on the steps that failed)
            { [ -z "${TOUR_STEPS:-}" ] || vssh "$n" "python3 -c 'import json,sys; ids=set(sys.argv[1].split(\",\")); p=\"pc3-tools/tour-manifest.json\"; m=json.load(open(p)); m[\"steps\"]=[s for s in m[\"steps\"] if s[\"id\"] in ids]; json.dump(m,open(p,\"w\"))' '$TOUR_STEPS'"; } &&
            # the key and pointer daemons need a few seconds to settle after uinput appears; the tour only waits three, so start them first
            vssh "$n" 'sudo touch /etc/sankasi/test-vm; cd ~/pc3-tools && (setsid nohup sudo -n ./sk-press --serve >/dev/null 2>&1 &); (setsid nohup sudo -n ./sk-click.py --serve >/dev/null 2>&1 &); for i in $(seq 1 80); do [ -S /tmp/sk-keyd.sock ] && [ -S /tmp/sk-clickd.sock ] && exit 0; sleep 0.5; done; exit 0' &&
            vssh "$n" 'cd ~/pc3-tools && TOUR_UID=$(id -u) TOUR_USER=$(id -un) TOUR_HOME=$HOME bash screen-tour.sh' > "$out/vm$n/tour.log" 2>&1
            vscp "$n" -r "$VMUSER@127.0.0.1:tour/." "$out/vm$n/" 2>/dev/null
        ) &
        pids+=($!); ns+=("$n")
    done
    local i
    for i in "${!pids[@]}"; do
        wait "${pids[$i]}"
        cnt=$(ls "$out/vm${ns[$i]}"/*.png 2>/dev/null | wc -l)
        echo "VM ${ns[$i]}: tour done, $cnt screenshots in $out/vm${ns[$i]}"
    done
}

cmd_shot() {  # shot <n> <file.png>: the VM's screen
    local n="${1:-}" f="${2:-}"; [ -n "$n" ] && [ -n "$f" ] || die "usage: shot <1|2> <file.png>"
    alive "$n" || die "VM $n is not running"
    qmp "$n" "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$f.ppm\"}}" > /dev/null; sleep 0.5
    python3 -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])' "$f.ppm" "$f" && rm -f "$f.ppm"
}

cmd_status() {
    local n
    for n in 1 2; do
        if alive "$n"; then echo "VM $n: running pid $(pid_of "$n") ssh 127.0.0.1:$(port "$n") snapshot: $([ -s "$(vmdir "$n")/snap-base/state.mig" ] && echo base || echo none)"
        else echo "VM $n: stopped snapshot: $([ -s "$(vmdir "$n")/snap-base/state.mig" ] && echo base || echo none)"; fi
    done
}

c="${1:-}"; shift || true
case "$c" in
    base) cmd_base "$@" ;;
    init) cmd_init "$@" ;;
    up) cmd_up "$@" ;;
    down) cmd_down "$@" ;;
    reset) cmd_reset "$@" ;;
    install) cmd_install "$@" ;;
    tour) cmd_tour "$@" ;;
    status) cmd_status ;;
    shot) cmd_shot "$@" ;;
    ssh) n="$1"; shift; vssh "$n" "$@" ;;
    *) sed -n '2,20p' "$0"; exit 2 ;;
esac
