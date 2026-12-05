#!/usr/bin/env bash
# BL663 compatibility entrypoint: use the same occurrence and code-context
# checks as the workflow and canonical push lint.
set -euo pipefail
exec bash "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-bl663-no-warm-hex.sh" "$@"
