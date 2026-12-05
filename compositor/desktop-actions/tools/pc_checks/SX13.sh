#!/bin/sh
# SX13 PC check: System Control Center — services, kernel settings, firewall, disks, logs.
# Tests the INSTALLED system — no repo, no cargo, no pytest.
# Runs as user sankasi, no sudo, under 60 s.
# Behaviour checks only — no string grep of a binary.
# NOTE: does NOT use set -euo pipefail so all checks run and report individually.