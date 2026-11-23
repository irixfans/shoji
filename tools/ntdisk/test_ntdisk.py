"""Run: python3 -m unittest test_ntdisk (from this directory).

Nothing here starts a container: the guestfish run is replaced by a fake.
"""

from __future__ import annotations

import hashlib
import importlib.machinery
import importlib.util
import io
import json
import pathlib
import sys
import tempfile
import types
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
_loader = importlib.machinery.SourceFileLoader("ntdisk", str(HERE / "ntdisk"))
_spec = importlib.util.spec_from_loader("ntdisk", _loader)
ntdisk = importlib.util.module_from_spec(_spec)
sys.modules["ntdisk"] = ntdisk
_loader.exec_module(ntdisk)

HASH = hashlib.sha256(b"payload").hexdigest()


class ParseTests(unittest.TestCase):
    def test_put_and_reg_spellings(self) -> None:
        put = ntdisk.parse_put("a.dll=2:/winnt/system32/a.dll")
        self.assertEqual(put, ntdisk.Put(
            pathlib.Path("a.dll"), 2, "/winnt/system32/a.dll"))
        reg = ntdisk.parse_reg("2:/winnt/system32/config/software",
                               "\\Microsoft\\Test", "Level=dword:0x10")
        self.assertEqual(reg.key, "Microsoft\\Test")
        self.assertEqual((reg.type, reg.value), ("dword", "0x10"))

    def test_bad_spellings_are_refused(self) -> None:
        for call in (
                lambda: ntdisk.parse_put("a.dll"),
                lambda: ntdisk.parse_put("a.dll=winnt/a"),
                lambda: ntdisk.parse_put("a.dll=0:/a"),
                lambda: ntdisk.parse_reg("2:/h", "K", "N=binary:00"),
                lambda: ntdisk.parse_reg("2:/h", "K", "N=dword:ten")):
            with self.assertRaises(ntdisk.PatchError):
                call()


class ScriptTests(unittest.TestCase):
    def test_one_session_mounts_each_partition_and_patches_hives(self):
        puts = (ntdisk.Put(pathlib.Path("a"), 2, "/winnt/a.dll"),
                ntdisk.Put(pathlib.Path("b"), 1, "/os/b.sys"))
        regs = (ntdisk.parse_reg("2:/winnt/system32/config/system",
                                 "Select", "Current=dword:1"),
                ntdisk.parse_reg("2:/winnt/system32/config/system",
                                 "Select", "Failed=dword:0"))
        script = ntdisk.fish_script(puts, regs, "disk0.qcow2", "qcow2")

        self.assertEqual(script.count("run\n"), 1)
        self.assertIn("add-drive /disk/disk0.qcow2 format:qcow2", script)
        self.assertEqual(script.count("regedit.py set"), 1)
        self.assertEqual(script.count("regedit.py check"), 1)
        self.assertLess(script.index("mount /dev/sda1 /"),
                        script.index("mount /dev/sda2 /"))
        self.assertIn("mkdir-p /winnt\n", script)
        self.assertNotIn("mkdir-p /\n", script)
        self.assertEqual(len(ntdisk.hive_specs(regs)), 1)
        self.assertEqual(len(ntdisk.hive_specs(regs)[0]), 2)

    def test_readback_must_match_the_host_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            host = pathlib.Path(tmp) / "a"
            host.write_bytes(b"payload")
            put = ntdisk.Put(host, 2, "/winnt/a.dll")
            ntdisk.check_puts(f"put /winnt/a.dll\n{HASH}\n", (put,))
            with self.assertRaisesRegex(ntdisk.PatchError, "read back"):
                ntdisk.check_puts(f"put /winnt/a.dll\n{'0' * 64}\n", (put,))
            with self.assertRaisesRegex(ntdisk.PatchError, "read back"):
                ntdisk.check_puts("", (put,))


