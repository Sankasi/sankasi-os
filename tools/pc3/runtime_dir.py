"""BL4451: resolve the compositor's runtime directory.

Rename phase 2 moved the runtime dir to $XDG_RUNTIME_DIR/sankasi (inspect
socket compositor.sock). Older installs and some test fixtures still use
the legacy 'sankasi' name. Prefer 'sankasi' when present; fall back to
'sankasi' only when the new dir does not exist. Never hard-code either
name at the call site — import this helper so every script tracks the
same rule.
"""
import os


def runtime_dir() -> str:
    """The compositor's runtime directory for this user."""
    base = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    new = os.path.join(base, "sankasi")
    if os.path.isdir(new):
        return new
    return os.path.join(base, "sankasi")


def compositor_sock() -> str:
    """Path to the compositor's inspect socket."""
    return os.path.join(runtime_dir(), "compositor.sock")