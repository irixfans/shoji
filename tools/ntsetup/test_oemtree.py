import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ENV = {**os.environ, "MTOOLS_SKIP_CHECK": "1"}
TOOLS = shutil.which("xorriso") and shutil.which("mcopy")


@unittest.skipUnless(shutil.which("minfo"), "needs mtools")
class DiskSize(unittest.TestCase):
    """SETUP_DISK_GIB grows D:, so the O2's 1 GiB crash dump fits beside its pagefile."""

    def test_a_3_gib_disk_has_a_fat16_d_drive_that_holds_them(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            disk = pathlib.Path(d) / "disk.raw"
            subprocess.run(["sh", HERE / "mkdisk.sh", disk], env={**ENV, "SETUP_DISK_GIB": "3"}, check=True)
            self.assertEqual(disk.stat().st_size, 3 << 30)
            out = subprocess.run(["minfo", "-i", f"{disk}@@{12320 * 512}", "::"], env=ENV, check=True, capture_output=True, text=True).stdout
            self.assertIn('disk type="FAT16', out)
            free = subprocess.run(["mdir", "-i", f"{disk}@@{12320 * 512}", "::"], env=ENV, check=True, capture_output=True, text=True).stdout
            self.assertGreater(int(free.rsplit("\n", 3)[-3].split("bytes")[0].replace(" ", "")), 3_000_000_000)


@unittest.skipUnless(TOOLS, "needs xorriso and mtools")
class LocalSource(unittest.TestCase):
    """mklocalsrc.sh stages the whole $OEM$ tree, not only TEXTMODE, into the local source Setup reads."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR"))
        self.addCleanup(self.tmp.cleanup)
        t = pathlib.Path(self.tmp.name)
        cd = t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        (cd / "KBDUS.DLL").write_bytes(b"kbd")
        (cd / "SETUPP.INI").write_bytes(b"ini")
        self.iso = t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", self.iso, "-map", t / "cd", "/", "-commit"], check=True, capture_output=True)
        self.disk = t / "disk.raw"
        subprocess.run(["sh", HERE / "mkdisk.sh", self.disk], check=True)
        self.work = t / "work"
        self.work.mkdir()
        self.tm = t / "tm"
        self.tm.mkdir()
        (self.tm / "txtsetup.oem").write_bytes(b"oem")
        self.oem = t / "oem"
        (self.oem / "$$" / "PROBE").mkdir(parents=True)
        (self.oem / "$$" / "PROBE" / "A.TXT").write_bytes(b"a")
        (self.oem / "D" / "SUB").mkdir(parents=True)
        (self.oem / "D" / "SUB" / "B.TXT").write_bytes(b"b")
        (self.oem / "CMDLINES.TXT").write_bytes(b"[Commands]\r\n")

    def stage(self, *extra):
        subprocess.run(["sh", HERE / "mklocalsrc.sh", self.disk, self.work, self.tm, *extra],
                       env={**ENV, "NT_CD": str(self.iso)}, check=True, capture_output=True)

    def files(self):
        vol = f"{self.disk}@@{12320 * 512}"
        out = subprocess.run(["mdir", "-/", "-b", "-i", vol, "::$WIN_NT$.~LS/$OEM$"], env=ENV, capture_output=True, text=True)
        root = "::/$WIN_NT$.~LS/$OEM$/"
        return sorted(l.removeprefix(root).rstrip("/").upper() for l in out.stdout.splitlines() if l != root)

    def test_oem_tree_is_staged_beside_textmode(self):
        self.stage(self.oem)
        self.assertEqual(self.files(), ["$$", "$$/PROBE", "$$/PROBE/A.TXT", "CMDLINES.TXT", "D", "D/SUB", "D/SUB/B.TXT",
                                        "TEXTMODE", "TEXTMODE/TXTSETUP.OEM"])

    def test_no_tree_keeps_only_textmode(self):
        self.stage()
        self.assertEqual(self.files(), ["TEXTMODE", "TEXTMODE/TXTSETUP.OEM"])


if __name__ == "__main__":
    unittest.main()
