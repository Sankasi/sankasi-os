#!/usr/bin/env bash
# Static checks of the Sankasi boot theme sources (no QEMU): every asset the Plymouth script loads exists at every scale tier
# and the tiers are really sized 1 : 1.5 : 2 : 3, no image source carries text (the brand name is live text), the descriptor
# points at the installed paths, and the GRUB theme keeps the live "Sankasi OS" label.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
P="$REPO_ROOT/image/boot-theme/plymouth/sankasi"
G="$REPO_ROOT/image/boot-theme/grub/sankasi"
python3 - "$P" "$G" <<'PY'
import os, re, sys
from PIL import Image
p, g = sys.argv[1:3]
errs = []
script = open(f"{p}/sankasi.script").read()
names = sorted(set(re.findall(r'asset\("([a-z]+)"\)', script)))
if not names: errs.append("the script loads no assets")
tiers = [100, 150, 200, 300]
for n in names:
    sizes = {}
    for t in tiers:
        f = f"{p}/{n}-{t}.png"
        if not os.path.isfile(f): errs.append(f"missing {n}-{t}.png"); continue
        im = Image.open(f); sizes[t] = im.size
        if im.mode != "RGBA": errs.append(f"{n}-{t}.png is {im.mode}, not RGBA")
        if im.getchannel("A").getbbox() is None: errs.append(f"{n}-{t}.png is fully transparent")
    for t in tiers:
        if t in sizes and 100 in sizes:
            exp = sizes[100][0] * t / 100.0
            if abs(sizes[t][0] - exp) > max(2, exp * 0.03): errs.append(f"{n}-{t}.png is {sizes[t][0]} px wide, expected about {exp:.0f}")
for f in os.listdir(p):
    if f.endswith(".png") and not re.match(r"(%s)-(100|150|200|300)\.png$" % "|".join(names), f):
        errs.append(f"stray image {f}")
for d in (p, g):
    for f in os.listdir(d):
        if f.endswith(".svg") and re.search(r"<text|<tspan|font-family", open(f"{d}/{f}").read()):
            errs.append(f"{d}/{f} has text baked in")
d = open(f"{p}/sankasi.plymouth").read()
for need in ("ModuleName=script", "ImageDir=/usr/share/plymouth/themes/sankasi", "ScriptFile=/usr/share/plymouth/themes/sankasi/sankasi.script"):
    if need not in d: errs.append(f"descriptor lacks {need}")
if "Image.Text" not in script: errs.append("the script draws no live text")
if "SetDisplayPasswordFunction" not in script: errs.append("the script has no password prompt")
if "SetQuitFunction" not in script: errs.append("the script has no quit handler")
# every SetPosition in the layout names its depth (leaving it out resets the sprite to z 0, which put the card over its text)
layout = script[script.index("fun place()"):script.index("\nfun ", script.index("fun place()") + 1)]      # the body of place(): up to the next function
for m in re.finditer(r"(\w+(?:\.\w+|\[i\])?)\.SetPosition\(([^;]*)\);", layout):
    depth = m.group(2).rsplit(",", 1)[-1].strip()
    if not re.fullmatch(r"\d+", depth): errs.append(f"{m.group(1)}.SetPosition lacks an explicit depth: {m.group(0)}")
# BL3385: the dissolve to the greeter is the base token, 220 ms; BL3387: shutdown and reboot mirror the boot theme (the splash comes in over
# 220 ms, the spinner turns the other way, quit does not dissolve and the 8 s cap does not apply, so the frame stays until power-off)
if "/ 0.22);" not in script or "/ 0.35)" in script: errs.append("the exit dissolve is not 220 ms (BL3385)")
if 'Plymouth.GetMode()' not in script or '"shutdown"' not in script or '"reboot"' not in script: errs.append("the script does not read the shutdown mode (BL3387)")
if not re.search(r"if \(S\.down\) ang = 0 - 6\.2831853", script): errs.append("the shutdown spinner does not turn the other way (BL3387)")
if not re.search(r"fun quit_cb\(\) \{[^}]*if \(S\.down\) return;", script): errs.append("quit dissolves at shutdown (BL3387)")
if "d >= 8 && !S.down" not in script: errs.append("the 8 s cap applies at shutdown (BL3387)")
if "x = clamp01(d / 0.22);" not in script: errs.append("the shutdown entry is not the 220 ms reverse crossfade (BL3387)")
for f in ["background.png", "mark-96.png", "mark-192.png", "inter-regular-14.pf2", "inter-regular-18.pf2", "inter-semibold-28.pf2"] + [f"select_{x}.png" for x in "n s e w c nw ne sw se".split()]:
    if not os.path.isfile(f"{g}/{f}"): errs.append(f"GRUB theme lacks {f}")
