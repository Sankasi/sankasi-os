# Sankasi OS Apt Repository

Local signed apt repository for Sankasi packages, hosted on the build host and served
over HTTP to LAN clients (the test machine, etc.).

## Layout

| Path | Purpose |
|------|---------|
| `/srv/sankasi/apt/` | Published repo root (served via HTTP) |
| `/srv/sankasi/apt-key/` | GPG signing key (mode 700, never committed) |
| `/srv/sankasi/release/sankasi/` | Built `.deb` output from `build-deb.sh` |
| `image/publish-apt.sh` | Adds debs to pool and re-signs Release |
| `image/sankasi-archive-keyring/` | Keyring package source |
| `image/sankasi-sources/` | deb822 `.sources` file for clients |
| `image/sankasi-repo-server/` | systemd user unit serving the repo |

## Initial Setup (one-time on the build host)

The repository is pre-initialised at `/srv/sankasi/apt`. To recreate:

```bash
# 1. Create directory structure
mkdir -p /srv/sankasi/apt/{pool/main,dists/unstable/main/binary-amd64}
mkdir -p /srv/sankasi/apt-key && chmod 700 /srv/sankasi/apt-key

# 2. Generate signing key (batch mode, no passphrase)
export GNUPGHOME=/srv/sankasi/apt-key
cat > /tmp/gpg-batch <<EOF
%no-protection
Key-Type: RSA
Key-Length: 4096
Subkey-Type: RSA
Subkey-Length: 4096
Name-Real: Sankasi OS Archive Signing Key
Name-Email: archive@sankasi.local
Expire-Date: 0
%commit
EOF
gpg --batch --gen-key /tmp/gpg-batch
rm /tmp/gpg-batch

# 3. Export public key
gpg --armor --export archive@sankasi.local \
  > /srv/sankasi/apt/sankasi-archive-keyring.gpg

# 4. Publish initial deb(s)
bash image/publish-apt.sh
```

## Publishing New Packages

After `build-deb.sh` produces a new `.deb`:

```bash
# Auto-publishes latest from release dir
bash image/publish-apt.sh

# Or specify explicit path(s)
bash image/publish-apt.sh /path/to/package.deb
```

The script copies the deb into `pool/main/`, regenerates the `Packages`
index, and re-signs `Release` with both detached (`Release.gpg`) and
inline (`InRelease`) signatures.

It also publishes the changelog from each candidate `.deb` under
`changelogs/` and advertises its URI in the signed Release file. The Store
can then request the exact candidate with `apt-get changelog package=version`.
`SANKASI_APT_PUBLIC_URL` selects the client-visible repository root; it defaults
to `SANKASI_APT_REPO`, or `https://apt.example.org` when unset. Set it when
publishing a repository served at another address. Newest indexed release changelogs
are backfilled from the package index, and publishing remains idempotent.

## Serving the Repository

A systemd user service serves the repo over HTTP on port 8080:

```bash
# Install and enable (as the user who owns /srv/sankasi/apt)
cp image/sankasi-repo-server/sankasi-repo.service \
  ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now sankasi-repo.service
```

The service binds to `0.0.0.0:8080` so LAN clients can reach it at
`https://apt.example.org/`.

## Client Setup (the test machine and others)

### Option A: Install the keyring + sources packages

Build and install `sankasi-archive-keyring` and `sankasi-sources`:

```bash
# On the build host, build the keyring package
cd image/sankasi-archive-keyring
cp /srv/sankasi/apt/sankasi-archive-keyring.gpg \
  usr/share/keyrings/sankasi-archive-keyring.gpg
dpkg-deb --build --root-owner-group . /tmp/sankasi-archive-keyring_0.1.0_all.deb

# Copy both packages to the test machine and install
sudo dpkg -i sankasi-archive-keyring_0.1.0_all.deb
sudo cp sankasi.sources /etc/apt/sources.list.d/
sudo apt update
```

### Option B: Manual setup

```bash
# Import the signing key
curl -fsSL https://apt.example.org/sankasi-archive-keyring.gpg \
  | sudo gpg --dearmor -o /usr/share/keyrings/sankasi-archive-keyring.gpg

# Add the source
sudo tee /etc/apt/sources.list.d/sankasi.sources <<EOF
X-Repolib-Name: Sankasi OS
Enabled: yes
Types: deb
URIs: https://apt.example.org/
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
EOF

sudo apt update
```

## Upgrading on Clients

```bash
sudo apt update
sudo apt upgrade sankasi-desktop
```

The App Store Updates tab reads from PackageKit/apt, so once the repo is
configured, updates appear there automatically.

## Security Notes

- The signing key lives in `/srv/sankasi/apt-key/` (mode 700).
  **Never commit this directory.** It is excluded by `.gitignore`.
- The repo uses `unstable` suite — appropriate for development. For
  production, create a `stable` suite with pinned versions.
- HTTP is used for LAN convenience; the GPG signature provides integrity.
  For internet-facing repos, use HTTPS.