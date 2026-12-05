"""Generate the bundled offline map; source/provenance in README-timezone-map.md."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import zipfile

parser = argparse.ArgumentParser(__doc__)
parser.add_argument('land_zip', type=Path)
parser.add_argument('zone_tab', type=Path)
args = parser.parse_args()
assert hashlib.sha256(args.land_zip.read_bytes()).hexdigest() == '1926c621afd6ac67c3f36639bb1236134a48d82226dc675d3e3df53d02d2a3de'
root = Path(__file__).resolve().parent
with zipfile.ZipFile(args.land_zip) as archive:
    data = archive.read('ne_110m_land.shp')
position = 100
rings = []
while position < len(data):
    length = struct.unpack_from('>i', data, position + 4)[0] * 2
    record = data[position + 8:position + 8 + length]
    position += 8 + length
    if struct.unpack_from('<i', record)[0] != 5:
        continue
    parts, points = struct.unpack_from('<ii', record, 36)
    indices = list(struct.unpack_from('<' + 'i' * parts, record, 44)) + [points]
    offset = 44 + 4 * parts
    coords = [struct.unpack_from('<dd', record, offset + 16 * i) for i in range(points)]
    for start, end in zip(indices, indices[1:]):
        rings.append([[round(lon, 3), round(lat, 3)] for lon, lat in coords[start:end]])
(root / 'world-land.json').write_text(json.dumps(rings, separators=(',', ':')) + '\n')
state = (root.parent / 'src/state.rs').read_text().split('impl TimezoneEntry', 1)[1]
ids = set(re.findall(r'Self \{ id: "([^"]+)"', state)) - {'UTC'}
rows = []
found = set()
for line in args.zone_tab.read_text().splitlines():
    if not line or line.startswith('#'):
        continue
    fields = line.split('\t')
    if fields[2] not in ids:
        continue
    lat, lon = re.fullmatch(r'([+-]\d+)([+-]\d+)', fields[1]).groups()
    def degrees(text, digits):
        return (-1 if text[0] == '-' else 1) * (int(text[1:digits+1]) + int(text[digits+1:digits+3]) / 60 + (int(text[digits+3:]) / 3600 if text[digits+3:] else 0))
    rows.append(f'{fields[2]}\t{degrees(lat, 2):.5f}\t{degrees(lon, 3):.5f}')
    found.add(fields[2])
assert found == ids, (found, ids)
(root / 'timezone-cities.tsv').write_text('# IANA tzdata 2026f zone.tab representative coordinates (public domain).\n# IANA id, latitude, longitude (decimal degrees). UTC has no city marker.\n' + '\n'.join(rows) + '\n')
