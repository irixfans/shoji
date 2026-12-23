"""tools/bench/check sources an env file and reports what is missing (python3 -I tools/bench/test_check.py)."""
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

CHECK = pathlib.Path(__file__).resolve().parent / "check"
NT_CD = "ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso"


def script(path, body):
    path.write_text("#!/bin/sh\n" + body)
    path.chmod(0o755)
    return path


class Bench(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.d = pathlib.Path(self._tmp.name)
        (self.d / "kits" / pathlib.Path(NT_CD).parent).mkdir(parents=True)
        (self.d / "kits" / NT_CD).write_bytes(b"cd")
        (self.d / "setup").mkdir()
        self.qemu = script(self.d / "qemu", 'echo "QEMU emulator version 99"\n')

    def env(self, **kw):
        lines = {"SHOJI_BENCH": self.d, "NT_KITS": self.d / "kits", "SETUP_DISKS": self.d / "setup", "QEMU": self.qemu, **kw}
        f = self.d / "t.env"
        f.write_text("".join('export %s="%s"\n' % (k, v) for k, v in lines.items() if v is not None))
        return f

    def run_check(self, *args, **extra):
        env = {k: v for k, v in os.environ.items() if k not in ("SHOJI_BENCH", "QEMU", "IRIS", "INSTALLED")}
        r = subprocess.run([sys.executable, "-I", str(CHECK), *args], env={**env, **extra}, capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr

    def test_a_complete_env_passes_and_shows_the_qemu_version(self):
        rc, out = self.run_check(str(self.env()))
        self.assertEqual(rc, 0, out)
        self.assertIn("QEMU emulator version 99", out)

    def test_a_missing_path_is_named_and_fails(self):
        rc, out = self.run_check(str(self.env(INSTALLED=self.d / "gone.raw")))
        self.assertEqual(rc, 1)
        self.assertRegex(out, r"MISSING\s+INSTALLED\s+\S+gone\.raw")

    def test_a_qemu_that_does_not_run_fails(self):
        bad = script(self.d / "badqemu", "exit 3\n")
        rc, out = self.run_check(str(self.env(QEMU=bad)))
        self.assertEqual(rc, 1)
        self.assertIn("does not run", out)

    def test_the_nt_cd_must_be_in_the_kits(self):
        (self.d / "kits" / NT_CD).unlink()
        rc, out = self.run_check(str(self.env()))
        self.assertEqual(rc, 1)
        self.assertIn("NTWKS40A.iso", out)

    def test_an_env_that_sets_no_emulator_fails(self):
        rc, out = self.run_check(str(self.env(QEMU=None)))
        self.assertEqual(rc, 1)
        self.assertIn("QEMU nor IRIS", out)

    def test_a_value_left_in_the_shell_does_not_stand_in_for_the_env(self):
        rc, out = self.run_check(str(self.env(QEMU=None)), QEMU=str(self.qemu))
        self.assertEqual(rc, 1, out)

    def test_run_tool_variables_are_reported_but_not_required(self):
        rc, out = self.run_check(str(self.env(SHOJI_RUNS_DIR=self.d / "runs", SHOJI_RUN_TOOL=self.d / "o")))
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"absent\s+SHOJI_RUNS_DIR")
        self.assertRegex(out, r"absent\s+SHOJI_RUN_TOOL\s")

    def test_a_family_name_is_found_under_the_bench(self):
        fam = self.d / "ip99"
        fam.mkdir()
        (fam / "ip99.env").write_text(self.env().read_text())
        rc, out = self.run_check("ip99", SHOJI_BENCH=str(self.d))
        self.assertEqual(rc, 0, out)
        self.assertIn("ip99.env", out)

    def test_the_irix_disk_directory_needs_an_image(self):
        (self.d / "irix").mkdir()
        rc, out = self.run_check(str(self.env(IRIX_DISKS=self.d / "irix")))
        self.assertEqual(rc, 1)
        self.assertIn("no .chd", out)
        (self.d / "irix" / "x.chd").write_bytes(b"1")
        self.assertEqual(self.run_check(str(self.env(IRIX_DISKS=self.d / "irix")))[0], 0)

    def test_iris_needs_its_mkvh(self):
        i = self.d / "iris"
        i.mkdir()
        script(i / "iris", 'echo "indy_ip24 SGI Indy"\n')
        env = self.env(QEMU=None, IRIS=i)
        rc, out = self.run_check(str(env))
        self.assertEqual(rc, 1)
        self.assertIn("mkvh", out)
        script(i / "mkvh", "exit 0\n")
        self.assertEqual(self.run_check(str(env))[0], 0)


if __name__ == "__main__":
    unittest.main()
