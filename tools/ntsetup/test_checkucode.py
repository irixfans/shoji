"""Host test for checkucode: `python3 -m unittest test_checkucode` in this directory. Needs mtools."""
import os
import pathlib
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
D_OFFSET = 12320 * 512
FILES = {"hq3_revB_HQ4.bin": b"host interface", "MGRAS/hq3_revB_HQ4.u": b"listing", "gevers.bin": b"probe"}


def sh(*args, **kw):
    return subprocess.run(args, capture_output=True, text=True, env={**os.environ, "MTOOLS_SKIP_CHECK": "1"}, **kw)


class CheckUcode(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR"))
        self.addCleanup(self._t.cleanup)
        self.root = pathlib.Path(self._t.name)
        self.tree = self.root / "tree"
        for name, data in FILES.items():
            p = self.tree / "$$/System32/ucode" / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(data)
        self.disk = self.root / "disk.raw"
        with open(self.disk, "wb") as f:
            f.truncate(D_OFFSET + 8 * 1024 * 1024)
        target = f"{self.disk}@@{D_OFFSET}"
        self.assertEqual(sh("mformat", "-T", "16000", "-h", "1", "-s", "32", "-i", target, "::").returncode, 0)
        for d in ("::WINNT", "::WINNT/system32", "::WINNT/system32/ucode", "::WINNT/system32/ucode/MGRAS"):
            self.assertEqual(sh("mmd", "-i", target, d).returncode, 0)
        self.target = target

    def put(self, name, data):
        p = self.root / "put"
        p.write_bytes(data)
        self.assertEqual(sh("mcopy", "-o", "-i", self.target, str(p), f"::WINNT/system32/ucode/{name}").returncode, 0)

    def check(self):
        return sh(str(HERE / "checkucode"), str(self.disk), str(self.tree))

    def test_a_disk_with_every_staged_file_unchanged_passes(self):
        for name, data in FILES.items():
            self.put(name, data)
        r = self.check()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("3 microcode files", r.stdout)

    def test_a_missing_file_fails_naming_it(self):
        for name, data in FILES.items():
            if name != "gevers.bin":
                self.put(name, data)
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("gevers.bin is not on D:", r.stderr)

    def test_a_changed_file_fails_naming_it(self):
        for name, data in FILES.items():
            self.put(name, data if name != "MGRAS/hq3_revB_HQ4.u" else b"other")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("MGRAS/hq3_revB_HQ4.u on D: differs", r.stderr)

    def test_a_tree_with_no_files_fails(self):
        for p in (self.tree / "$$/System32/ucode").rglob("*"):
            if p.is_file():
                p.unlink()
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("holds no files", r.stderr)


if __name__ == "__main__":
    unittest.main()
