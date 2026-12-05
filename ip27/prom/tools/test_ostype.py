"""Run: python3 -m unittest test_ostype (from this directory). Builds each port's src/ostype.rs as a host test binary and runs it,
and checks that the part above the board marker is one text in both ports."""
import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = {port: os.path.join(HERE, "..", "..", "..", port, "prom", "src", "ostype.rs") for port in ("ip27", "ip35")}
MARKER = "// ---- the board"


class OsType(unittest.TestCase):
    def test_host_tests_of_each_port(self):
        for port, path in SRC.items():
            with self.subTest(port=port), tempfile.TemporaryDirectory() as d:
                exe = os.path.join(d, "ostype-test")
                subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, path], check=True)
                subprocess.run([exe, "--quiet"], check=True)

    def test_the_logic_is_one_text_in_both_ports(self):
        # the data piece is named for a function of its own port; that name is the only difference
        anchor = {"ip27": "fn_514c4", "ip35": "fn_05594"}
        head = {}
        for port, path in SRC.items():
            with open(path) as f:
                head[port] = f.read().split(MARKER)[0].replace(anchor[port], "fn_ANCHOR")
        self.assertEqual(head["ip27"], head["ip35"])


if __name__ == "__main__":
    unittest.main()
