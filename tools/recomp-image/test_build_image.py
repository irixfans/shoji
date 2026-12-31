import hashlib
import importlib.util
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
from importlib.machinery import SourceFileLoader

HERE = pathlib.Path(__file__).parent
loader = SourceFileLoader("build_image", str(HERE / "build-image"))
tool = importlib.util.module_from_spec(importlib.util.spec_from_loader("build_image", loader))
loader.exec_module(tool)


def run(*args, env=None):
    return subprocess.run([sys.executable, HERE / "build-image", "ip24", *args], env={"PATH": "/usr/bin:/bin", **(env or {})},
                          capture_output=True, text=True)


class Inputs(unittest.TestCase):
    def test_names_the_variable_for_each_missing_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            stock = pathlib.Path(tmp, "stock.bin")
            stock.write_bytes(b"x")
            for args, env, name in [
                ([], {}, "IP24PROM_PAYLOAD"),
                ([str(stock)], {}, "SGI_RETOOLS_DIR"),
                ([str(stock)], {"SGI_RETOOLS_DIR": tmp}, "CHIPS_DIR"),
            ]:
                r = run("-w", f"{tmp}/w", *args, env=env)
                self.assertNotEqual(r.returncode, 0)
                self.assertIn(name, r.stderr)

    def test_refuses_another_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            stock = pathlib.Path(tmp, "stock.bin")
            stock.write_bytes(b"x")
            r = run("-w", f"{tmp}/w", str(stock), env={"SGI_RETOOLS_DIR": tmp, "CHIPS_DIR": tmp})
            self.assertIn(hashlib.sha256(b"x").hexdigest(), r.stderr)

    def test_refuses_a_work_directory_holding_an_earlier_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            pathlib.Path(tmp, "units").mkdir()
            with self.assertRaisesRegex(SystemExit, "not empty"):
                tool.new_work(pathlib.Path(tmp))


class Diagnostic(unittest.TestCase):
    results = {"0x1": {"status": "differs", "cause": "x"}, "0x2": {"status": "pass"}}

    def test_units_keep_their_check_status_without_the_flag(self):
        self.assertEqual(tool.statuses(self.results, False), self.results)
        self.assertEqual(tool.link_args(False), [])

    def test_the_flag_takes_every_unit_as_passing_and_traps_missing_routines(self):
        self.assertEqual({v["status"] for v in tool.statuses(self.results, True).values()}, {"pass"})
        self.assertEqual(tool.link_args(True), ["--trap-missing"])


class Pins(unittest.TestCase):
    def test_both_repositories_are_pinned_to_full_commits(self):
        pins = tool.pins()
        for name in ("sgi-retools", "chips"):
            self.assertRegex(pins[name], re.compile(r"^[0-9a-f]{40}$"))


if __name__ == "__main__":
    unittest.main()
