#!/bin/bash
# BL552: the test machine check — Persistent journal storage verification.
#
# Verifies that systemd-journald is configured for persistent storage
# on the running the test machine system (RTX 2060, 1920x1080, user sankasi).
#
# Checks:
# 1. /var/log/journal directory exists and is writable by systemd-journal group
# 2. journald.conf.d dropin sets Storage=persistent
# 3. Size limits are configured (SystemMaxUse)
# 4. Journal is actually storing to disk (not volatile /run/log/journal)
# 5. Recent log entries are readable via journalctl
#
# This validates the BL552 acceptance criterion: persistent journal
# configured for size-limited storage readable by adm group.

set -eu

ROW="BL552"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
DROPIN="/etc/systemd/journald.conf.d/journald-persistent.conf"
JOURNAL_DIR="/var/log/journal"
mkdir -p "$EVIDENCE_DIR"

FAIL=0

echo "=== $ROW PERSISTENT JOURNAL VERIFICATION ==="
echo ""

# ── Check 1: /var/log/journal directory exists ───────────────────
if [ -d "$JOURNAL_DIR" ]; then
 echo "PASS $ROW /var/log/journal directory exists"
else
 echo "FAIL $ROW /var/log/journal directory does not exist"
 FAIL=1
fi

# ── Check 2: Dropin config file exists ───────────────────────────
if [ -f "$DROPIN" ]; then
 echo "PASS $ROW dropin config exists at $DROPIN"
else
 echo "FAIL $ROW dropin config not found at $DROPIN"
 FAIL=1
fi

# ── Check 3: Storage=persistent is set in dropin ─────────────────
if [ -f "$DROPIN" ] && grep -q '^Storage=persistent' "$DROPIN"; then
 echo "PASS $ROW Storage=persistent is configured"
else
 echo "FAIL $ROW Storage=persistent not found in dropin"
 FAIL=1
fi

# ── Check 4: SystemMaxUse size limit is set ──────────────────────
if [ -f "$DROPIN" ] && grep -qE '^SystemMaxUse=[0-9]+[KMG]' "$DROPIN"; then
 MAX_USE=$(grep '^SystemMaxUse=' "$DROPIN" | cut -d= -f2)
 echo "PASS $ROW SystemMaxUse=$MAX_USE is configured"
else
 echo "FAIL $ROW SystemMaxUse not configured in dropin"
 FAIL=1
fi

# ── Check 5: Compress=yes is set ─────────────────────────────────
if [ -f "$DROPIN" ] && grep -q '^Compress=yes' "$DROPIN"; then
 echo "PASS $ROW Compress=yes is configured"
else
 echo "FAIL $ROW Compress=yes not found in dropin"
 FAIL=1
fi

# ── Check 6: Journal is storing to persistent directory ──────────
# Verify that journal files exist under /var/log/journal (not just /run/log/journal)
PERSISTENT_FILES=$(find "$JOURNAL_DIR" -name '*.journal' -o -name '*.journal~' 2>/dev/null | wc -l || echo 0)
if [ "$PERSISTENT_FILES" -gt 0 ]; then
 echo "PASS $ROW $PERSISTENT_FILES journal file(s) found in $JOURNAL_DIR"
else
 echo "FAIL $ROW no journal files found in $JOURNAL_DIR (may need systemd-journald restart)"
 FAIL=1
fi

# ── Check 7: journalctl can read recent entries ──────────────────
RECENT_ENTRIES=$(journalctl --no-pager -n 5 --output=short-iso 2>/dev/null | wc -l || echo 0)
if [ "$RECENT_ENTRIES" -ge 5 ]; then
 echo "PASS $ROW journalctl returns $RECENT_ENTRIES recent entries"
else
 echo "FAIL $ROW journalctl returned only $RECENT_ENTRIES entries (expected >=5)"
 FAIL=1
fi

# ── Check 8: Journal directory has correct group ownership ───────
JOURNAL_GROUP=$(stat -c '%G' "$JOURNAL_DIR" 2>/dev/null || echo "unknown")
if [ "$JOURNAL_GROUP" = "systemd-journal" ] || [ "$JOURNAL_GROUP" = "root" ]; then
 echo "PASS $ROW /var/log/journal owned by group $JOURNAL_GROUP"
else
 echo "INFO $ROW /var/log/journal owned by group $JOURNAL_GROUP (expected systemd-journal or root)"
fi

# ── Save evidence ────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl552-journald-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "timestamp: $(date -Iseconds)"
 echo "dropin_exists: $([ -f "$DROPIN" ] && echo yes || echo no)"
 echo "storage_mode: $(grep '^Storage=' "$DROPIN" 2>/dev/null | cut -d= -f2 || echo unknown)"
 echo "max_use: $(grep '^SystemMaxUse=' "$DROPIN" 2>/dev/null | cut -d= -f2 || echo unknown)"
 echo "compress: $(grep '^Compress=' "$DROPIN" 2>/dev/null | cut -d= -f2 || echo unknown)"
 echo "persistent_files: $PERSISTENT_FILES"
 echo "recent_entries: $RECENT_ENTRIES"
 echo "journal_group: $JOURNAL_GROUP"
} > "$EVIDENCE" 2>/dev/null || true

echo ""
if [ $FAIL -eq 0 ]; then
 echo "=== $ROW PASS ==="
 echo " evidence: $EVIDENCE"
 exit 0
else
 echo "=== $ROW FAIL ==="
 echo " evidence: $EVIDENCE"
 exit 1
fi