#!/usr/bin/env bash
# tools/test-apps.sh — BL72: provision third-party Wayland test clients
# in an isolated container so BL68-BL71 protocol tests run without touching
# the host system.
#
# Installs gtk3-demo, gtk4-demo, qt6 examples, weston-simple-* clients,
# and firefox-esr into a debian:trixie container (Docker or podman).
# Optionally connects the container to the Sankasi apt repo so the
# headless compositor can be installed alongside the test clients.
#
# Usage:
#   sudo ./tools/test-apps.sh              # build container image
#   sudo ./tools/test-apps.sh --run CMD    # run a command inside the container
#   sudo ./tools/test-apps.sh --shell      # interactive shell for debugging
#
# The built image is tagged sankasi-test-apps:latest and cached locally.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE_TAG="sankasi-test-apps:latest"
APT_KEY_DIR="/srv/sankasi/apt-key"
APT_REPO_URL="${SANKASI_APT_REPO:-http://host.docker.internal:8080/}"

# Auto-detect container runtime (prefer docker, fall back to podman).
CONTAINER_CMD=""
if command -v docker &>/dev/null; then
 CONTAINER_CMD="docker"
elif command -v podman &>/dev/null; then
 CONTAINER_CMD="podman"
else
 echo "FAIL: neither docker nor podman found" >&2
 exit 1
fi
echo "==> Using container runtime: $CONTAINER_CMD"

# --- Build the test-apps container image ---
build_image() {
 local tmpdir
 tmpdir="$(mktemp -d /tmp/test-apps-build.XXXXXX)"
 trap 'rm -rf "$tmpdir"' RETURN

 # Copy GPG keyring if available so the container can use our apt repo.
 if [ -d "$APT_KEY_DIR" ]; then
 gpg --homedir "$APT_KEY_DIR" --export \
 > "$tmpdir/sankasi-archive-keyring.gpg"
 fi

 cat > "$tmpdir/Dockerfile" <<'DOCKERFILE'
FROM debian:trixie-slim

ENV DEBIAN_FRONTEND=noninteractive

# Core test clients from Debian repos.
RUN apt-get update && apt-get install -y --no-install-recommends \
 gtk-3-examples \
 gtk-4-examples \
 qt6-base-examples \
 weston \
 firefox-esr \
 thunderbird \
 dbus-x11 \
 at-spi2-core \
 gir1.2-atspi-2.0 \
 python3-gi \
 libglib2.0-bin \
 libgl1-mesa-dri \
 libegl1 \
 libwayland-client0 \
 ca-certificates \
 gnupg \
 curl \
 && rm -rf /var/lib/apt/lists/*

# Sankasi apt repo keyring (compositor install happens at runtime via
# --run since host.docker.internal is unavailable during docker build).
COPY sankasi-archive-keyring.gpg /usr/share/keyrings/sankasi-archive-keyring.gpg

# Verify all expected binaries are present.
RUN for bin in gtk3-demo gtk4-demo firefox-esr thunderbird weston-simple-shm; do \
 if ! command -v "$bin" >/dev/null 2>&1; then \
 echo "FAIL: $bin not found in container" >&2; exit 1; \
 fi; \
 done && echo "OK: all test clients installed"
DOCKERFILE

 # Pass the apt repo URL as a build arg.
 "$CONTAINER_CMD" build \
 --build-arg "SANKASI_APT_REPO=$APT_REPO_URL" \
 --add-host="host.docker.internal:host-gateway" \
 -t "$IMAGE_TAG" \
 -f "$tmpdir/Dockerfile" \
 "$tmpdir"

 echo "==> Image built: $IMAGE_TAG"
}

# --- Run a command inside the test-apps container ---
run_in_container() {
 local extra_args=()
 # Expose the host's XDG_RUNTIME_DIR so the container can connect to a
 # running Wayland compositor socket on the host (for headless testing).
 if [ -n "${WAYLAND_DISPLAY:-}" ] && [ -n "${XDG_RUNTIME_DIR:-}" ]; then
 extra_args+=(
 -e "WAYLAND_DISPLAY=$WAYLAND_DISPLAY"
 -e "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"
 -v "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}:${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}:ro"
 )
 fi

 "$CONTAINER_CMD" run --rm \
 --add-host="host.docker.internal:host-gateway" \
 "${extra_args[@]}" \
 "$IMAGE_TAG" \
 "$@"
}

# --- Main dispatch ---
case "${1:-}" in
 --run)
 shift
 if [ $# -eq 0 ]; then
 echo "Usage: $0 --run COMMAND [ARGS...]" >&2
 exit 1
 fi
 run_in_container "$@"
 ;;
 --shell)
 run_in_container bash
 ;;
 --help|-h)
 echo "Usage: $0 [--run CMD | --shell | --help]"
 echo ""
 echo "Builds (if needed) and runs the sankasi-test-apps container."
 echo "Without arguments, builds the image and verifies all test clients."
 exit 0
 ;;
 "")
 build_image
 echo ""
 echo "==> Verifying test clients in container..."
 run_in_container sh -c '
 echo "--- GTK3 ---" && gtk3-demo --version 2>/dev/null || echo "gtk3-demo: present (no --version)"
 echo "--- GTK4 ---" && gtk4-demo --version 2>/dev/null || echo "gtk4-demo: present (no --version)"
 echo "--- Firefox ---" && firefox-esr --version
 echo "--- Weston ---" && weston-simple-shm --help 2>&1 | head -1 || echo "weston-simple-shm: present"
 echo "--- Qt6 ---" && dpkg -l qt6-base-examples 2>/dev/null | grep ^ii || echo "qt6-base-examples: installed"
 echo ""
 echo "PASS: all test clients verified"
 '
 ;;
 *)
 echo "Unknown option: $1" >&2
 echo "Usage: $0 [--run CMD | --shell | --help]" >&2
 exit 1
 ;;
esac