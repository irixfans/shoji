import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ENV = {**os.environ, "MTOOLS_SKIP_CHECK": "1"}
TOOLS = shutil.which("xorriso") and shutil.which("mcopy")


@unittest.skipUnless(TOOLS, "needs xorriso and mtools")
class CloneName(unittest.TestCase):
    """setclonename edits the computer name in the answer file text Setup keeps on the disk after text mode."""

    def test_name_is_replaced_and_the_rest_kept(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as t:
            disk = pathlib.Path(t) / "disk.raw"
            subprocess.run(["sh", HERE / "mkdisk.sh", disk], check=True)
            vol = f"{disk}@@{12320 * 512}"
            src = pathlib.Path(t) / "winnt.inf"
            src.write_bytes(b'[UserData]\r\nFullName = "Probe"\r\nComputerName = "PROBE"\r\n')
            for args in (["mmd", "::WINNT", "::WINNT/system32"], ["mcopy", src, "::WINNT/system32/$winnt$.inf"]):
                subprocess.run([args[0], "-i", vol, *args[1:]], env=ENV, check=True)
            subprocess.run(["sh", HERE / "setclonename", disk, "CLONEA"], env=ENV, check=True)
            out = subprocess.run(["mtype", "-i", vol, "::WINNT/system32/$winnt$.inf"], env=ENV, capture_output=True, check=True).stdout
            self.assertEqual(out, b'[UserData]\r\nFullName = "Probe"\r\nComputerName = "CLONEA"\r\n')


if __name__ == "__main__":
    unittest.main()
