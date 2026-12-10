import contextlib
import functools
import hashlib
import importlib.machinery
import importlib.util
import io
import operator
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


def minimal_hive():
    """An empty registry hive hivex will open: a root key, its security record and one hbin."""
    def cell(body):
        body += b"\0" * (-(len(body) + 4) % 8)
        return struct.pack("<i", -(len(body) + 4)) + body
    sk_at = 0x20 + 0x58
    root = cell(struct.pack("<2sH8s4sI", b"nk", 0x2C, b"", b"", 0xFFFFFFFF)
                + struct.pack("<13I", 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0, 0xFFFFFFFF, sk_at, 0xFFFFFFFF, 0, 0, 0, 0, 0)
                + struct.pack("<HH", 4, 0) + b"ROOT")
    sk = cell(struct.pack("<2sHIIII", b"sk", 0, sk_at, sk_at, 1, 20) + b"\1\0\4\x80" + b"\0" * 16)
    body = b"hbin" + struct.pack("<II", 0, 0x1000) + b"\0" * 20 + root + sk
    body += struct.pack("<i", 0x1000 - len(body)) + b"\0" * (0x1000 - len(body) - 4)
    head = bytearray(0x1000)
    struct.pack_into("<4sIIQIIIIIII", head, 0, b"regf", 1, 1, 0, 1, 3, 0, 1, 0x20, 0x1000, 1)
    struct.pack_into("<I", head, 508, functools.reduce(operator.xor, struct.unpack_from("<127I", head, 0)))
    return bytes(head) + body


def system_hive(path):
    """A SYSTEM hive with the services a Setup-made disk has that matter here: the stand-in display, VgaSave and a keyboard port."""
    import hivex
    pathlib.Path(path).write_bytes(minimal_hive())
    h = hivex.Hivex(path, write=True)
    svcs = h.node_add_child(h.node_add_child(h.root(), "ControlSet001"), "Services")
    for name, start, group in (("Jazzg364", 1, "Video"), ("VgaSave", 1, "Video Save"), ("VgaStart", 1, "Video Init"), ("i8042prt", 1, "Keyboard Port")):
        n = h.node_add_child(svcs, name)
        h.node_set_values(n, [{"key": "Type", "t": 4, "value": struct.pack("<I", 1)}, {"key": "Start", "t": 4, "value": struct.pack("<I", start)},
                              {"key": "Group", "t": 1, "value": (group + "\0").encode("utf-16le")}])
    h.commit(None)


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


try:
    import hivex  # noqa: F401
except ImportError:
    hivex = None


