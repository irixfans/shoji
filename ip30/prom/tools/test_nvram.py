"""Run: python3 -m unittest test_nvram (from this directory). Builds src/nvram.rs as a host test binary and runs it."""
import os
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")


class Nvram(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "nvram-ip30")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, os.path.join(ROOT, "ip30", "prom", "src", "nvram.rs")], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
