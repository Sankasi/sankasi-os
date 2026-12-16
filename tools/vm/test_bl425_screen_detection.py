"""Real QEMU captures: Welcome's Next button must not masquerade as the greeter."""
import json
import unittest
from pathlib import Path

from qemu_drive import encrypted_swap_output, greeter_visible, session_visible

FIXTURES = Path(__file__).resolve().parents[2] / 'design/reviews/bl425-encrypted-install'


class InstalledScreenDetection(unittest.TestCase):
    def test_active_swap_query_accepts_real_serial_line_boundaries(self):
        transcript = json.loads((FIXTURES / 'swap-terminal.json').read_text())
        self.assertTrue(encrypted_swap_output(transcript))
        self.assertFalse(encrypted_swap_output('CRYPT-PLAIN-other\r\n'))
        self.assertFalse(encrypted_swap_output('/dev/vda2 partition 4194304 0 -2\r\n'))
        self.assertFalse(encrypted_swap_output('echo CRYPT-PLAIN-sankasi-swap\r\n'))

    def test_login_reaches_the_user_session_with_welcome_open(self):
        ok, detail = session_visible(FIXTURES / 'session.png')
        self.assertTrue(ok, detail)
        self.assertFalse(greeter_visible(FIXTURES / 'session.png')[0])

    def test_greeter_is_not_a_logged_in_session(self):
        self.assertTrue(greeter_visible(FIXTURES / 'greeter.png')[0])
        self.assertFalse(session_visible(FIXTURES / 'greeter.png')[0])

    def test_unlock_prompt_is_neither_greeter_nor_session(self):
        self.assertFalse(greeter_visible(FIXTURES / 'unlock.png')[0])
        self.assertFalse(session_visible(FIXTURES / 'unlock.png')[0])


if __name__ == '__main__':
    unittest.main()
