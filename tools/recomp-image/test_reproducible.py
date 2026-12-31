"""Two full builds from the same inputs give the same bytes. Each takes the whole pipeline, so it runs only with
SHOJI_REPRODUCE set, to a new directory for the two work directories; run it under tools/bootslot/bootslot."""
import os
import pathlib
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).parent


@unittest.skipUnless(os.environ.get("SHOJI_REPRODUCE"), "set SHOJI_REPRODUCE to a scratch directory")
class Reproducible(unittest.TestCase):
    def test_two_builds_are_byte_identical(self):
        root = pathlib.Path(os.environ["SHOJI_REPRODUCE"])
        images = []
        for name in ("first", "second"):
            subprocess.run([sys.executable, HERE / "build-image", "ip24", "--diagnostic", "-w", root / name], check=True)
            images.append((root / name / "ip24-translated.bin").read_bytes())
        self.assertTrue(images[0] == images[1], f"the images in {root} differ")


if __name__ == "__main__":
    unittest.main()
