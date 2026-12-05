# Packaging — Lintian Status (BL22)

All `sankasi-*` debs pass lintian with **zero errors**. The warnings below are
non-blocking and documented here per BL22 requirements.

## Remaining Warnings (informational)

### Permission warnings (all packages)

The build runs under a non-root user, so staging directories inherit the
builder's umask (0775/0664) instead of the Debian-standard 0755/0644. These
are cosmetic on the target system where `dpkg` installs files as root with
correct permissions. Fixing them requires either running the build as root or
adding explicit `chmod` calls for every staged path.

- `non-standard-dir-perm 0775 != 0755` — all directories
- `non-standard-file-perm 0664 != 0644` — all regular files

### sankasi-desktop maintainer script warnings

- `command-with-path-in-maintainer-script /usr/sbin/greetd` — postinst tests
  for greetd with an absolute path; this is intentional since greetd may not
  be in `$PATH` during early boot configuration.
- `maintainer-script-calls-systemctl` — postinst restarts greetd after
  writing its config; this is required for live reconfiguration without reboot.

### sankasi-core intentional override

- `package-installs-apt-sources` — suppressed via lintian override. The core
  metapackage intentionally ships `/etc/apt/sources.list.d/sankasi.sources`
  so every installed system can reach the Sankasi package repository.

## Repo Metadata Signing & Expiry (BL233)

The Sankasi apt repository signs `Release` with both detached (`Release.gpg`)
and inline (`InRelease`) GPG signatures. Clients verify these via the
`Signed-By` field in `/etc/apt/sources.list.d/sankasi.sources`.

### Key Expiry Policy

- **Signing keys MUST have an expiry date.** Never use `Expire-Date: 0`.
- Recommended lifetime: **1 year** for the primary signing key, **6 months**
  for subkeys used in automated builds.
- Set expiry at key generation time:
  ```bash
  # In gpg batch file, replace Expire-Date: 0 with:
  Expire-Date: 1y
  ```
- To extend an existing key before it expires:
  ```bash
  export GNUPGHOME=/srv/sankasi/apt-key
  gpg --edit-key archive@sankasi.local
  gpg> expire        # set new expiry (e.g. 1y)
  gpg> save
  # Re-export public key so clients get updated expiry
  gpg --armor --export archive@sankasi.local \
    > /srv/sankasi/apt/sankasi-archive-keyring.gpg
  # Re-sign Release so InRelease carries fresh signature timestamp
  bash image/publish-apt.sh
  ```

### Key Rotation Runbook

When rotating the signing key (scheduled or emergency):

1. **Generate new key** with expiry:
   ```bash
   export GNUPGHOME=/srv/sankasi/apt-key
   cat > /tmp/gpg-batch <<EOF
   %no-protection
   Key-Type: RSA
   Key-Length: 4096
   Subkey-Type: RSA
   Subkey-Length: 4096
   Name-Real: Sankasi OS Archive Signing Key (2027)
   Name-Email: archive@sankasi.local
   Expire-Date: 1y
   %commit
   EOF
   gpg --batch --gen-key /tmp/gpg-batch && rm /tmp/gpg-batch
   ```

2. **Export new public key** alongside old one (dual-key transition):
   ```bash
   gpg --armor --export archive@sankasi.local \
     > /srv/sankasi/apt/sankasi-archive-keyring.gpg
   ```
   The exported keyring should contain **both** old and new keys during the
   transition period so clients can verify either signature.

3. **Re-sign Release** with the new key:
   ```bash
   bash image/publish-apt.sh
   ```

4. **Distribute updated keyring** to all clients:
   - Build and publish a new `sankasi-archive-keyring` package containing
     both keys.
   - Or push the updated `.gpg` file to the repo root so clients can
     re-fetch via `apt update` (the keyring URL in `.sources` points here).

5. **Wait for transition period** (minimum 2 weeks) to ensure all clients
   have fetched the new keyring.

