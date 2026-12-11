"""Run: python3 -m unittest test_handover (from this directory). Builds src/handover.rs as a host test binary and runs it, with the
saved-data record read back by crates/chainload's own reader, and checks that the logic above the board marker is the text the
IP35 port carries (the hand-over's shared logic is one text in every port)."""
import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
CHAINLOAD = os.path.join(ROOT, "crates", "chainload", "src", "lib.rs")
MARKER = "// ---- the board"


def head(port, anchor):
    with open(os.path.join(ROOT, port, "prom", "src", "handover.rs")) as f:
        return f.read().split(MARKER)[0].replace(anchor, "SECTION")


class HandOver(unittest.TestCase):
    def test_host_tests(self):
        with tempfile.TemporaryDirectory() as d:
            rlib = os.path.join(d, "libchainload.rlib")
            subprocess.run(["rustc", "--edition", "2021", "--crate-type", "rlib", "--crate-name", "chainload", "-o", rlib, CHAINLOAD], check=True)
            exe = os.path.join(d, "handover-ip30")
            subprocess.run(["rustc", "--edition", "2024", "--test", "--extern", f"chainload={rlib}", "-o", exe, os.path.join(ROOT, "ip30", "prom", "src", "handover.rs")], check=True)
            subprocess.run([exe, "--quiet"], check=True)

    def test_the_logic_is_the_ip35_ports(self):
        self.assertEqual(head("ip30", ".text.nthdata"), head("ip35", ".text.ovf.fn_05594.nthdata"))


if __name__ == "__main__":
    unittest.main()
