#!/bin/bash
# Boot a fresh QEMU system; no host accounts, PAM, logind or shared VM disks changed.
set -euo pipefail
repo=$(git rev-parse --show-toplevel)
work=$(mktemp -d "${BL542_VM_ROOT:-${TMPDIR:-/tmp}}/cx12-bl542-XXXXXX")
dockerfile="$repo/tools/vm/greetd-vm.Dockerfile"
image=${BL542_BUILDER_IMAGE:-sankasi-greetd-vm:$(sha1sum "$dockerfile" | cut -c1-12)}
if ! docker image inspect "$image" >/dev/null 2>&1; then
    docker build -t "$image" -f "$dockerfile" "$repo"
fi
echo "BL542 evidence: $work"
docker run --rm -e OUTPUT_OWNER="$(id -u):$(id -g)" -v "$repo:/repo:ro" -v "$work:/out" "$image" bash /repo/tools/vm/bl542/prepare.sh > "$work/build.log" 2>&1
python3 - "$work" <<'PY'
import os,subprocess,sys,time
from pathlib import Path
work=Path(sys.argv[1]);serial=work/'serial.log'
cmd=['qemu-system-x86_64','-m','1536','-smp','2','-kernel',str(work/'vmlinuz'),'-initrd',str(work/'initrd.img'),'-append','root=/dev/vda rw console=ttyS0,115200 loglevel=3 systemd.show_status=0','-drive',f'file={work}/root.img,format=raw,if=virtio','-display','none','-serial',f'file:{serial}','-no-reboot','-snapshot']
if os.access('/dev/kvm',os.W_OK):cmd+=['-enable-kvm','-cpu','host']
vm=subprocess.Popen(cmd)
try:
 end=time.monotonic()+240
 while time.monotonic()<end and vm.poll() is None:
  text=serial.read_text(errors='replace') if serial.exists() else ''
  if 'BL542_VM_RESULT' in text:break
  time.sleep(.5)
 text=serial.read_text(errors='replace')
 print(text)
 assert 'BL542_VM_RESULT PASS' in text and 'BL542_VM_RESULT FAIL' not in text,'guest lifecycle VM failed'
finally:
 if vm.poll() is None:vm.terminate()
 try:vm.wait(timeout=10)
 except subprocess.TimeoutExpired:vm.kill();vm.wait()
PY
