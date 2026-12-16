#!/usr/bin/env python3
"""BL4265: compile every `python3 [-I] -c "..."` block of the PC3 check scripts (tools/pc3/*.sh).

111 of 739 such blocks had their nested blocks flattened to one space of indentation and never compiled (the first commit of check-bl158, 26 Nov, already had it):
their stderr was discarded (2>/dev/null || true), so the checks said "window not found" / "screenshot analysis failed" instead. The block is read as bash reads a double-quoted
string (a `$( ... )` may hold its own quotes), the bash substitutions ($VAR, ${VAR}, $N, $( ... )) are replaced by sample values, and the python is compiled.

Usage: python3 tools/lint-pc3-python-blocks.py [tools/pc3]      exit 0: all compile, exit 1: the failures are listed as file:line: error.
sk-push runs it when a push touches tools/pc3/ (exit code 9 there).
"""
import glob
import os
import re
import sys

OPEN = re.compile(r'python3 (?:-I )?-c "')


def unescape(code):
    out = code.replace('\\\n', '')
    out = re.sub(r'\\(["$`\\])', r'\1', out)
    out = re.sub(r'\$\{[A-Za-z_][A-Za-z_0-9]*(?::-[^}]*)?\}', 'x', out)
    for _ in range(5):
        out = re.sub(r'\$\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)', 'x', out)
    out = re.sub(r'\$[0-9@*#?!]', '1', out)
    out = re.sub(r'\$[A-Za-z_][A-Za-z_0-9]*', 'x', out)
    return out


def find_close(src, i, rest):
    body, depth, j, cur = [], 0, i, rest
    while True:
        k, found = 0, None
        while k < len(cur):
            c = cur[k]
            if c == '\\':
                k += 2
                continue
            if c == '$' and k + 1 < len(cur) and cur[k + 1] == '(':
                depth += 1
                k += 2
                continue
            if depth > 0:
                if c == '(':
                    depth += 1
                elif c == ')':
                    depth -= 1
                k += 1
                continue
            if c == '"':
                found = k
                break
            k += 1
        if found is not None:
            body.append(cur[:found])
            return body, j
        body.append(cur)
        j += 1
        if j >= len(src):
            return None, j
        cur = src[j]


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), 'pc3')
    bad, total = [], 0
    for f in sorted(glob.glob(os.path.join(root, '*.sh'))):
        src = open(f).read().split('\n')
        i = 0
        while i < len(src):
            m = OPEN.search(src[i])
            if not m:
                i += 1
                continue
            body, j = find_close(src, i, src[i][m.end():])
            if body is None or j == i:
                i += 1
                continue
            total += 1
            try:
                compile(unescape('\n'.join(body)), '<snippet>', 'exec')
            except SyntaxError as e:
                bad.append('%s:%d: %s: %s (snippet line %s)' % (f, i + 1, type(e).__name__, e.msg, e.lineno))
            i = j + 1
    # BL4276: the inspect report's schema: a window has "chrome" (true for a compositor-decorated window), not a "decoration" object, and there is no focused_app_name key.
    # (Comments are skipped; the scripts in KNOWN_STALE still read the old keys: BL4292 is to rewrite them, until then they warn.)
    KNOWN_STALE = {'check-bl115-app-menu.sh', 'check-bl194-titlebar.sh', 'check-wn1-titlebar.sh'}
    for f in sorted(glob.glob(os.path.join(root, '*.sh'))):
        text = '\n'.join(l for l in open(f).read().split('\n') if not l.lstrip().startswith('#'))
        problems = []
        if 'focused_app_name' in text:
            problems.append('%s: reads the inspect key focused_app_name, which the report does not have (windows[].focused)' % f)
        if re.search(r"get\('decoration'", text) and 'chrome' not in text:
            problems.append("%s: reads w.get('decoration') from the inspect report: a window has \"chrome\", not a decoration object" % f)
        for pr in problems:
            if os.path.basename(f) in KNOWN_STALE:
                print('WARN (BL4292) ' + pr)
            else:
                bad.append(pr)
    for b in bad:
        print(b)
    print('lint-pc3-python-blocks: %d multi-line python blocks, %d problems' % (total, len(bad)))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
