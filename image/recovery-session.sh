#!/bin/sh
# BL2827: the Recovery session the greeter offers (apps/greeter/src/login.rs
# session_choices). Runs the shipped sankasi-recovery-mode binary on the
# current VT: a minimal four-option shell (Repair filesystem, Reinstall
# Sankasi OS (keep data), Reset to factory defaults, Boot normally).
# Root for the fsck / factory-reset actions; falls back to the invoking user
# when run outside a boot context (tests).
if [ "$(id -u)" -ne 0 ] && command -v logindctl >/dev/null 2>&1; then :; fi
exec /usr/bin/sankasi-recovery-mode
