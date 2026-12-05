"""Real signed temporary apt repository: candidate/epoch/source changelog URIs."""
from email.parser import Parser
from functools import partial
import gzip
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest

REPO = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("publish_changelogs", REPO / "image/publish-changelogs.py")
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args):
        pass


class ChangelogPublicationTests(unittest.TestCase):
    def test_source_uri_uses_source_version_epoch_and_library_prefix(self):
        for control, expected in [
            ("Package: sankasi-desktop\nVersion: 1:2.0+g445\n", "main/s/sankasi-desktop/sankasi-desktop_2.0+g445_changelog"),
            ("Package: sankasi-session\nVersion: 2:3.0+b1\nSource: libsankasi (2:3.0)\n", "main/libs/libsankasi/libsankasi_3.0_changelog"),
        ]:
            self.assertEqual(str(publisher.source_path(Parser().parsestr(control), "main")), expected)

    def test_real_apt_fetches_exact_changelog_from_signed_repository(self):
        with tempfile.TemporaryDirectory(prefix="bl445-apt-") as temp:
            root = Path(temp)
            repo, keys, apt = root / "repo", root / "keys", root / "apt"
            (repo / "dists/unstable").mkdir(parents=True)
            keys.mkdir(mode=0o700)
            env = {**os.environ, "GNUPGHOME": str(keys), "LC_ALL": "C", "PAGER": "cat"}

            def checked(command, **kwargs):
                result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=30, **kwargs)
                self.assertEqual(result.returncode, 0, f"{command}:\n{result.stdout}\n{result.stderr}")
                return result.stdout

            checked(["gpg", "--batch", "--pinentry-mode", "loopback", "--passphrase", "", "--quick-generate-key",
                     "BL445 isolated repository <test@example.invalid>", "ed25519", "sign", "0"])
            server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=str(repo)))
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                def package(name, version, note, source=None):
                    stage = root / f"stage-{name}-{version}"
                    (stage / "DEBIAN").mkdir(parents=True)
                    control = f"Package: {name}\nVersion: {version}\nArchitecture: amd64\nMaintainer: Test <test@example.invalid>\nDescription: real apt fixture\n"
                    if source:
                        control += f"Source: {source}\n"
                    (stage / "DEBIAN/control").write_text(control)
                    if note is not None:
                        doc = stage / "usr/share/doc" / name
                        doc.mkdir(parents=True)
                        text = f"{name} ({version}) unstable; urgency=medium\n\n  * {note}\n\n -- Test <test@example.invalid>  Fri, 27 Nov 2026 10:00:00 +0000\n"
                        (doc / "changelog.gz").write_bytes(gzip.compress(text.encode(), mtime=0))
                    deb = root / f"{name}_{version}_amd64.deb"
                    checked(["dpkg-deb", "--build", "--root-owner-group", str(stage), str(deb)])
                    return deb

                debs = [package("sankasi-desktop", "1:1.0+old", "Old candidate changelog."),
                        package("sankasi-desktop", "1:2.0+g445", "Fix update progress and crash recovery."),
                        package("sankasi-session", "2:3.0+b1", "Source version changelog.", "libsankasi (2:3.0)"),
                        package("sankasi-desktop-dbgsym", "1:2.0+g445", None),
                        package("sankasi-test-support", "1.0", None)]
                url = f"http://127.0.0.1:{server.server_port}"
                env.update(SANKASI_APT_DIR=str(repo), SANKASI_APT_KEY_DIR=str(keys), SANKASI_APT_PUBLIC_URL=url)
                checked(["bash", str(REPO / "image/publish-apt.sh"), *map(str, debs)])
                key = root / "public.gpg"
                key.write_bytes(subprocess.check_output(["gpg", "--batch", "--export"], env=env))
                for directory in ["etc/apt/preferences.d", "var/lib/apt/lists/partial", "var/cache/apt/archives/partial", "var/lib/dpkg"]:
                    (apt / directory).mkdir(parents=True)
                (apt / "var/lib/dpkg/status").write_text("")
                sources = apt / "etc/apt/sources.list"
                sources.write_text(f"deb [signed-by={key}] {url} unstable main\n")
                command = ["apt-get", "-o", f"Dir={apt}", "-o", f"Dir::Etc::sourcelist={sources}",
                           "-o", "Dir::Etc::sourceparts=-", "-o", "Dir::Etc::parts=-", "-o", "Dir::Etc::main=-",
                           "-o", f"Dir::State::status={apt / 'var/lib/dpkg/status'}", "-o", "APT::Architecture=amd64",
                           "-o", "Debug::NoLocking=1"]
                checked(command + ["update"])
                for candidate, note in [("sankasi-desktop=1:2.0+g445", "Fix update progress and crash recovery."),
                                        ("sankasi-desktop=1:1.0+old", "Old candidate changelog."),
                                        ("sankasi-session=2:3.0+b1", "Source version changelog.")]:
                    text = checked(command + ["changelog", "-q", "--", candidate], cwd=root)
                    self.assertIn(note, text)
                    if candidate.endswith("g445"):
                        self.assertNotIn("Old candidate changelog.", text)
                unavailable = subprocess.run(command + ["changelog", "-q", "--", "sankasi-test-support=1.0"],
                                             env=env, capture_output=True, text=True, timeout=30, cwd=root)
                self.assertEqual(unavailable.returncode, 100, "missing notes must stay explicitly unavailable, never fabricated")
                self.assertIn("Package: sankasi-desktop-dbgsym", (repo / "dists/unstable/main/binary-amd64/Packages").read_text())
                # Backfill a missing current-candidate file, then prove republishing
                # a different package restores it without changing candidate data.
                current = repo / "changelogs/main/s/sankasi-desktop/sankasi-desktop_2.0+g445_changelog"
                original = current.read_bytes()
                current.unlink()
                checked(["bash", str(REPO / "image/publish-apt.sh"), str(debs[-1])])
                self.assertEqual(current.read_bytes(), original)
                self.assertIn("Changelogs: " + url, (repo / "dists/unstable/Release").read_text())
            finally:
                server.shutdown()
                server.server_close()
                thread.join()
                subprocess.run(["gpgconf", "--kill", "gpg-agent"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    unittest.main()
