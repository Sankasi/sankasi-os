#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
builds=("$root/image/build-deb.sh" "$root/image/build-live.sh" "$root/image/build-unified-deb.sh")
# BL10052: the scripts' Noto fonts (Tamil, Devanagari, Arabic, Thai...) are all in fonts-noto-core on Debian trixie
for pkg in fonts-noto-core fonts-noto-ui-core fonts-noto-extra fonts-noto-cjk fonts-noto-color-emoji; do
  grep -q "$pkg" "${builds[@]}" || { echo "missing $pkg" >&2; exit 1; }
done
# BL10052: there is no fonts-noto-<script> package: apt-get install of one fails the whole ISO build
if grep -nE 'fonts-noto-(devanagari|tamil|telugu|malayalam|kannada|bengali|arabic|hebrew|thai|gujarati|gurmukhi|oriya|sinhala)' "${builds[@]}"; then
  echo "a fonts-noto-<script> package that Debian does not have" >&2; exit 1
fi
# BL10052: the sankasi-core staging tree gets its fonts directory before the conf is copied in
grep -B3 '64-sankasi-noto.conf" "$STG/etc/fonts/conf.d' "$root/image/build-deb.sh" | grep -q 'mkdir -p "$STG/etc/fonts/conf.d"' || { echo "no mkdir before the fonts conf" >&2; exit 1; }
test -s "$root/image/files/64-sankasi-noto.conf"
for script in Tamil Devanagari Telugu Malayalam Kannada Bengali Arabic Hebrew Thai; do
  grep -q "Noto Sans $script" "$root/image/files/64-sankasi-noto.conf" || { echo "missing fallback $script" >&2; exit 1; }
done
echo "PASS: BL9784/BL10052 font packages that exist, and fallbacks"
