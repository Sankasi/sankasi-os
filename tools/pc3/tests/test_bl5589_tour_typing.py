"""BL5589: the typing and browsing proofs of the tour: the keys exist, the report is read from the real socket, the proof is what the
typed text DID (a file, a server request), and a host with no browser skips loudly instead of failing as a broken step."""
import os
import re
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
PC3 = os.path.dirname(HERE)


def read(name):
    with open(os.path.join(PC3, name), encoding="utf-8") as f:
        return f.read()


class TourTypingProofs(unittest.TestCase):
    def test_sk_press_knows_the_keys_the_proofs_type(self):
        src = read("sk-press")
        for name in ('"-": "KEY_MINUS"', '".": "KEY_DOT"', '"/": "KEY_SLASH"', '";": "KEY_SEMICOLON"'):
            self.assertIn(name, src)

    def test_the_tour_reads_the_report_through_tour_report_not_a_guessed_socket(self):
        tour = read("screen-tour.sh")
        self.assertNotIn("sankasi-compositor.sock", tour, "the inspect socket is runtime_dir.compositor_sock, not a path of the tour's own")
        self.assertIn("tour-report.py", tour)
        rep = read("tour-report.py")
        self.assertIn("compositor_sock", rep)

    def test_every_typed_string_goes_through_type_text(self):
        tour = read("screen-tour.sh")
        self.assertRegex(tour, r"type_text\(\) \{")
        self.assertIn("shift+semicolon", tour, "the colon of host:port is Shift+;")

    def test_the_proofs_are_effects_not_echoes(self):
        tour = read("screen-tour.sh")
        self.assertIn("/tmp/tour-typed-ok", tour, "the terminal proof is a file the typed command creates")
        self.assertIn("tour-web.py", tour, "the browse proof is a request the browser makes to the tour's own server")
        self.assertRegex(tour, r"GET / \.\*\[Ff\]irefox")

    def test_a_host_without_a_browser_skips_the_browse_step_loudly(self):
        tour = read("screen-tour.sh")
        self.assertIn("tour: SKIPPED $id: no web browser is installed", tour)
        self.assertIn("tour-skipped.txt", tour)
        # a skipped step is not reported as a missing capture
        self.assertRegex(tour, r'grep -qx "\$mid" "\$T/tour-skipped.txt"')

    def test_the_bell_popover_is_opened_as_the_setup_of_its_capture(self):
        tour = read("screen-tour.sh")
        self.assertRegex(tour, r'cap_reset_retry "\$id" "\$settle" popup bell_open')

    def test_reduced_motion_can_be_set_without_a_begin(self):
        src = read("tour-motion.py")
        self.assertIn("also works without a `begin`", src)

    def test_alt_tab_uses_the_apps_the_machine_has(self):
        tour = read("screen-tour.sh")
        self.assertIn('command -v "$_a"', tour)


if __name__ == "__main__":
    unittest.main()
