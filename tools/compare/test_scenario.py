import argparse
import os
import pathlib
import stat
import tempfile
import unittest
from unittest import mock

import scenario


class SteadyStart(unittest.TestCase):
    def fake_tool(self, d, exit_for=""):
        path = pathlib.Path(d) / "run-tool"
        path.write_text(f'#!/bin/sh\necho "$@" >> "{d}/calls"\n[ "$2" = "{exit_for}" ] && exit 1\nexit 0\n')
        path.chmod(path.stat().st_mode | stat.S_IEXEC)
        return str(path)

    def test_attaches_the_script_then_continues(self):
        with tempfile.TemporaryDirectory() as d:
            run_dir = pathlib.Path(d) / "run"
            run_dir.mkdir()
            self.assertEqual(scenario.steady_start(self.fake_tool(d), "r1", run_dir), "")
            self.assertEqual((pathlib.Path(d) / "calls").read_text().splitlines(),
                             ["qemu-gdb r1 -ex source /run-output/steady.gdb", "qmp r1 cont"])
            script = (run_dir / "steady.gdb").read_text()
            self.assertIn("break rr_kick_next_cpu if", script)
            self.assertIn('"call_rcu"', script)

    def test_a_failed_attach_does_not_continue(self):
        with tempfile.TemporaryDirectory() as d:
            run_dir = pathlib.Path(d) / "run"
            run_dir.mkdir()
            self.assertIn("qemu-gdb failed", scenario.steady_start(self.fake_tool(d, "r1"), "r1", run_dir))
            self.assertNotIn("qmp", (pathlib.Path(d) / "calls").read_text())


class LinkMapMeta(unittest.TestCase):
    def test_the_map_of_a_free_linked_image_is_named_by_its_hash_in_meta(self):
        with tempfile.TemporaryDirectory() as d:
            m = pathlib.Path(d) / "map.txt"
            m.write_text("fn_00100 0x400 0x80\n")
            self.assertEqual(scenario.link_map_meta(argparse.Namespace(link_map=m)), {"link_map_sha256": scenario.sha256(m)})
            self.assertEqual(scenario.link_map_meta(argparse.Namespace(link_map=None)), {})


class IndyDisk(unittest.TestCase):
    def test_disk_bytes_lead_a_64_mib_disk(self):
        with tempfile.TemporaryDirectory() as d:
            src, dest = pathlib.Path(d) / "vh.img", pathlib.Path(d) / "disk.raw"
            src.write_bytes(b"\x0b\xe5\xa9\x41" + bytes(508))
            scenario.write_disk(dest, src)
            self.assertEqual(dest.stat().st_size, 64 << 20)
            self.assertEqual(dest.read_bytes()[:512], src.read_bytes())

    def test_no_disk_is_empty_and_too_big_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            dest = pathlib.Path(d) / "disk.raw"
            scenario.write_disk(dest, None)
            self.assertEqual(dest.stat().st_size, 64 << 20)
            self.assertEqual(dest.read_bytes()[:512], bytes(512))
            big = pathlib.Path(d) / "big.img"
            big.write_bytes(bytes((64 << 20) + 1))
            with self.assertRaises(SystemExit):
                scenario.write_disk(dest, big)


class RunsRoot(unittest.TestCase):
    def test_an_unset_runs_directory_is_refused_by_name(self):
        with mock.patch.dict(os.environ):
            os.environ.pop("SHOJI_RUNS_DIR", None)
            with self.assertRaises(SystemExit) as e:
                scenario.runs_root()
        self.assertIn("SHOJI_RUNS_DIR", str(e.exception))

    def test_the_named_directory_is_used_as_given(self):
        with mock.patch.dict(os.environ, {"SHOJI_RUNS_DIR": "runs/here"}):
            self.assertEqual(scenario.runs_root(), pathlib.Path("runs/here"))


class EnvPaths(unittest.TestCase):
    def test_the_bench_variables_fill_the_run_tool_and_qemu_options(self):
        with mock.patch.dict(os.environ, {"SHOJI_RUN_TOOL": "o/tool", "QEMU_SRC": "q/src"}):
            self.assertEqual(scenario.env_path("SHOJI_RUN_TOOL"), pathlib.Path("o/tool"))
            self.assertEqual(scenario.env_path("QEMU_SRC"), pathlib.Path("q/src"))

    def test_an_unset_or_empty_variable_is_no_default(self):
        with mock.patch.dict(os.environ, {"SHOJI_RUN_TOOL": ""}):
            os.environ.pop("QEMU_SRC", None)
            self.assertIsNone(scenario.env_path("SHOJI_RUN_TOOL"))
            self.assertIsNone(scenario.env_path("QEMU_SRC"))


if __name__ == "__main__":
    unittest.main()
