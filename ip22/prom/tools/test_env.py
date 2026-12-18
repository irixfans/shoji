"""Run: python3 -m unittest test_env (from this directory). Builds src/env.rs as a host test binary and runs it: the settings table's
checksum and layout revision, and the SCSI host id and `monitor` read from it."""
import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class Env(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "env")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, os.path.join(HERE, "..", "src", "env.rs")], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
