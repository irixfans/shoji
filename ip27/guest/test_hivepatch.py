import importlib.util
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("test_hivelib", HERE.parents[1] / "tools/ntsetup/test_hivelib.py")
sys.path.insert(0, str(HERE.parents[1] / "tools/ntsetup"))
test_hivelib = importlib.util.module_from_spec(spec)
spec.loader.exec_module(test_hivelib)


class CommandLine(unittest.TestCase):
    def run_cli(self, hive, *args):
        with tempfile.TemporaryDirectory() as t:
            p = pathlib.Path(t, "hive")
            p.write_bytes(hive)
            r = subprocess.run([sys.executable, "-I", str(HERE / "hivepatch.py"), str(p), *args], capture_output=True, text=True)
            return r, p.read_bytes()

    def test_a_dword_is_set_in_place(self):
        before = bytes(test_hivelib.hive())
        r, after = self.run_cli(before, "\\Svc", "Start", "4")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(sum(a != b for a, b in zip(after, before)), 1)

    def test_a_binary_is_set_with_hex(self):
        before = bytes(test_hivelib.hive(2, 3))
        r, after = self.run_cli(before, "\\Svc", "Start", "hex:0000")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotEqual(after, before)

    def test_a_missing_value_fails(self):
        r, _ = self.run_cli(bytes(test_hivelib.hive()), "\\Svc", "Nope", "4")
        self.assertNotEqual(r.returncode, 0)


if __name__ == "__main__":
    unittest.main()
