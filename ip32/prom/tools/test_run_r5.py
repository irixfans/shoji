"""run-r5.sh's launch: the R5000 module is chosen by --cpu, and the run tool refuses EC and EP settings for it.

    python3 ip32/prom/tools/test_run_r5.py"""
import os
import pathlib
import subprocess
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "run" / "run-r5.sh"
FAKE_PYTHON = '#!/bin/sh\necho "$@" >> "$CALLS"\n'


class RunR5(unittest.TestCase):
    def run_script(self, **extra):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "bin").mkdir()
            py = d / "bin" / "python3"
            py.write_text(FAKE_PYTHON)
            py.chmod(0o755)
            env = {"PATH": "%s:%s" % (d / "bin", os.environ["PATH"]), "CALLS": str(d / "calls"),
                   "M5_RUN": str(d / "run"), "M5_BUILD": str(d / "build"), "SHOJI_RUN_TOOL": "run-tool",
                   "M5_QEMU": "qemu", **extra}
            (d / "run").mkdir()
            subprocess.run(["sh", str(SCRIPT), str(d), "fw.bin", "t"], env=env, check=True)
            return (d / "calls").read_text().splitlines()

    def test_the_module_is_selected_with_cpu_and_no_strap_settings(self):
        pack, scenario, diff = self.run_script()
        self.assertIn("--cpu r5000-200mhz-1mb", scenario)
        self.assertNotIn("ec=", scenario)
        self.assertNotIn("ep=", scenario)
        self.assertNotIn("--le", scenario)
        self.assertIn("cap-r5k-stock-d/trace.jsonl", diff)
        self.assertNotIn("--ours-le", diff)

    def test_little_endian_runs_the_module_little_endian_and_decodes_it_so(self):
        _, scenario, diff = self.run_script(LE="1")
        self.assertIn("--le", scenario.split())
        self.assertIn("--ours-le", diff)
        self.assertIn("divergences-le.txt", diff)


if __name__ == "__main__":
    unittest.main()
