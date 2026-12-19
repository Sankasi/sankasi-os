#!/usr/bin/env bash
# BL10107: fail an image build when required Panther Lake firmware is absent.
set -euo pipefail
ROOTFS=${1:?usage: check-firmware-completeness.sh ROOTFS}
missing=0
required=(
  lib/firmware/xe/ptl_guc_70.bin
  lib/firmware/xe/ptl_huc.bin
  lib/firmware/xe/ptl_gsc_1.bin
  lib/firmware/i915/xe3lpd_dmc.bin
  lib/firmware/intel/vpu/vpu_50xx_v1.bin
)
for f in "${required[@]}"; do
  [ -e "$ROOTFS/$f" ] || { echo "MISSING firmware: /$f" >&2; missing=1; }
done
shopt -s nullglob
ish=("$ROOTFS"/lib/firmware/intel/ish/ish_ptl*)
sof=("$ROOTFS"/lib/firmware/intel/sof-ipc4/ptl/sof-ptl.ri)
((${#ish[@]})) || { echo 'MISSING firmware family: /lib/firmware/intel/ish/ish_ptl*' >&2; missing=1; }
((${#sof[@]})) || { echo 'MISSING firmware: /lib/firmware/intel/sof-ipc4/ptl/sof-ptl.ri' >&2; missing=1; }
if ((missing)); then exit 1; fi
echo 'PASS: Panther Lake firmware completeness gate'
