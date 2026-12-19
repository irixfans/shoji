import glob
import importlib.util
import os
import pathlib
import socket
import tempfile
import threading
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class FakeQemu:
    """Stands in for QEMU: listens where the command line puts the console socket, and has no guest."""

    def __init__(self, cmd, **kw):
        path = next(a.split("path=")[1].split(",")[0] for a in cmd if a.startswith("socket,id=l1,path="))
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.bind(path)
        self.sock.listen(1)
        self.returncode = None

    def kill(self):
        self.returncode = -9
        self.sock.close()

    def wait(self, timeout=None):
        return self.returncode

    def poll(self):
        return self.returncode


class FailedRunTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = pathlib.Path(tmp.name)
        self.log = self.dir / "serial.log"
        (self.dir / "flash.raw").write_bytes(b"flash")
        env = {"EXPECT_SECS": "1", "TMPDIR": str(self.dir), "DEVARC_MACHINE": "origin350"}
        for name, value in env.items():
            patch = mock.patch.dict(os.environ, {name: value})
            patch.start()
            self.addCleanup(patch.stop)
        for obj, name, repl in ((run_qemu, "monitor", lambda mon, cmd: "regs of the run\n"), (run_qemu.subprocess, "Popen", FakeQemu)):
            patch = mock.patch.object(obj, name, repl)
            patch.start()
            self.addCleanup(patch.stop)

    def run_main(self, prelude, log_text):
        self.log.write_text(log_text)
        with mock.patch.dict(os.environ, {"DEVARC_PRELUDE": prelude, "DEVARC_STOP_AFTER": "0"}):
            with mock.patch.object(run_qemu.sys, "argv", ["run-qemu.py", "ip35prom", "qemu", str(self.dir / "flash.raw"), "-", str(self.log), "1"]):
                run_qemu.main()

    def test_a_failed_prelude_keeps_its_console_and_registers_when_the_next_run_passes(self):
        with self.assertRaises(SystemExit):
            self.run_main("expect:cold reset", "shim: installing\n")
        # the check's next run starts from a fresh log, and its own end writes the register dump again
        self.run_main("expect:Option?", "Option?\n")
        kept = glob.glob(f"{self.log}.failed-*/")
        self.assertEqual(len(kept), 1, kept)
        self.assertEqual((pathlib.Path(kept[0]) / "serial.log").read_text(), "shim: installing\n")
        self.assertEqual((pathlib.Path(kept[0]) / "serial.log.regs").read_text(), "regs of the run\n")
        self.assertEqual(self.log.read_text(), "Option?\n")

    def test_a_failed_prelude_keeps_the_flash_the_guest_changed_and_the_host_load(self):
        with self.assertRaises(SystemExit):
            self.run_main("expect:cold reset", "shim: installing\n")
        kept = pathlib.Path(glob.glob(f"{self.log}.failed-*/")[0])
        self.assertEqual((kept / "flash.raw").read_bytes(), b"flash")
        self.assertIn("loadavg", (kept / "host.txt").read_text())

    def test_a_passing_run_keeps_nothing(self):
        self.run_main("expect:Option?", "Option?\n")
        self.assertEqual(glob.glob(f"{self.log}.failed-*"), [])


if __name__ == "__main__":
    unittest.main()