6. **Revoke old key** after transition:
   ```bash
   gpg --edit-key <OLD_KEY_FINGERPRINT>
   gpg> revkey
   gpg> save
   # Re-export (now contains only new key + revocation of old)
   gpg --armor --export archive@sankasi.local \
     > /srv/sankasi/apt/sankasi-archive-keyring.gpg
   bash image/publish-apt.sh
   ```

7. **Verify** on a clean client:
   ```bash
   sudo apt update   # must succeed without NO_PUBKEY or EXPKEYSIG
   sudo apt install sankasi-desktop   # must verify signature
   ```

### Automated Expiry Check

Add to CI or a weekly cron job:
```bash
export GNUPGHOME=/srv/sankasi/apt-key
EXPIRY=$(gpg --list-keys --with-colons archive@sankasi.local \
  | grep '^pub\|^sub' | awk -F: '{print $7}' | sort -n | head -1)
NOW=$(date +%s)
WARN_THRESHOLD=$((30 * 86400))  # 30 days
if [ "$((EXPIRY - NOW))" -lt "$WARN_THRESHOLD" ]; then
  echo "WARNING: signing key expires in $((( EXPIRY - NOW ) / 86400)) days"
  exit 1
fi
```

## greetd.service: a dpkg-divert, not an override (BL1793, BL1802)

**Decision: divert Debian's unit; do not drop in; do not ship a copy in /etc.**

Debian's `greetd.service` orders greetd `After=plymouth-quit-wait.service`, which runs `plymouth --wait` and does not finish until
Plymouth has quit: the greeter started 25 s late on the test machine (26 Nov). A systemd drop-in cannot take that ordering away: on systemd 257 an
empty `After=` in a drop-in does not reset the list of the unit file (measured on the test machine, `systemctl show greetd.service -p After` still
listed plymouth-quit-wait.service). Only a unit file replaces it.

| Option | Verdict |
|---|---|
| Drop-in under `/etc/systemd/system/greetd.service.d/` | cannot remove the ordering: rejected as the whole answer (the drop-ins we do ship still apply on top: `sankasi.conf`, `plymouth-handoff.conf`) |
| Full unit in `/etc/systemd/system/greetd.service` (BL1793's state) | works (higher priority), but lintian says `systemd-service-in-odd-location`; an override only hides the tag |
| `dpkg-divert` of `/usr/lib/systemd/system/greetd.service`, ours shipped at that path | chosen |

How it works (image/build-deb.sh, sankasi-desktop): the **preinst** diverts Debian's unit to `greetd.service.distrib` (`dpkg-divert
--package sankasi-desktop --add --rename`), and the package ships its unit at the original path; greetd upgrades land in the
`.distrib` name. The **postrm** (remove, purge, aborted install or upgrade) deletes our unit, removes the diversion and renames
Debian's unit back, so a removal leaves the original byte for byte. The preinst also deletes the copy older builds put in
`/etc/systemd/system/greetd.service` (recognised by its first line). The unit is no longer a conffile and there is no lintian override
for it. (The BL108 mask symlink `etc/systemd/system/systemd-binfmt.service -> /dev/null` keeps its override: a mask is a symlink to
`/dev/null` by design.)

Test: `image/tests/test-bl1802-greetd-divert.sh [deb]`: lintian reports no greetd tag and the override file has no greetd entry; a
debian:trixie container with the real greetd package installs the deb (diversion present, our unit in place, Debian's kept, the old
/etc copy gone) and removes it (original restored byte for byte, diversion gone); and `tools/vm/check-greetd-boot.sh diverted`
boots a real systemd Debian root in QEMU with the unit and drop-ins taken from the built deb: the greeter session starts and
`systemctl is-active greetd` prints `active`.

## Tests

- Run `image/tests/test-lintian-clean.sh` to verify zero errors across all
  packages. This test is part of the packaging CI stage.
- Run `tools/pc3/check-bl233-repo-expiry.sh` to verify apt rejects expired
  repo metadata in a chroot. Standalone PASS/FAIL; requires root for chroot.