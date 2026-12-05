# Linux xe graphics driver: patches used by Sankasi OS

These patches keep one mapping per screen buffer alive, so showing video costs less processor time. They change the
Linux kernel's `xe` driver and are published under its licence, GPL-2.0-only. The package `sankasi-xe-ggtt-dkms` in our
releases contains the same change in source form.
