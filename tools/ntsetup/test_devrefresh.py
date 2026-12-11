import contextlib
import hashlib
import importlib.machinery
import importlib.util
import io
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("devrefresh", str(HERE / "devrefresh"))
devrefresh = importlib.util.module_from_spec(importlib.util.spec_from_loader("devrefresh", loader))
loader.exec_module(devrefresh)
ENV = {**os.environ, "MTOOLS_SKIP_CHECK": "1"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def entry(typ, start, size):
    return struct.pack("<B3sB3sII", 0, b"\0\0\0", typ, b"\0\0\0", start, size)


def mt(cmd, vol, *args, data=None):
    subprocess.run([cmd, "-i", vol, *args], env=ENV, input=data, check=True, capture_output=True)


def make_disk(path, ext=4096):
    """A disk laid out as mkdisk.sh does, small: partition 1 at sector 32, an extended partition at EXT whose first logical drive (D:) is 32 sectors on."""
    mbr = bytearray(512)
    mbr[446:462] = entry(6, 32, 4064)
    mbr[462:478] = entry(5, ext, 8224)
    mbr[510:] = b"\x55\xaa"
    ebr = bytearray(512)
    ebr[446:462] = entry(6, 32, 8192)
    ebr[510:] = b"\x55\xaa"
    with open(path, "wb") as f:
        f.truncate((ext + 8224) * 512)
        f.write(mbr)
        f.seek(ext * 512)
        f.write(ebr)
    p1, d = f"{path}@@{32 * 512}", f"{path}@@{(ext + 32) * 512}"
    mt("mformat", p1, "-T", "4064", "-h", "4", "-s", "32", "-H", "32", "-v", "SYSTEM", "::")
    mt("mformat", d, "-T", "8192", "-h", "4", "-s", "32", "-H", str(ext + 32), "-v", "NT", "::")
    return p1, d


def put(vol, path, data):
    mt("mcopy", vol, "-", "::/" + path, data=data)


def get(vol, path):
    return subprocess.run(["mcopy", "-n", "-i", vol, "::/" + path, "-"], env=ENV, check=True, capture_output=True).stdout


class RefreshTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = pathlib.Path(self.tmp.name)
        self.disk = str(self.dir / "disk.raw")
        self.p1, self.d = make_disk(self.disk)
        for vol, dirs in ((self.p1, ("os", "os/winnt40")), (self.d, ("WINNT", "WINNT/system32", "WINNT/system32/drivers"))):
            for name in dirs:
                mt("mmd", vol, "::/" + name)
        put(self.p1, "os/winnt40/hal.dll", b"old hal p1")
        mt("mattrib", self.p1, "+s", "+h", "+r", "::/os/winnt40/hal.dll")
        put(self.d, "WINNT/system32/drivers/wd33c93.sys", b"old scsi")
        put(self.d, "WINNT/system32/newport.dll", b"old dll")
        put(self.d, "WINNT/system32/drivers/other.sys", b"untouched")
        self.hal = self.write("hal.dll", b"new hal " * 400)

    def write(self, name, data):
        p = self.dir / name
        p.write_bytes(data)
        return str(p)

    def run_refresh(self, *args):
        out = io.StringIO()
        with mock.patch.object(sys, "argv", ["devrefresh", self.disk, *args]), contextlib.redirect_stdout(out):
            devrefresh.main()
        return out.getvalue()

    def test_no_option_edits_the_registry(self):
        for opt in ("--display", "--mode"):
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                self.run_refresh(opt, "x=y")
        self.assertNotIn("hivex", (HERE / "devrefresh").read_text())

    def test_partitions_come_from_the_tables(self):
        self.assertEqual(devrefresh.partitions(self.disk), (32 * 512, 4128 * 512))

    def test_hal_and_named_files_are_replaced_and_read_back(self):
        scsi = self.write("wd33c93.sys", b"new scsi")
        dll = self.write("newport.dll", b"new dll")
        out = self.run_refresh("--hal", self.hal, "--file", f"wd33c93.sys={scsi}", "--file", f"newport.dll={dll}")
        self.assertEqual(get(self.p1, "os/winnt40/hal.dll"), b"new hal " * 400)
        self.assertEqual(get(self.d, "WINNT/system32/drivers/wd33c93.sys"), b"new scsi")
        self.assertEqual(get(self.d, "WINNT/system32/newport.dll"), b"new dll")
        self.assertEqual(get(self.d, "WINNT/system32/drivers/other.sys"), b"untouched")
        self.assertIn(f"D:WINNT/system32/drivers/wd33c93.sys {sha(b'new scsi')[:16]}", out)
        self.assertEqual(out.count("devrefresh:"), 3)
        self.assertIsNone(devrefresh.attrs(self.d, "WINNT/system32/hal.dll"))

    def test_an_o2_shaped_list_replaces_the_keyboard_driver_under_its_installed_name(self):
        put(self.d, "WINNT/system32/drivers/crime.sys", b"old crime.sys")
        put(self.d, "WINNT/system32/drivers/i8042prt.sys", b"old kbd")
        put(self.d, "WINNT/system32/crime.dll", b"old crime.dll")
        files = {"crime.sys": b"new crime.sys", "crime.dll": b"new crime.dll", "i8042prt.sys": b"new kbd"}
        args = [a for n, b in files.items() for a in ("--file", f"{n}={self.write('src-' + n, b)}")]
        out = self.run_refresh("--hal", self.hal, *args)
        self.assertEqual(get(self.d, "WINNT/system32/drivers/crime.sys"), b"new crime.sys")
        self.assertEqual(get(self.d, "WINNT/system32/drivers/i8042prt.sys"), b"new kbd")
        self.assertEqual(get(self.d, "WINNT/system32/crime.dll"), b"new crime.dll")
        self.assertEqual(out.count("devrefresh:"), 4)
        with self.assertRaisesRegex(SystemExit, "macekbd.sys is not installed"):
            self.run_refresh("--hal", self.hal, "--file", f"macekbd.sys={self.write('macekbd.sys', b'x')}")

    def test_a_hidden_system_read_only_hal_keeps_its_attributes(self):
        self.run_refresh("--hal", self.hal)
        self.assertEqual(devrefresh.attrs(self.p1, "os/winnt40/hal.dll") & {"S", "H", "R"}, {"S", "H", "R"})
        self.assertEqual(devrefresh.attrs(self.d, "WINNT/system32/newport.dll") & {"S", "H", "R"}, set())

    def test_a_hal_on_d_is_replaced_too(self):
        put(self.d, "WINNT/system32/hal.dll", b"old hal d")
        out = self.run_refresh("--hal", self.hal)
        self.assertEqual(get(self.d, "WINNT/system32/hal.dll"), b"new hal " * 400)
        self.assertEqual(out.count("devrefresh:"), 2)

    def test_a_file_setup_did_not_install_is_an_error(self):
        sys_file = self.write("missing.sys", b"x")
        with self.assertRaisesRegex(SystemExit, "missing.sys is not installed"):
            self.run_refresh("--hal", self.hal, "--file", f"missing.sys={sys_file}")

    def test_a_disk_with_no_hal_is_an_error(self):
        mt("mattrib", self.p1, "-s", "-h", "-r", "::/os/winnt40/hal.dll")
        mt("mdel", self.p1, "::/os/winnt40/hal.dll")
        put(self.d, "WINNT/system32/hal.dll", b"old hal d")
        with self.assertRaisesRegex(SystemExit, "os/winnt40/hal.dll is not on the disk"):
            self.run_refresh("--hal", self.hal)
        self.assertEqual(get(self.d, "WINNT/system32/hal.dll"), b"old hal d")

    def test_attributes_that_cannot_be_restored_are_an_error(self):
        real = devrefresh.mtool

        def fake(cmd, vol, *args, **kw):
            if cmd == "mattrib" and args[0].startswith("+"):
                return mock.Mock(returncode=1, stderr=b"no")
            return real(cmd, vol, *args, **kw)
        with mock.patch.object(devrefresh, "mtool", fake):
            with self.assertRaisesRegex(SystemExit, "cannot set attributes"):
                self.run_refresh("--hal", self.hal)

    def test_a_write_that_reads_back_differently_is_an_error(self):
        with mock.patch.object(devrefresh, "read", return_value=b"torn"):
            with self.assertRaisesRegex(SystemExit, "reads back as"):
                devrefresh.replace(self.d, "D", "WINNT/system32/newport.dll", self.hal)


class MarkingTest(unittest.TestCase):
    """devrefresh leaves a disk that no check can pass as a recorded result."""
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = pathlib.Path(self.tmp.name)
        self.disk = self.dir / "disk.raw"
        self.p1, self.d = make_disk(str(self.disk))
        for vol, dirs in ((self.p1, ("os", "os/winnt40")), (self.d, ("WINNT", "WINNT/system32", "WINNT/system32/drivers"))):
            for name in dirs:
                mt("mmd", vol, "::/" + name)
        put(self.p1, "os/winnt40/hal.dll", b"old hal")
        self.hal = self.dir / "hal.dll"
        self.hal.write_bytes(b"new hal")

    def run_dev(self, *args):
        with mock.patch.object(sys, "argv", ["devrefresh", str(self.disk), *args]), contextlib.redirect_stdout(io.StringIO()):
            devrefresh.main()

    def prov(self):
        return tomllib.loads((self.dir / "provenance.toml").read_text())

    def test_the_disk_is_renamed_unrecorded_and_the_old_name_leads_to_it(self):
        self.run_dev("--hal", str(self.hal))
        self.assertTrue((self.dir / "disk.UNRECORDED.raw").is_file())
        self.assertTrue(self.disk.is_symlink())
        self.assertEqual(get(self.p1, "os/winnt40/hal.dll"), b"new hal")
        self.assertEqual(self.disk.resolve(), (self.dir / "disk.UNRECORDED.raw").resolve())

    def test_a_disk_with_no_provenance_gets_an_unrecorded_one_that_names_the_edit(self):
        self.run_dev("--hal", str(self.hal))
        prov = self.prov()
        self.assertIs(prov["recorded"], False)
        self.assertEqual(prov["unrecorded_reason"], "devrefresh: hal")
        self.assertEqual([step["edit"] for step in prov["devrefresh"]], ["hal"])

    def test_a_recorded_disks_provenance_keeps_its_key_and_inputs_and_stops_being_recorded(self):
        (self.dir / "provenance.toml").write_text("# cache\nrecorded = true\nkey = \"abc\"\ncheckinstall = \"passed\"\ninputs = '''\nrecorded = x\nrecipe 1\n'''\n")
        self.run_dev("--hal", str(self.hal))
        prov = self.prov()
        self.assertEqual((prov["recorded"], prov["key"], prov["checkinstall"], prov["inputs"]), (False, "abc", "passed", "recorded = x\nrecipe 1\n"))
        self.assertTrue((self.dir / "provenance.toml").read_text().startswith("# cache\n"))

    def test_a_second_run_keeps_the_name_and_adds_a_step(self):
        self.run_dev("--hal", str(self.hal))
        self.run_dev("--hal", str(self.hal))
        self.assertEqual(sorted(p.name for p in self.dir.glob("disk*")), ["disk.UNRECORDED.raw", "disk.raw"])
        self.assertEqual(len(self.prov()["devrefresh"]), 2)

    def test_a_run_that_fails_midway_still_leaves_the_disk_unrecorded(self):
        with self.assertRaisesRegex(SystemExit, "nothere.sys is not installed"):
            self.run_dev("--file", f"nothere.sys={self.hal}")
        self.assertIs(self.prov()["recorded"], False)
        self.assertTrue((self.dir / "disk.UNRECORDED.raw").is_file())

    def test_a_provenance_that_does_not_parse_stops_the_run_before_the_disk_changes(self):
        (self.dir / "provenance.toml").write_text("recorded = [\n")
        with self.assertRaisesRegex(SystemExit, "does not parse"):
            self.run_dev("--hal", str(self.hal))
        self.assertFalse(self.disk.is_symlink())
        self.assertEqual(get(self.p1, "os/winnt40/hal.dll"), b"old hal")

    def test_a_disk_reached_through_a_link_is_marked_where_it_really_is(self):
        real = self.dir / "real"
        real.mkdir()
        (real / "disk.raw").write_bytes(self.disk.read_bytes())
        link = self.dir / "link.img"
        link.symlink_to("real/disk.raw")
        self.disk = link
        self.run_dev("--hal", str(self.hal))
        self.assertTrue((real / "disk.UNRECORDED.raw").is_file())
        self.assertEqual(link.resolve(), (real / "disk.UNRECORDED.raw").resolve())
        self.assertIs(tomllib.loads((real / "provenance.toml").read_text())["recorded"], False)


if __name__ == "__main__":
    unittest.main()
