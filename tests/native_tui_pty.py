"""Linux PTY smoke: run with AW_TEST_BINARY pointing to a full aw build.

No model requests, user profiles, credentials or terminal emulator required.
"""

import os
from pathlib import Path
import select
import signal
import subprocess
import tempfile
import termios
import time
import unittest


AW = Path(os.environ.get("AW_TEST_BINARY", "target/debug/aw")).resolve()
ENTER = b"\x1b[?1049h"
LEAVE = b"\x1b[?1049l"


class NativeTerminal(unittest.TestCase):
    def launch(self, *args):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.master, self.slave = os.openpty()
        self.addCleanup(os.close, self.master)
        self.addCleanup(os.close, self.slave)
        termios.tcsetwinsize(self.slave, (32, 105))
        self.original = termios.tcgetattr(self.slave)
        self.output = bytearray()
        self.child = subprocess.Popen(
            [AW, "--state-memory-only", "--model-id", "fixture", *args],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            cwd=home.name, env={"HOME": home.name, "TERM": "xterm-256color"},
            start_new_session=True,
        )
        self.addCleanup(self.stop)

    def stop(self):
        if self.child.poll() is None:
            self.child.kill()
            self.child.wait()

    def expect(self, marker, keys=b""):
        start = len(self.output)
        if keys:
            os.write(self.master, keys)
        deadline = time.monotonic() + 6
        while self.output.find(marker, start) < 0:
            if not select.select([self.master], [], [], max(0, deadline - time.monotonic()))[0]:
                self.fail(f"missing {marker!r}: {self.output[-300:]!r}")
            self.output.extend(os.read(self.master, 65536))

    def finished(self, expected):
        self.assertEqual(self.child.wait(timeout=5), expected)
        while select.select([self.master], [], [], 0)[0]:
            self.output.extend(os.read(self.master, 65536))
        self.assertEqual(termios.tcgetattr(self.slave), self.original)
        self.assertNotIn(b"\x1b[3J", self.output)

    def test_one_screen_across_workspace_resize_and_empty_exit(self):
        self.launch()
        self.expect(b"Ask")
        self.expect(b"TUI:", b"/tui\r")
        self.expect(b"Projects", b"/workspace\r")
        termios.tcsetwinsize(self.slave, (24, 80))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Sidebar")
        self.expect(b"Ask", b"/minimal\r")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertEqual(self.output.count(ENTER), 1)
        self.assertEqual(self.output.count(LEAVE), 1)
        self.assertTrue(self.output.endswith(LEAVE))

    def test_compat_interrupt_while_waiting_for_input(self):
        self.launch("--tui-mode", "compat")
        self.expect("› ".encode())
        self.child.terminate()
        self.finished(128 + signal.SIGTERM)
        self.assertNotIn(ENTER, self.output)
        self.assertNotIn(b"\x1b[6n", self.output)


if __name__ == "__main__":
    unittest.main()
