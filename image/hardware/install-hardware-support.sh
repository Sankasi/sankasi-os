#!/usr/bin/env bash
# image/hardware/install-hardware-support.sh STAGING_DIR
# Stage per-board hardware support files (ALSA card profiles, udev rules) into a package
# staging tree. Called by build-deb.sh (sankasi-desktop) and build-unified-deb.sh.
#
# BL9768 ASUS ROG Flow Z13 GZ302EA: gain-capped ALC294 internal mic (see rog-flow-z13-gz302/).
set -euo pipefail
stg="${1:?usage: install-hardware-support.sh STAGING_DIR}"
hw="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mixer="$stg/usr/share/alsa-card-profile/mixer"
install -d -m 755 "$mixer/paths" "$mixer/profile-sets" "$stg/usr/lib/udev/rules.d"
install -m 644 "$hw/rog-flow-z13-gz302/sankasi-gz302-internal-mic.conf" "$mixer/paths/"
install -m 644 "$hw/rog-flow-z13-gz302/sankasi-gz302.conf" "$mixer/profile-sets/"
install -m 644 "$hw/rog-flow-z13-gz302/90-sankasi-gz302-audio.rules" "$stg/usr/lib/udev/rules.d/"