class RegReadbackTests(unittest.TestCase):
    def test_every_value_must_be_read_back(self) -> None:
        reg = ntdisk.parse_reg("5:/h", "A\\B", "N=sz:v")
        ntdisk.check_regs("reg A\\B N sz v\n", (reg,))
        with self.assertRaisesRegex(ntdisk.PatchError, "read back"):
            ntdisk.check_regs("regedit: A\\B N is 'x'\n", (reg,))


class PatchTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = pathlib.Path(self.temporary.name)
        self.disk = self.root / "state" / "disk0.qcow2"
        self.disk.parent.mkdir()
        self.disk.write_bytes(ntdisk.QCOW2_MAGIC + b"\0" * 8)
        self.base = self.root / "base.qcow2"
        self.base.write_bytes(ntdisk.QCOW2_MAGIC + b"\0" * 8)
        self.host = self.root / "a"
        self.host.write_bytes(b"payload")
        for name, value in (
                ("ensure_image", "shoji-ntdisk:test"),
                ("open_by", [])):
            patcher = mock.patch.object(ntdisk, name, return_value=value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def record(self) -> None:
        (self.disk.parent / "overlays.json").write_text(json.dumps(
            {"disk0.qcow2": {"base": str(self.base)}}))

    def test_refuses_a_disk_nothing_says_is_disposable(self) -> None:
        with self.assertRaisesRegex(ntdisk.PatchError, "neither"):
            ntdisk.patch(self.disk, (ntdisk.Put(self.host, 2, "/a"),), ())

    def test_refuses_a_disk_a_process_has_open(self) -> None:
        self.record()
        with mock.patch.object(ntdisk, "open_by", return_value=[42]), \
                self.assertRaisesRegex(ntdisk.PatchError, "process 42"):
            ntdisk.patch(self.disk, (ntdisk.Put(self.host, 2, "/a"),), ())

    def test_overlay_runs_with_its_base_at_the_recorded_path(self) -> None:
        self.record()
        seen = []

        def run(argv, **_):
            seen.append(argv)
            return types.SimpleNamespace(
                returncode=0, stderr="", stdout=f"put /a\n{HASH}\n")

        out = ntdisk.patch(self.disk, (ntdisk.Put(self.host, 2, "/a"),), (),
                           run=run)

        argv = " ".join(seen[0])
        self.assertIn(f"{self.base}:/run-state/base0:ro", argv)
        self.assertIn(f"{self.disk.parent}:/disk:rw", argv)
        self.assertIn(f"{self.host}:/in/0:ro", argv)
        self.assertIn("took ", out)

    def test_a_marked_disk_needs_no_overlay_record(self) -> None:
        (self.disk.parent / "disk0.qcow2.disposable").write_text("x")
        run = mock.Mock(return_value=types.SimpleNamespace(
            returncode=0, stderr="", stdout=f"put /a\n{HASH}\n"))

        ntdisk.patch(self.disk, (ntdisk.Put(self.host, 2, "/a"),), (), run=run)

        self.assertNotIn("/run-state/base0", " ".join(run.call_args[0][0]))

    def test_guestfish_failure_is_reported(self) -> None:
        self.record()
        run = mock.Mock(return_value=types.SimpleNamespace(
            returncode=1, stderr="", stdout="libguestfs: error: no such file"))
        with self.assertRaisesRegex(ntdisk.PatchError, "no such file"):
            ntdisk.patch(self.disk, (ntdisk.Put(self.host, 2, "/a"),), (),
                         run=run)

    def test_nothing_to_do_is_refused(self) -> None:
        with self.assertRaisesRegex(ntdisk.PatchError, "nothing to do"):
            ntdisk.patch(self.disk, (), ())


class CommandTests(unittest.TestCase):
    def test_list_takes_no_changes(self) -> None:
        err = io.StringIO()
        with mock.patch("sys.stderr", err):
            status = ntdisk.main(["patch", "--list", "disk0.qcow2",
                                  "--reg", "5:/h", "K", "N=sz:v"])
        self.assertEqual(status, 1)
        self.assertIn("--list takes no", err.getvalue())


if __name__ == "__main__":
    unittest.main()
