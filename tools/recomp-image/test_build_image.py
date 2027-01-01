import hashlib
import importlib.util
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from importlib.machinery import SourceFileLoader

HERE = pathlib.Path(__file__).parent
loader = SourceFileLoader("build_image", str(HERE / "build-image"))
tool = importlib.util.module_from_spec(importlib.util.spec_from_loader("build_image", loader))
loader.exec_module(tool)


def run(image, *args, env=None):
    return subprocess.run([sys.executable, HERE / "build-image", image, *args], env={"PATH": "/usr/bin:/bin", **(env or {})},
                          capture_output=True, text=True)


class Inputs(unittest.TestCase):
    def test_names_the_variable_for_each_missing_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            stock = pathlib.Path(tmp, "stock.bin")
            stock.write_bytes(b"x")
            both = {"SGI_RETOOLS_DIR": tmp, "CHIPS_DIR": tmp}
            for image, args, env, name in [
                ("ip24", [], {}, "IP24PROM_PAYLOAD"),
                ("ip32", [], {}, "IP32PROM_IMAGE"),
                ("ip30", [], {}, "IP30PROM_PAYLOAD"),
                ("ip35", [], {}, "IP35PROM_IMAGE"),
                ("ip32", [str(stock)], {}, "SGI_RETOOLS_DIR"),
                ("ip32", [str(stock)], {"SGI_RETOOLS_DIR": tmp}, "CHIPS_DIR"),
                ("ip32", [str(stock)], both, "CRIME_DIR"),
            ]:
                r = run(image, "-w", f"{tmp}/w", *args, env=env)
                self.assertNotEqual(r.returncode, 0)
                self.assertIn(name, r.stderr)

    def test_refuses_another_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            stock = pathlib.Path(tmp, "stock.bin")
            stock.write_bytes(b"x")
            env = {"SGI_RETOOLS_DIR": tmp, "CHIPS_DIR": tmp, "CRIME_DIR": tmp}
            for image in ("ip24", "ip32", "ip30", "ip35"):
                r = run(image, "-w", f"{tmp}/w", str(stock), env=env)
                self.assertIn(hashlib.sha256(b"x").hexdigest(), r.stderr)

    def test_the_origin_images_are_built_from_their_own_variables(self):
        with tempfile.TemporaryDirectory() as tmp:
            for image, name in (("ip27", "IP27PROM_IMAGE"), ("io6", "IO6_PROM")):
                r = run(image, "-w", f"{tmp}/w")
                self.assertIn(name, r.stderr)

    def test_refuses_an_image_whose_repositories_are_not_pinned(self):
        with tempfile.TemporaryDirectory() as tmp:
            stock = pathlib.Path(tmp, "stock.bin")
            stock.write_bytes(b"x")
            env = {"SGI_RETOOLS_DIR": tmp, "CHIPS_DIR": tmp}
            argv = ["build-image", "ip30", "-w", f"{tmp}/w", str(stock)]
            pinned = {"stock-sha256": hashlib.sha256(b"x").hexdigest()}
            with unittest.mock.patch.object(tool, "pins", return_value=pinned), unittest.mock.patch.object(sys, "argv", argv):
                with unittest.mock.patch.dict(os.environ, env), self.assertRaisesRegex(SystemExit, "no sgi-retools commit is pinned"):
                    tool.main()

    def test_builds_either_image_big_endian(self):
        with tempfile.TemporaryDirectory() as tmp:
            for image, name in (("ip24", "IP24PROM_PAYLOAD"), ("ip32", "IP32PROM_IMAGE")):
                r = run(image, "--big-endian", "-w", f"{tmp}/w")
                self.assertIn(name, r.stderr)

    def test_refuses_a_work_directory_holding_an_earlier_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            pathlib.Path(tmp, "units").mkdir()
            with self.assertRaisesRegex(SystemExit, "not empty"):
                tool.new_work(pathlib.Path(tmp))


class Calls(unittest.TestCase):
    def test_joins_every_recording_in_name_order_and_names_each(self):
        with tempfile.TemporaryDirectory() as tmp:
            given = pathlib.Path(tmp, "given")
            given.mkdir()
            (given / "b.jsonl").write_text('{"b":1}\n')
            (given / "a.jsonl").write_text('{"a":1}')
            (given / "notes.txt").write_text("not a recording")
            used = tool.recorded_calls(given, pathlib.Path(tmp, "calls.jsonl"))
            self.assertEqual(pathlib.Path(tmp, "calls.jsonl").read_text(), '{"a":1}\n{"b":1}\n')
            self.assertEqual(used, [(hashlib.sha256(b'{"a":1}').hexdigest(), given / "a.jsonl"),
                                    (hashlib.sha256(b'{"b":1}\n').hexdigest(), given / "b.jsonl")])

    def test_refuses_a_directory_without_recordings(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(SystemExit, "no \\*.jsonl"):
                tool.recorded_calls(pathlib.Path(tmp), pathlib.Path(tmp, "calls"))


class Diagnostic(unittest.TestCase):
    results = {"0x1": {"status": "differs", "cause": "x"}, "0x2": {"status": "pass"}}

    def test_units_keep_their_check_status_without_the_flag(self):
        self.assertEqual(tool.statuses(self.results, False), self.results)
        self.assertEqual(tool.link_args(False), [])

    def test_the_flag_takes_every_unit_as_passing_and_traps_missing_routines(self):
        self.assertEqual({v["status"] for v in tool.statuses(self.results, True).values()}, {"pass"})
        self.assertEqual(tool.link_args(True), ["--trap-missing"])


class Output(unittest.TestCase):
    def test_an_origin_image_is_named_as_big_endian_without_the_flag(self):
        self.assertEqual(tool.output_name("ip27", False), "ip27-translated-be.bin")
        self.assertEqual(tool.output_name("io6", True), "io6-translated-be.bin")
        self.assertEqual(tool.output_name("ip24", False), "ip24-translated.bin")

    def test_the_origin_300_image_is_big_endian_only(self):
        self.assertEqual(tool.output_name("ip32", True), "ip32-translated-be.bin")
        self.assertEqual(tool.output_name("ip35", False), "ip35-translated-be.bin")

    def test_lists_the_traps_of_both_programs(self):
        with tempfile.TemporaryDirectory() as tmp:
            link = pathlib.Path(tmp)
            (link / "traps.tsv").write_text("0\t0x1\ta\n")
            self.assertEqual(tool.traps(link), "0\t0x1\ta\n")
            (link / "second").mkdir()
            (link / "second/traps.tsv").write_text("0\t0x2\tb\n")
            self.assertEqual(tool.traps(link), "0\t0x1\ta\nsecond program:\n0\t0x2\tb\n")


class Pins(unittest.TestCase):
    def test_every_repository_is_pinned_to_a_full_commit(self):
        for image, repositories in (("ip24", ("sgi-retools", "chips")), ("ip32", ("sgi-retools", "chips", "crime")),
                                    ("ip27", ("sgi-retools", "chips")), ("io6", ("sgi-retools", "chips")),
                                    ("ip30", ("sgi-retools", "chips")), ("ip35", ("sgi-retools", "chips"))):
            pins = tool.pins(image)
            for name in repositories:
                self.assertRegex(pins[name], re.compile(r"^[0-9a-f]{40}$"))
            self.assertRegex(pins["stock-sha256"], re.compile(r"^[0-9a-f]{64}$"))


if __name__ == "__main__":
    unittest.main()