@unittest.skipUnless(hivex, "needs the hivex Python binding (the toolchain image has it)")
class DisplayTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = pathlib.Path(self.tmp.name)
        self.disk = str(self.dir / "disk.raw")
        self.p1, self.d = make_disk(self.disk, ext=12288)  # D: where checkdisplay looks for it
        for name in ("WINNT", "WINNT/system32", "WINNT/system32/drivers", "WINNT/system32/config"):
            mt("mmd", self.d, "::/" + name)
        system_hive(str(self.dir / "system"))
        put(self.d, "WINNT/system32/config/system", (self.dir / "system").read_bytes())
        mt("mattrib", self.d, "+a", "+r", "::/WINNT/system32/config/system")
        put(self.d, "WINNT/system32/drivers/jazzg364.sys", b"stand-in")
        self.sys = self.write("rad4.sys", b"rad4 sys " * 50)
        self.dll = self.write("rad4.dll", b"rad4 dll " * 50)

    def write(self, name, data):
        p = self.dir / name
        p.write_bytes(data)
        return str(p)

    def run_refresh(self, *extra):
        out = io.StringIO()
        with mock.patch.object(sys, "argv", ["devrefresh", self.disk, "--display", f"rad4={self.sys},{self.dll}", *extra]), contextlib.redirect_stdout(out):
            devrefresh.main()
        return out.getvalue()

    def hive(self):
        p = self.dir / "after"
        p.write_bytes(get(self.d, "WINNT/system32/config/system"))
        return p

    def checkdisplay(self):
        return subprocess.run([str(HERE / "checkdisplay"), self.disk, "rad4"], env=ENV, capture_output=True, text=True)

    def test_the_service_replaces_the_stand_in_and_checkdisplay_accepts_it(self):
        self.assertEqual(self.checkdisplay().returncode, 1)
        out = self.run_refresh()
        self.assertEqual(get(self.d, "WINNT/system32/drivers/rad4.sys"), b"rad4 sys " * 50)
        self.assertEqual(get(self.d, "WINNT/system32/rad4.dll"), b"rad4 dll " * 50)
        self.assertEqual(out.count("devrefresh:"), 3)
        r = self.checkdisplay()
        self.assertEqual((r.returncode, r.stdout), (0, "checkdisplay: rad4.sys and rad4.dll installed and in use\n"), r.stderr)

    def test_only_the_display_changes_in_the_hive(self):
        before = self.hive()
        self.run_refresh()
        self.assertEqual(dump(before, "i8042prt"), dump(self.hive(), "i8042prt"))
        # the stock VGA services load vga.sys, which probes ports no card here decodes, so they go with the stand-in
        for svc in ("Jazzg364", "VgaSave", "VgaStart"):
            old, new = dump(before, svc), dump(self.hive(), svc)
            self.assertEqual(new.pop("Start"), (4, struct.pack("<I", 4)), svc)
            del old["Start"]
            self.assertEqual(old, new)
        self.assertEqual(dump(self.hive(), "rad4")["Group"], (1, "Video\0".encode("utf-16le")))
        self.assertEqual(dump(self.hive(), "rad4\\Device0")["VgaCompatible"], (4, bytes(4)))

    def test_the_hive_has_no_subkey_list_nt4_cannot_read(self):
        # hivex writes a new key's children as an "lh" list, which NT 4 does not know: osloader rejects the hive and boots SYSTEM.ALT instead
        self.run_refresh()
        data = get(self.d, "WINNT/system32/config/system")
        self.assertEqual(cells(data, b"lh"), 0)
        self.assertGreater(cells(data, b"lf"), 0)
        self.assertEqual(dump(self.hive(), "rad4\\Device0")["VgaCompatible"], (4, bytes(4)))

    def test_a_service_with_no_values_does_not_stop_the_swap(self):
        # a Server hive has service keys with no Group or Start, for which hivex's value lookup raises instead of returning nothing
        h = hivex.Hivex(str(self.dir / "system"), write=True)
        h.node_add_child(h.node_get_child(h.node_get_child(h.root(), "ControlSet001"), "Services"), "Bare")
        h.commit(None)
        del h
        mt("mattrib", self.d, "-r", "::/WINNT/system32/config/system")
        mt("mcopy", self.d, "-o", str(self.dir / "system"), "::/WINNT/system32/config/system")
        self.run_refresh()
        self.assertEqual(self.checkdisplay().returncode, 0)

    def test_a_second_run_leaves_the_disk_as_it_is(self):
        self.run_refresh()
        hive = get(self.d, "WINNT/system32/config/system")
        out = self.run_refresh()
        self.assertIn("already runs rad4", out)
        self.assertEqual(get(self.d, "WINNT/system32/config/system"), hive)
        self.assertEqual(self.checkdisplay().returncode, 0)

    def test_a_mode_gives_the_display_its_default_settings_and_without_one_there_are_none(self):
        self.run_refresh()
        self.assertFalse([k for k in dump(self.hive(), "rad4\\Device0") if k.startswith("DefaultSettings")])
        self.run_refresh("--mode", "800x600x16@60")
        dev = dump(self.hive(), "rad4\\Device0")
        got = {k: struct.unpack("<I", dev[f"DefaultSettings.{k}"][1])[0] for k in ("XResolution", "YResolution", "BitsPerPel", "VRefresh")}
        self.assertEqual(got, {"XResolution": 800, "YResolution": 600, "BitsPerPel": 16, "VRefresh": 60})
        self.assertEqual(self.checkdisplay().returncode, 0)

    def test_a_malformed_mode_is_an_error(self):
        with self.assertRaisesRegex(SystemExit, "WxHxBITS@HZ"):
            self.run_refresh("--mode", "800x600")

    def test_a_hive_attribute_set_survives(self):
        self.run_refresh()
        self.assertEqual(devrefresh.attrs(self.d, "WINNT/system32/config/system") & {"R"}, {"R"})

    def test_a_disk_with_no_hive_is_an_error(self):
        mt("mattrib", self.d, "-r", "::/WINNT/system32/config/system")
        mt("mdel", self.d, "::/WINNT/system32/config/system")
        with self.assertRaisesRegex(SystemExit, "config/system is not on the disk"):
            self.run_refresh()

    def test_a_display_with_a_comma_and_no_dll_is_an_error(self):
        with mock.patch.object(sys, "argv", ["devrefresh", self.disk, "--display", f"rad4={self.sys},"]):
            with self.assertRaisesRegex(SystemExit, "NAME=SYS"):
                devrefresh.main()

    def run_stock(self, *extra):
        out = io.StringIO()
        with mock.patch.object(sys, "argv", ["devrefresh", self.disk, "--display", f"rad4={self.sys}", *extra]), contextlib.redirect_stdout(out):
            devrefresh.main()
        return out.getvalue()

    def test_a_display_with_no_dll_runs_under_the_cds_framebuf_dll(self):
        put(self.d, "WINNT/system32/framebuf.dll", b"microsoft")
        out = self.run_stock()
        self.assertEqual(get(self.d, "WINNT/system32/drivers/rad4.sys"), b"rad4 sys " * 50)
        self.assertEqual(out.count("devrefresh:"), 2)
        self.assertEqual(get(self.d, "WINNT/system32/framebuf.dll"), b"microsoft")
        with self.assertRaises(subprocess.CalledProcessError):
            mt("mdir", self.d, "-b", "::/WINNT/system32/rad4.dll")
        self.assertEqual(dump(self.hive(), "rad4\\Device0")["InstalledDisplayDrivers"], (7, "framebuf\0\0".encode("utf-16le")))
        r = subprocess.run([str(HERE / "checkdisplay"), self.disk, "rad4", "framebuf"], env=ENV, capture_output=True, text=True)
        self.assertEqual((r.returncode, r.stdout), (0, "checkdisplay: rad4.sys and framebuf.dll installed and in use\n"), r.stderr)
        self.assertIn("already runs rad4", self.run_stock())

    def test_a_display_with_no_dll_needs_framebuf_dll_on_the_disk(self):
        with self.assertRaisesRegex(SystemExit, "framebuf.dll, which is not in D:WINNT/system32"):
            self.run_stock()


def cells(data, sig):
    """How many allocated cells of the hive image start with the two-byte record signature SIG."""
    n, off, end = 0, 0, struct.unpack_from("<I", data, 0x28)[0]
    while off < end:
        size, c = struct.unpack_from("<I", data, 0x1000 + off + 8)[0], 0x1020 + off
        while c < 0x1000 + off + size:
            cell = struct.unpack_from("<i", data, c)[0]
            n += cell < 0 and data[c + 4:c + 6] == sig
            c += abs(cell)
        off += size
    return n


def dump(path, svc):
    """The values of ControlSet001\\Services\\SVC as {name: (type, data)}."""
    h = hivex.Hivex(str(path))
    node = devrefresh.find(h, h.root(), "ControlSet001\\Services\\" + svc)
    return {h.value_key(v): h.value_value(v) for v in h.node_values(node)}


if __name__ == "__main__":
    unittest.main()
