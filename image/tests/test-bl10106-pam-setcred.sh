#!/bin/sh
set -eu
f="$(dirname "$0")/../guest/sankasi-login"
grep -q 'auth \[success=done ignore=ignore default=die\] pam_exec.so' "$f"
! grep -q 'session.insert("service"' "$(dirname "$0")/../../apps/settings/src/autologin.rs"
printf '%s\n' 'PASS BL10106: PAM_IGNORE is ignored during setcred and no initial_session service is added'
