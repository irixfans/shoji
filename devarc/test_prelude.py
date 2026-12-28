import importlib.util
import os
import pathlib
import tempfile
import threading
import time
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)

GATE = "236+160+326+120+" + "ab" * 32


class PreludeTests(unittest.TestCase):
    def setUp(self):
        self.sent = []
        run_qemu.monitor = lambda mon, cmd: self.sent.append(cmd) or ""
        self.log = tempfile.NamedTemporaryFile()
        self.log.write(b"Option?\n")
        self.log.flush()
        self.addCleanup(self.log.close)

    def run_prelude(self, steps):
        run_qemu.prelude(None, self.log.name, steps, "mon", board="ip35prom")

    def test_a_key_step_sends_the_key_to_the_monitor(self):
        self.run_prelude("key:ctrl-alt-delete;key:ret")
        self.assertEqual(self.sent, ["sendkey ctrl-alt-delete", "sendkey ret"])

    def test_a_reset_step_resets_the_machine_after_the_text_it_waited_for(self):
        self.run_prelude("expect:Option?;reset;key:ret")
        self.assertEqual(self.sent, ["system_reset", "sendkey ret"])

    def test_a_gate_step_waits_for_the_screen_before_the_next_step(self):
        shown = []
        run_qemu.wait_screen = lambda mon, board, gate, deadline, tmp: shown.append((gate, board)) or True
        self.run_prelude(f"gate:{GATE};key:ret")
        self.assertEqual(shown, [(GATE, "ip35prom")])
        self.assertEqual(self.sent, ["sendkey ret"])

    def test_a_gate_whose_screen_never_shows_stops_the_run_instead_of_typing_into_the_wrong_screen(self):
        run_qemu.wait_screen = lambda *a: False
        os.environ["EXPECT_SECS"] = "1"
        self.addCleanup(os.environ.pop, "EXPECT_SECS")
        with self.assertRaises(SystemExit) as e:
            self.run_prelude(f"gate:{GATE};key:ret")
        self.assertIn("screen", str(e.exception))
        self.assertEqual(self.sent, [])

    def test_a_raw_step_sends_its_escapes_as_bytes_and_adds_no_enter(self):
        class Conn:
            sent = b""

            def sendall(self, b):
                Conn.sent += b

        run_qemu.prelude(Conn(), self.log.name, "raw:6\\r;raw:\\x1b[B", "mon", board="ip35prom")
        self.assertEqual(Conn.sent, b"6\r\x1b[B")

    def test_an_expect_step_takes_an_escape_in_its_text(self):
        self.log.write(b"\x1b[7mConfigure\n")
        self.log.flush()
        self.run_prelude("expect:\\x1b[7mConfigure;key:ret")
        self.assertEqual(self.sent, ["sendkey ret"])

    def expect_while_flash_is_written(self, writes):
        """Runs an expect step with a 0.6 s wait; the text comes after `writes` flash writes 0.3 s apart."""
        flash = tempfile.NamedTemporaryFile()
        self.addCleanup(flash.close)

        def guest():
            for i in range(writes):
                time.sleep(0.3)
                os.utime(flash.name, ns=(i, i))
            if writes < 5:
                time.sleep(2)
            self.log.write(b"cold reset\n")
            self.log.flush()

        t = threading.Thread(target=guest)
        t.start()
        self.addCleanup(t.join)
        with mock.patch.dict(os.environ, {"EXPECT_SECS": "0.6"}):
            run_qemu.prelude(None, self.log.name, "expect:cold reset;key:ret", "mon", flash=flash.name)

    def test_an_expect_step_outlasts_its_wait_while_the_flash_is_being_written(self):
        self.expect_while_flash_is_written(8)
        self.assertEqual(self.sent, ["sendkey ret"])

    def test_an_expect_step_gives_up_once_the_flash_writes_stop(self):
        with self.assertRaises(SystemExit):
            self.expect_while_flash_is_written(2)


if __name__ == "__main__":
    unittest.main()
