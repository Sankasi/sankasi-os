BL1019 offline DEP-11 AppStream fixture

catalog.yml lists 12 desktop applications in Debian DEP-11 form (identity, C name/summary, category, icon).
icons-64x64.tar.gz holds one 64 px icon per entry under the file names the catalog refers to. The icons are simple
original placeholders made by gen-icons.py (no third-party artwork; part of Sankasi OS, Apache-2.0). They replaced
(5 Dec 2026) the packages' real icons from deb.debian.org, whose licences could not all be recorded. Like those, they
cover every PNG colour type the Store decoder must handle: RGBA, RGB, grayscale, grayscale+alpha and palette with a
transparent entry. Used to verify that cached artwork is drawn rather than generated identity tiles. No network or
system packages needed.

reference-rgba.png is a contact sheet of the same icons normalised independently by Pillow to 8-bit RGBA, in Browse
order. It is a pixel oracle even when the Store decoder rejects palette, grayscale or grayscale-alpha source files.

Regenerate both with: python3 apps/store/tests/fixtures/bl1019/gen-icons.py
