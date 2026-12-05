# Changelog

## Rename to Sankasi (December 2026)

Sankasi OS was developed under an earlier name. Every name in the code, the packages and the installed system is now
Sankasi:

- Environment variables are `SANKASI_*`.
- Binaries are `sankasi-*` (for example `sankasi-compositor`), and the system and user folders are `.../sankasi`
  (`/etc/sankasi`, `/var/lib/sankasi`, `/run/sankasi`, `~/.config/sankasi`, ...).
- App ids are `org.sankasi.*`; the light and graphite themes are `sankasi-silver` and `sankasi-graphite`.
- The Cargo packages and crates are `sankasi-*` / `sankasi_*`.
- The compositor's Wayland protocols are `sankasi_*_v1`.
- The package maintainer is the Sankasi OS Project <hello@sankasi.com>.
- The assistant is Ask Sankasi: the service is `sankasi-assistant` on `org.sankasi.Assistant1`, and its settings in
  `desktop.json` are `ask_sankasi_*` (the old keys are renamed on the first start; the original file is kept in
  `.ids-backup/`).

### Upgrading an installed system

Machines installed before the rename upgrade in place; nothing needs to be done by hand:

- the `sankasi-desktop` package moves `/etc/<old>` and `/var/lib/<old>` into the `sankasi` folders, rewrites the app and
  theme ids in system settings (keeping the originals in `/var/backups/sankasi-before-id-rename.tar.gz`) and keeps a
  link at the old compositor path;
- on its first start the compositor moves each person's folders and rewrites the ids in their settings (originals in
  `.ids-backup/` in each folder).

### Legacy names that are still recognised

To carry such machines over, a few old names are still read, never written. In Rust code they all come from one module,
`crates/sankasi-env/src/legacy.rs`, which also documents where each one is used: the environment variable prefix, the
folder name, the app id prefixes, the theme ids, the compositor's old binary name and two cursor theme names. Outside Rust
the same names appear in the `sankasi-desktop` maintainer scripts (`image/build-deb.sh`), the upgrade tests
(`image/tests/test-rename-phase2-upgrade.sh`, `test-rename-phase3-upgrade.sh`, `test-bl694-*-wallpapers.sh`) and the
lints that keep the old name out of user-visible text (`compositor/tests/brand_string_lint.rs`,
`tools/no_*_in_ui_strings.sh`). They can be removed once upgrades from pre-rename installs are no longer supported.
