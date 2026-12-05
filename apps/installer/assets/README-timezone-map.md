# Offline installer timezone map

`world-land.json` contains the rings from Natural Earth's 1:110m land polygons,
rounded to three decimal degrees. Coordinates are longitude, latitude, using
WGS84; the renderer projects them equirectangularly and scan-converts at the
physical buffer resolution. There are 128 rings and 5,143 vertices. The map
contains coastlines, not timezone boundaries; selection chooses a displayed
IANA representative city.

Source: https://naturalearth.s3.amazonaws.com/110m_physical/ne_110m_land.zip
Downloaded 2026-11-27; SHA256:
`1926c621afd6ac67c3f36639bb1236134a48d82226dc675d3e3df53d02d2a3de`.
Dataset: https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/
Natural Earth data is public domain:
https://www.naturalearthdata.com/about/terms-of-use/
Made with Natural Earth, by Tom Patterson, Nathaniel Vaughn Kelso and contributors.

`timezone-cities.tsv` contains the representative coordinates for the installer's
19 named city choices, selected from IANA tzdata 2026f `/usr/share/zoneinfo/zone.tab`.
The source table declares its data public domain. UTC has no geographical city
marker and remains selectable through the searchable list. Kolkata is labelled
with its representative city name; Mumbai remains a search alias for that zone.

Regenerate without third-party Python dependencies:

```sh
python3 apps/installer/assets/generate-timezone-map.py /path/to/ne_110m_land.zip /usr/share/zoneinfo/zone.tab
```

No asset downloads or tzdata parsing are needed at installer runtime.
