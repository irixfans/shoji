"""Scenario files are found by name: a new `scenarios_ip27_*.py` or `scenarios_ip35_*.py` needs no registry line.

    python3 -m unittest test_discover        (the end-to-end test needs unicorn, as the harness does)
"""
import glob
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import discover  # noqa: E402

# Registries and the machines that keep their own list.
OTHERS = {"scenarios", "scenarios_ip35", "scenarios_ip30", "scenarios_io6", "scenarios_ip24", "scenarios_ip22", "scenarios_ip32", "scenarios_ip32fw"}
OTHER_PREFIXES = ("scenarios_ip24_", "scenarios_ip32_", "scenarios_ip32fw_")

COUNT = """
import sys
sys.path.insert(0, %r)
import harness
harness.use_profile(%r)
import %s as s
print(len(s.ALL), "zz.discovered" in [x.name for x in s.ALL])
"""
NEW_FILE = """from harness import Scenario
from %s import ALL

ALL.append(Scenario("zz.discovered", 0x800))
"""


class Names(unittest.TestCase):
    def test_each_machine_finds_only_its_files(self):
        with tempfile.TemporaryDirectory() as d:
            for n in ("scenarios_w", "scenarios_bg", "scenarios_nw06", "scenarios_ip27_router_h3", "scenarios_ip35_klconfig_r9",
                      "scenarios_ip35_n", "scenarios", "scenarios_ip35", "scenarios_ip30", "scenarios_ip24_m", "scenarios_io6", "harness"):
                open(os.path.join(d, n + ".py"), "w").close()
            open(os.path.join(d, "scenarios_ip27_notes.txt"), "w").close()
            self.assertEqual(discover.names("ip27", d), ["scenarios_bg", "scenarios_ip27_router_h3", "scenarios_nw06", "scenarios_w"])
            self.assertEqual(discover.names("ip35", d), ["scenarios_ip35_klconfig_r9", "scenarios_ip35_n"])

    def test_no_scenario_file_is_left_unfound(self):
        mine = set(discover.names("ip27")) | set(discover.names("ip35"))
        for f in glob.glob(os.path.join(HERE, "scenarios_*.py")):
            n = os.path.basename(f)[:-3]
            if n not in mine and n not in OTHERS and not n.startswith(OTHER_PREFIXES):
                self.fail("%s is named for neither IP27 nor IP35 scenarios, so no registry would import it" % n)


@unittest.skipUnless(importlib.util.find_spec("unicorn"), "needs unicorn")
class EndToEnd(unittest.TestCase):
    def count(self, d, profile, module):
        out = subprocess.run([sys.executable, "-I", "-c", COUNT % (d, profile, module)], capture_output=True, text=True, check=True).stdout
        n, seen = out.split()
        return int(n), seen == "True"

    def check(self, profile, module, new):
        with tempfile.TemporaryDirectory() as d:
            for f in glob.glob(os.path.join(HERE, "*.py")):
                shutil.copy(f, d)
            before, seen = self.count(d, profile, module)
            self.assertFalse(seen)
            with open(os.path.join(d, new + ".py"), "w") as f:
                f.write(NEW_FILE % module)
            self.assertEqual(self.count(d, profile, module), (before + 1, True))

    def test_new_ip27_file(self):
        self.check("ip27", "scenarios", "scenarios_ip27_zz_new")

    def test_new_ip35_file(self):
        self.check("ip35", "scenarios_ip35", "scenarios_ip35_zz_new")


if __name__ == "__main__":
    unittest.main()
