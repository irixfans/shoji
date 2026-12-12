"""Run: python3 -m unittest test_newport (from this directory). Builds src/newport.rs as a host test binary and runs it: which timing
list and entry a board revision, a Bt445 revision and a monitor ID choose, the refusal of flat panels, and how a record is read from the
user's PROM image (a synthetic one here)."""
import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class Newport(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "newport")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, os.path.join(HERE, "..", "src", "newport.rs")], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
