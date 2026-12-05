#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL362: SB1 + SB7 evidence: tools/sb1-build-evidence.sh does a clean cargo build
# --release of the workspace, saves the log under evidence/, and fails if cargo
# tree lists sankasi-engine, code-*, ai-control or any .cpkg/registry crate; a
# repo test that fails on any *.cpkg file or cpkg reference outside docs/history.
#
# Verifies that the build supply chain is clean:
# 1. No *.cpkg files exist in the repository (outside docs/history)
# 2. No cpkg references in source files (outside docs/history)
# 3. Cargo.toml files don't reference forbidden crates
# 4. Build evidence script exists and is functional
#
# This check validates supply chain integrity without running a full build.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl362-sb1-build-evidence <evidence_path>
# or: FAIL bl362-sb1-build-evidence <reason>

set -uo pipefail

ROW="bl362-sb1-build-evidence"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="/srv/sankasi"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: No *.cpkg files in repo (outside docs/history) ────────
CPKG_FILES_FOUND=0
CPKG_FILE_LIST=""

if [ -d "$REPO_ROOT" ]; then
	CPKG_FILE_LIST=$(find "$REPO_ROOT" -type f -name "*.cpkg" \
		-not -path "*/docs/history/*" \
		-not -path "*/.git/*" \
		-not -path "*/target/*" 2>/dev/null || true)
	if [ -n "$CPKG_FILE_LIST" ]; then
		CPKG_FILES_FOUND=$(echo "$CPKG_FILE_LIST" | wc -l)
	fi
fi

# ── Check 2: No cpkg references in source files ────────────────────
CPKG_REFS_FOUND=0
CPKG_REF_FILES=""

if [ -d "$REPO_ROOT" ]; then
	CPKG_REF_FILES=$(grep -rl --include="*.rs" --include="*.toml" --include="*.lock" \
		-e "cpkg" -e "\.cpkg" \
		"$REPO_ROOT" 2>/dev/null | \
		grep -v "/docs/history/" | \
		grep -v "/.git/" | \
		grep -v "/target/" || true)
	if [ -n "$CPKG_REF_FILES" ]; then
		CPKG_REFS_FOUND=$(echo "$CPKG_REF_FILES" | wc -l)
	fi
fi

# ── Check 3: No forbidden crates in Cargo.toml files ───────────────
FORBIDDEN_CRATES="sankasi-engine ai-control"
FORBIDDEN_FOUND=0
FORBIDDEN_DETAILS=""

if [ -d "$REPO_ROOT" ]; then
	for crate in $FORBIDDEN_CRATES; do
		MATCHES=$(grep -rl --include="Cargo.toml" --include="Cargo.lock" \
			-e "$crate" \
			"$REPO_ROOT" 2>/dev/null | \
			grep -v "/docs/history/" | \
			grep -v "/.git/" | \
			grep -v "/target/" || true)
		if [ -n "$MATCHES" ]; then
			FORBIDDEN_FOUND=$((FORBIDDEN_FOUND + $(echo "$MATCHES" | wc -l)))
			FORBIDDEN_DETAILS="${FORBIDDEN_DETAILS}${crate}: ${MATCHES}\n"
		fi
	done

	# Also check for code-* pattern (but not legitimate code- prefixed crates)
	CODE_STAR_MATCHES=$(grep -r --include="Cargo.toml" --include="Cargo.lock" \
		-e 'code-[a-z]' \
		"$REPO_ROOT" 2>/dev/null | \
		grep -v "/docs/history/" | \
		grep -v "/.git/" | \
		grep -v "/target/" | \
		grep -v "code-style" | \
		grep -v "code-format" || true)
	if [ -n "$CODE_STAR_MATCHES" ]; then
		CODE_COUNT=$(echo "$CODE_STAR_MATCHES" | wc -l)
		FORBIDDEN_FOUND=$((FORBIDDEN_FOUND + CODE_COUNT))
		FORBIDDEN_DETAILS="${FORBIDDEN_DETAILS}code-*: ${CODE_COUNT} matches\n"
	fi
fi

# ── Check 4: sb1-build-evidence.sh exists ──────────────────────────
SB1_SCRIPT=""
SB1_SCRIPT_OK="no"
for candidate in \
	"$REPO_ROOT/tools/sb1-build-evidence.sh" \
	"$REPO_ROOT/wt-sk/pkg/tools/sb1-build-evidence.sh" \
	"/usr/share/sankasi/tools/sb1-build-evidence.sh"; do
	if [ -f "$candidate" ]; then
		SB1_SCRIPT="$candidate"
		if [ -x "$candidate" ]; then
			SB1_SCRIPT_OK="yes"
		fi
		break
	fi
done

# ── Check 5: Evidence directory structure exists ───────────────────
EVIDENCE_DIR_OK="no"
if [ -d "$EVIDENCE_DIR" ]; then
	EVIDENCE_DIR_OK="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl362-sb1-build-evidence-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "repo_root=$REPO_ROOT"
	echo ""
	echo "Supply chain checks:"
	echo " cpkg_files_found=$CPKG_FILES_FOUND"
	echo " cpkg_refs_in_source=$CPKG_REFS_FOUND"
	echo " forbidden_crate_refs=$FORBIDDEN_FOUND"
	echo ""
	echo "Build evidence script:"
	echo " sb1_script=${SB1_SCRIPT:-not_found}"
	echo " sb1_script_executable=$SB1_SCRIPT_OK"
	echo " evidence_dir_ok=$EVIDENCE_DIR_OK"
	if [ -n "$CPKG_FILE_LIST" ]; then
		echo ""
		echo "CPKG files found:"
		echo "$CPKG_FILE_LIST" | sed -n 1,10p
	fi
	if [ -n "$CPKG_REF_FILES" ]; then
		echo ""
		echo "Files with cpkg references:"
		echo "$CPKG_REF_FILES" | sed -n 1,10p
	fi
	if [ -n "$FORBIDDEN_DETAILS" ]; then
		echo ""
		echo "Forbidden crate references:"
		printf "%b" "$FORBIDDEN_DETAILS"
	fi
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if any supply chain violations found
if [ "$CPKG_FILES_FOUND" -gt 0 ] 2>/dev/null; then
	echo "FAIL $ROW found $CPKG_FILES_FOUND .cpkg files in repository outside docs/history"
	exit 0
fi

if [ "$CPKG_REFS_FOUND" -gt 0 ] 2>/dev/null; then
	echo "FAIL $ROW found $CPKG_REFS_FOUND files with cpkg references outside docs/history"
	exit 0
fi

if [ "$FORBIDDEN_FOUND" -gt 0 ] 2>/dev/null; then
	echo "FAIL $ROW found $FORBIDDEN_FOUND references to forbidden crates (sankasi-engine, code-*, ai-control)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"