"""Run: python3 -m unittest test_mcinit (from this directory). Builds src/mcinit.rs as a host test binary and runs it: the sizing and
placement arithmetic, the page's worked example (16 MiB and 32 MiB banks give MEMCFG0 0x23286720) and the whole bring-up against a
simulated MC and DRAM."""
import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class McInit(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "mcinit")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, os.path.join(HERE, "..", "src", "mcinit.rs")], check=True)
            subprocess.run([exe, "--quiet"], check=True)


if __name__ == "__main__":
    unittest.main()
