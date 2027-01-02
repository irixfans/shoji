import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)

LINE = b"OrigiNT HAL (IP27): processor 1 not started: its restart block is not ready (status 0x0)\n"


class LaunchCapture(unittest.TestCase):
    def setUp(self):
        self.sent = []

        def monitor(mon, cmd):
            self.sent.append(cmd)
            return "00001000: 0x41524353 0x48000000 0x01000a00 0x002000a0\n" if cmd == "xp /4wx 0x1000" else ""

        run_qemu.monitor = monitor
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.log = pathlib.Path(tmp.name) / "serial.log"
        self.log.write_bytes(b"")
        run_qemu.LAUNCH_WATCH.update(log=str(self.log), pos=0)
        self.addCleanup(run_qemu.LAUNCH_WATCH.clear)

    def write(self, data):
        with self.log.open("ab") as f:
            f.write(data)

    def test_the_processors_and_restart_blocks_are_saved_once_per_line(self):
        self.write(LINE[:50])
        run_qemu.check_launch("mon")
        self.assertEqual(self.sent, [])
        self.write(LINE[50:])
        run_qemu.check_launch("mon")
        run_qemu.check_launch("mon")
        self.assertEqual(self.sent, ["info registers -a", "xp /4wx 0x1000", "xp /128wx 0x2000"])
        self.assertIn("== xp /128wx 0x2000", (self.log.parent / "serial.log.launch").read_text())

    def test_a_log_qemu_has_not_created_yet_is_not_an_error(self):
        self.log.unlink()
        run_qemu.check_launch("mon")
        run_qemu.STOP_WATCH.update(log=str(self.log), pos=0)
        self.addCleanup(run_qemu.STOP_WATCH.clear)
        run_qemu.check_stop("mon")
        self.assertEqual(self.sent, [])

    def test_the_idle_wait_looks_for_the_line(self):
        self.write(LINE)
        run_qemu.idle("mon", "o2", 0.1)
        self.assertIn("info registers -a", self.sent)


if __name__ == "__main__":
    unittest.main()
