#!/usr/bin/env python3
"""Summarise a nextest JUnit report: totals, then every failed test in skip-file format
("<binary id> <test name>"), ready to paste into .github/known-test-failures.txt."""
import glob
import sys
import xml.etree.ElementTree as ET

paths = sys.argv[1:] or sorted(glob.glob("target/nextest/ci/junit*.xml"))
cases = []
for path in paths:
    try:
        cases += list(ET.parse(path).getroot().iter("testcase"))
    except (OSError, ET.ParseError) as e:
        print(f"Unreadable JUnit report {path}: {e}")
if not cases:
    print("No JUnit report (the tests did not run)")
    sys.exit(0)

total = failed = flaky = 0
lines = []
for case in cases:
    total += 1
    el = case.find("failure")
    if el is None:
        el = case.find("error")
    if el is not None:
        failed += 1
        msg = (el.get("message") or "") + " " + (el.get("type") or "")
        kind = "TIMEOUT" if "timed out" in msg.lower() or "timeout" in msg.lower() else "FAIL"
        lines.append(f"{case.get('classname')} {case.get('name')}  # {kind}")
    elif case.find("flakyFailure") is not None or case.find("rerunFailure") is not None:
        flaky += 1

print(f"### Tests: {total} run, {failed} failed, {flaky} flaky (passed on retry)\n")
if lines:
    print("Failed tests (skip-file format):\n")
    print("```")
    print("\n".join(sorted(lines)))
    print("```")
