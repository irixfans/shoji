"""Run: python3 -m unittest test_ostype (from this directory). Builds src/ostype.rs as a host test binary and runs it."""
import os
import subprocess
import tempfile
import unittest

SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "ostype.rs")


class OsType(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "ostype-test")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, SRC], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
