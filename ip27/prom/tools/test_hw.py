"""Run: python3 -m unittest test_hw (from this directory). Builds src/hw.rs as a host test binary and runs it."""
import os
import subprocess
import tempfile
import unittest

HW = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "hw.rs")


class ByteOrderHelpers(unittest.TestCase):
    def test_host_tests_of_every_access_class(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "hw-test")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, HW], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
