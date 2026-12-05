#!/usr/bin/env python3
"""BL615: Verify Obsidian Black surface roles use #090B0F, not warm #121110/#1A1918."""
import json
import os

WARM_HEXES = {'121110', '1A1918'}
OBSIDIAN_BG = '#090B0F'

def find_warm_values(obj, path=''):
    """Recursively find any remaining warm hex values in the token tree."""
    violations = []
    if isinstance(obj, str):
        upper = obj.upper().replace('#', '')
        if upper in WARM_HEXES:
            violations.append((path, obj))
    elif isinstance(obj, dict):
        for k, v in obj.items():
            p = f'{path}.{k}' if path else k
            violations.extend(find_warm_values(v, p))
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            violations.extend(find_warm_values(v, f'{path}[{i}]'))
    return violations

def test_no_warm_hex_in_tokens():
    """BL615: no warm #121110 or #1A1918 values remain in design/tokens.json."""
    tokens_path = os.path.join(os.path.dirname(__file__), '..', 'tokens.json')
    with open(tokens_path) as f:
        data = json.load(f)
    violations = find_warm_values(data)
    assert not violations, (
        f"BL615 FAIL: {len(violations)} warm hex values remain:\n"
        + '\n'.join(f'  {p}: {v}' for p, v in violations[:10])
    )

def test_window_token_is_obsidian_black():
    """BL615: top-level window surface token resolves to Obsidian Black #090B0F."""
    tokens_path = os.path.join(os.path.dirname(__file__), '..', 'tokens.json')
    with open(tokens_path) as f:
        data = json.load(f)
    # The top-level 'window' key under color.dark or similar
    def find_window_bg(obj, path=''):
        if isinstance(obj, dict):
            if 'window' in obj and isinstance(obj['window'], str):
                return obj['window']
            for k, v in obj.items():
                result = find_window_bg(v, f'{path}.{k}' if path else k)
                if result:
                    return result
        return None

    # Check the obsidian-black specific token
    obsidian_window = None
    if 'theme' in data and 'obsidian-black' in data.get('theme', {}):
        ob = data['theme']['obsidian-black']
        if isinstance(ob, dict) and 'base' in ob:
            base = ob['base']
            if isinstance(base, dict) and 'window' in base:
                obsidian_window = base['window']

    # Also check top-level window token
    top_window = data.get('window')

    print(f"Top-level window token: {top_window}")
    print(f"Obsidian Black window token: {obsidian_window}")

    # The primary window token should be Obsidian Black
    assert top_window == OBSIDIAN_BG, (
        f"BL615 FAIL: window token is {top_window}, expected {OBSIDIAN_BG}"
    )

if __name__ == '__main__':
    test_no_warm_hex_in_tokens()
    print("PASS: test_no_warm_hex_in_tokens")
    test_window_token_is_obsidian_black()
    print("PASS: test_window_token_is_obsidian_black")
    print("All BL615 tests passed")