t = open(f"{g}/theme.txt").read()
for font in re.findall(r'(?:font|terminal-font)\s*[:=]\s*"([^"]+)"', t):
    names = [open(f"{g}/{f}", "rb").read() for f in os.listdir(g) if f.endswith(".pf2")]
    if font != "Unifont Regular 16" and not any(font.encode() in n for n in names): errs.append(f"theme font '{font}' is in none of the .pf2 files")
cfg = open(os.path.join(os.path.dirname(g), "..", "..", "grub", "default-grub.d", "90-sankasi.cfg")).read()
for need in ("GRUB_TIMEOUT_STYLE=hidden", "GRUB_TIMEOUT=0", "GRUB_GFXPAYLOAD_LINUX=keep"):
    if need not in cfg: errs.append(f"90-sankasi.cfg lacks {need}")
snip = open(os.path.join(os.path.dirname(g), "..", "..", "grub", "grub.d", "01_sankasi_menu")).read()
if "keystatus --shift" not in snip: errs.append("01_sankasi_menu does not test Shift")
if "label" not in t or "Sankasi OS" not in t: errs.append("GRUB theme lost its live 'Sankasi OS' label")
for e in errs: print("FAIL:", e)
print("PASS: boot theme sources" if not errs else f"{len(errs)} problem(s)")
sys.exit(1 if errs else 0)
PY

# The GRUB defaults keep what the installer already put on the kernel command line, add the quiet options once, and never twice.
CFG="$REPO_ROOT/image/grub/default-grub.d/90-sankasi.cfg"
out="$(GRUB_CMDLINE_LINUX_DEFAULT="console=ttyS0,115200n8 quiet root=UUID=abc" sh -c ". $CFG; echo \"\$GRUB_CMDLINE_LINUX_DEFAULT\"")"
for want in "console=ttyS0,115200n8" "root=UUID=abc" "splash" "loglevel=3" "vt.global_cursor_default=0"; do
    case " $out " in *" $want "*) ;; *) echo "FAIL: kernel options lost or lack $want: $out"; exit 1 ;; esac
done
[ "$(printf '%s\n' $out | grep -c '^quiet$')" = 1 ] || { echo "FAIL: quiet is there twice: $out"; exit 1; }
again="$(GRUB_CMDLINE_LINUX_DEFAULT="$out" sh -c ". $CFG; echo \"\$GRUB_CMDLINE_LINUX_DEFAULT\"")"
[ "$again" = "$out" ] || { echo "FAIL: running the defaults twice changes the command line"; exit 1; }
empty="$(GRUB_CMDLINE_LINUX_DEFAULT="" sh -c ". $CFG; echo \"\$GRUB_CMDLINE_LINUX_DEFAULT\"")"
case "$empty" in " "*) echo "FAIL: leading space in '$empty'"; exit 1 ;; esac
echo "PASS: GRUB kernel options merge"

