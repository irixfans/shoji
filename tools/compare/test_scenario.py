import pathlib
import stat
import tempfile
import unittest

import scenario


class SteadyStart(unittest.TestCase):
    def fake_origami(self, d, exit_for=""):
        path = pathlib.Path(d) / "origami"
        path.write_text(f'#!/bin/sh\necho "$@" >> "{d}/calls"\n[ "$2" = "{exit_for}" ] && exit 1\nexit 0\n')
        path.chmod(path.stat().st_mode | stat.S_IEXEC)
        return str(path)

    def test_attaches_the_script_then_continues(self):
        with tempfile.TemporaryDirectory() as d:
            run_dir = pathlib.Path(d) / "run"
            run_dir.mkdir()
            self.assertEqual(scenario.steady_start(self.fake_origami(d), "r1", run_dir), "")
            self.assertEqual((pathlib.Path(d) / "calls").read_text().splitlines(),
                             ["qemu-gdb r1 -ex source /run-output/steady.gdb", "qmp r1 cont"])
            script = (run_dir / "steady.gdb").read_text()
            self.assertIn("break rr_kick_next_cpu if", script)
            self.assertIn('"call_rcu"', script)

    def test_a_failed_attach_does_not_continue(self):
        with tempfile.TemporaryDirectory() as d:
            run_dir = pathlib.Path(d) / "run"
            run_dir.mkdir()
            self.assertIn("qemu-gdb failed", scenario.steady_start(self.fake_origami(d, "r1"), "r1", run_dir))
            self.assertNotIn("qmp", (pathlib.Path(d) / "calls").read_text())


class IndyDisk(unittest.TestCase):
    def test_disk_bytes_lead_a_64_mib_disk(self):
        with tempfile.TemporaryDirectory() as d:
            src, dest = pathlib.Path(d) / "vh.img", pathlib.Path(d) / "disk.raw"
            src.write_bytes(b"\x0b\xe5\xa9\x41" + bytes(508))
            scenario.write_disk(dest, src)
            self.assertEqual(dest.stat().st_size, 64 << 20)
            self.assertEqual(dest.read_bytes()[:512], src.read_bytes())

    def test_no_disk_is_empty_and_too_big_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            dest = pathlib.Path(d) / "disk.raw"
            scenario.write_disk(dest, None)
            self.assertEqual(dest.stat().st_size, 64 << 20)
            self.assertEqual(dest.read_bytes()[:512], bytes(512))
            big = pathlib.Path(d) / "big.img"
            big.write_bytes(bytes((64 << 20) + 1))
            with self.assertRaises(SystemExit):
                scenario.write_disk(dest, big)


if __name__ == "__main__":
    unittest.main()