# The boot hand-off units: greetd starts with Plymouth alive but deactivated (it must not wait for plymouth-quit-wait, which is
# Debian's default and clears the screen first), plymouth-quit.service is only the late safety net, and the package installs both.
D="$REPO_ROOT/image/systemd-dropin"
grep -q '^ExecStartPre=-/usr/libexec/sankasi/sankasi-plymouth-handoff quit$' "$D/greetd-plymouth-handoff.conf" || { echo "FAIL: greetd does not quit Plymouth (plain quit, tty1 back in text mode) before its VT switch"; exit 1; }
# A drop-in cannot remove Debian's `After=plymouth-quit-wait.service` (an empty `After=` does not reset the unit file's list on systemd
# 257: the test machine 26 Nov, greetd waited 25 s): the ordering is gone only because the shipped greetd.service REPLACES Debian's. So: no
# plymouth-quit-wait in the replacement's dependencies, no empty After= in any greetd drop-in, and it is installed at Debian's own path /usr/lib/systemd/system through a dpkg-divert (BL1802, c9c8c6ddb moved it there from /etc/systemd/system).
! grep -v '^#' "$D/greetd.service" | grep -E '^(After|Requires|Wants|BindsTo)=.*plymouth-quit-wait' >/dev/null || { echo "FAIL: the replacement greetd.service still orders after plymouth-quit-wait"; exit 1; }
grep -E '^After=.*plymouth-start.service' "$D/greetd.service" >/dev/null || { echo "FAIL: greetd.service is not ordered after plymouth-start"; exit 1; }
grep -E '^Conflicts=getty@tty7.service' "$D/greetd.service" >/dev/null && grep -E '^Alias=display-manager.service' "$D/greetd.service" >/dev/null || { echo "FAIL: the replacement greetd.service lost Debian's getty conflict or display-manager alias"; exit 1; }
! grep -E '^After=$' "$D/greetd-plymouth-handoff.conf" "$D/sankasi.conf" >/dev/null || { echo "FAIL: a greetd drop-in resets After= (it has no effect on systemd 257)"; exit 1; }
grep -q 'systemd-dropin/greetd.service" "$STG/usr/lib/systemd/system/greetd.service"' "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: build-deb.sh does not install the greetd.service replacement in /usr/lib/systemd/system"; exit 1; }
grep -q 'dpkg-divert --package sankasi-desktop --add --rename' "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: build-deb.sh does not divert Debian's greetd.service"; exit 1; }
! grep -q 'systemd-dropin/greetd.service" "$STG/etc/systemd/system/greetd.service"' "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: build-deb.sh still ships a copy of the unit in /etc/systemd/system"; exit 1; }
# BL1802: it is a diverted package file at /usr/lib, no longer a conffile in /etc
! grep -q '^/etc/systemd/system/greetd.service$' "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: greetd.service is still listed as an /etc conffile"; exit 1; }
grep -q '^Type=simple' "$D/plymouth-quit-late.conf" && grep -q 'sankasi-plymouth-handoff quit --retain-splash' "$D/plymouth-quit-late.conf" || { echo "FAIL: plymouth-quit.service is not the late retain-splash safety net"; exit 1; }
for f in plymouth-handoff.conf sankasi-late.conf sankasi-plymouth-handoff; do
    grep -q "$f" "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: build-deb.sh does not install $f"; exit 1; }
done
grep -q 'plymouth quit' "$REPO_ROOT/image/greetd/sankasi-greeter-session.sh" || { echo "FAIL: the agreety fallback leaves Plymouth up"; exit 1; }
grep -q 'boot_handoff::release_splash' "$REPO_ROOT/compositor/src/main.rs" || { echo "FAIL: the compositor does not release the splash after its first frame"; exit 1; }
echo "PASS: boot hand-off units"

# Settings > Startup > Show boot menu: the helper and its polkit policy are installed by the settings package, which depends on pkexec.
for f in 'libexec/sankasi-boot-menu' 'polkit/org.sankasi.bootmenu.policy'; do
    grep -q "$f" "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: build-deb.sh does not install $f"; exit 1; }
done
grep -q '^Depends: libc6, pkexec' "$REPO_ROOT/image/build-deb.sh" || { echo "FAIL: sankasi-settings does not depend on pkexec"; exit 1; }
[ -x "$REPO_ROOT/image/libexec/sankasi-boot-menu" ] || { echo "FAIL: the helper is not executable"; exit 1; }
echo "PASS: boot menu helper packaging"
