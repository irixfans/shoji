import hashlib
import importlib.machinery
import importlib.util
import pathlib
import contextlib
import io
import os
import tempfile
import tomllib
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent


def load(name):
    loader = importlib.machinery.SourceFileLoader(name, str(HERE / name))
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(mod)
    return mod


checkinstall = load("checkinstall")
HAL = b"hal bytes"
MANIFEST = {
    "csdversion": 0x100,
    "file": [{"drive": "D", "path": "/WINNT/system32/hal.dll", "sha256": hashlib.sha256(HAL).hexdigest()}],
    "service": [{"name": "ioc3kbd", "start": 1, "type": 1, "group": "Keyboard Port"}],
    "value": [{"hive": "software", "key": "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon", "name": "AutoAdminLogon", "expect": "1"}],
    "absent": [{"drive": "D", "path": "/$WIN_NT$.~LS"}],
}


def good():
    files = {("D", "/WINNT/system32/hal.dll"): HAL}
    hives = {("system", "\\ControlSet001\\Services\\ioc3kbd"): {"Start": "dword:00000001", "Type": "dword:00000001", "Group": "Keyboard Port"},
             ("system", "\\ControlSet001\\Control\\Windows"): {"CSDVersion": "dword:00000100"},
             ("software", "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon"): {"AutoAdminLogon": "1"}}
    return files, hives


def run(files, hives, manifest=MANIFEST):
    exists = lambda d, p: (d, p) in files or any(k[0] == d and k[1].startswith(p + "/") for k in files)
    return checkinstall.check(manifest, lambda d, p: files.get((d, p)), exists, lambda h, k: hives.get((h, k), {}))


class Check(unittest.TestCase):
    def failures(self, files, hives):
        return [text for ok, text in run(files, hives) if not ok]

    def test_a_disk_that_matches_passes(self):
        self.assertEqual(self.failures(*good()), [])

    def test_a_changed_file_fails(self):
        files, hives = good()
        files[("D", "/WINNT/system32/hal.dll")] = b"other"
        self.assertEqual(len(self.failures(files, hives)), 1)

    def test_a_missing_file_fails(self):
        files, hives = good()
        del files[("D", "/WINNT/system32/hal.dll")]
        self.assertIn("absent", self.failures(files, hives)[0])

    def test_a_service_start_that_differs_fails(self):
        files, hives = good()
        hives[("system", "\\ControlSet001\\Services\\ioc3kbd")]["Start"] = "dword:00000004"
        self.assertIn("Start", self.failures(files, hives)[0])

    def test_csdversion_that_differs_fails(self):
        files, hives = good()
        hives[("system", "\\ControlSet001\\Control\\Windows")]["CSDVersion"] = "dword:00000000"
        self.assertIn("CSDVersion", self.failures(files, hives)[0])

    def test_a_registry_value_that_differs_fails(self):
        files, hives = good()
        hives[("software", "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon")]["AutoAdminLogon"] = "0"
        self.assertIn("AutoAdminLogon", self.failures(files, hives)[0])

    def test_a_leftover_fails(self):
        files, hives = good()
        files[("D", "/$WIN_NT$.~LS/MIPS/X")] = b"x"
        self.assertIn("$WIN_NT$.~LS", self.failures(files, hives)[0])


class Adapter(unittest.TestCase):
    """NT numbers an adapter's service after the driver (ioc3net1), so the number is not asserted."""
    MANIFEST = {"adapter": [{"service": "ioc3net", "bustype": 5}]}

    def bad(self, services):
        keys = lambda h, k: list(services)
        hive = lambda h, k: {"BusType": services[k.split("\\")[-2]]} if k.split("\\")[-2] in services else {}
        return [t for ok, t in checkinstall.check(self.MANIFEST, None, None, hive, keys) if not ok]

    def test_the_numbered_service_holds_the_bus_type(self):
        self.assertEqual(self.bad({"ioc3net": "", "ioc3net2": "dword:00000005"}), [])

    def test_no_numbered_service_or_another_bus_type_fails(self):
        self.assertEqual(len(self.bad({"ioc3net": "dword:00000005"})), 1)
        self.assertEqual(len(self.bad({"ioc3net1": "dword:00000000"})), 1)


class NotInstalled(unittest.TestCase):
    """A family CD carries the drivers of every machine of the family; the machine's check names those its hardware does not need."""
    built = {"file": [{"dest": "X", "sha256": "ab", "installed": ["D:/WINNT/system32/drivers/ioc4kbd.sys"]}],
             "service": [{"name": "ioc4kbd", "start": 1, "type": 1}], "not_installed": ["IOC4KBD"]}

    def test_a_driver_the_machine_does_not_need_must_be_absent_and_its_service_unconfigured(self):
        manifest = checkinstall.merge([self.built])
        self.assertEqual([t for ok, t in run({}, {}, manifest) if not ok], [])
        bare = {("system", "\\ControlSet001\\Services\\ioc4kbd"): {"Group": "Keyboard Port"}}
        self.assertEqual([t for ok, t in run({}, bare, manifest) if not ok], [])
        files = {("D", "/WINNT/system32/drivers/ioc4kbd.sys"): b"x"}
        hives = {("system", "\\ControlSet001\\Services\\ioc4kbd"): {"Start": "dword:00000001"}}
        self.assertEqual(len([t for ok, t in run(files, hives, manifest) if not ok]), 2)

    def test_a_driver_not_named_must_still_be_installed(self):
        manifest = checkinstall.merge([{**self.built, "not_installed": []}])
        self.assertEqual(len([t for ok, t in run({}, {}, manifest) if not ok]), 3)


class Merge(unittest.TestCase):
    def test_built_files_become_one_assertion_per_installed_path(self):
        built = {"file": [{"dest": "$OEM$/TEXTMODE/HAL.DLL", "sha256": "ab", "installed": ["D:/WINNT/system32/hal.dll", "C:/os/winnt40/hal.dll"]},
                          {"dest": "MIPS/WINNT.SIF", "sha256": "cd"}]}
        got = checkinstall.merge([{"csdversion": 0x100, "absent": [{"drive": "D", "path": "/x"}]}, built])
        self.assertEqual(got["file"], [{"drive": "D", "path": "/WINNT/system32/hal.dll", "sha256": "ab"}, {"drive": "C", "path": "/os/winnt40/hal.dll", "sha256": "ab"}])
        self.assertEqual((got["csdversion"], got["absent"]), (0x100, [{"drive": "D", "path": "/x"}]))

    def test_a_wrong_installed_hash_fails_the_merged_manifest(self):
        built = {"file": [{"dest": "X", "sha256": "00", "installed": ["D:/WINNT/system32/hal.dll"]}]}
        files, hives = good()
        self.assertTrue(any(not ok for ok, _ in run(files, hives, checkinstall.merge([built]))))


SERVER_DIRS = ["ip27/setup-server", "ip27/setup-vga-server", "ip27/setup-mp-server"]
PRODUCT = "\\ControlSet001\\Control\\ProductOptions"


class ServerAnswerDirs(unittest.TestCase):
    """The Origin 200 and 2000 Server installs must be told apart from a Workstation install by the disk they leave."""

    def test_an_o2_server_disk_without_service_pack_1_fails(self):
        manifest = checkinstall.merge([tomllib.loads((HERE / "../../ip32/setup-server/installed.toml").read_text())])
        hives = {("system", "\\ControlSet001\\Control\\Windows"): {"CSDVersion": "dword:00000000"}}
        self.assertEqual(len([t for ok, t in run({}, hives, manifest) if not ok and "CSDVersion" in t]), 1)

    def disk_hives(self, product):
        return {("system", PRODUCT): {"ProductType": product},
                ("system", "\\ControlSet001\\Services\\i8042prt"): {"Start": "dword:00000001", "Type": "dword:00000001"},
                ("system", "\\ControlSet001\\Control\\Windows"): {"CSDVersion": "dword:00000100"}}

    def test_a_server_disk_passes_and_a_workstation_disk_fails(self):
        for d in SERVER_DIRS:
            manifest = checkinstall.merge([tomllib.loads((HERE / "../.." / d / "installed.toml").read_text())])
            bad = lambda product: [t for ok, t in run({}, self.disk_hives(product), manifest) if not ok and "ProductType" in t]
            self.assertEqual(bad("ServerNT"), [], d)
            self.assertEqual(len(bad("WinNT")), 1, d)

    def test_the_answer_file_asks_for_a_server(self):
        for d in SERVER_DIRS + ["ip35/setup-server"]:
            sif = (HERE / "../.." / d / "winnt.sif").read_text()
            self.assertIn("AdvServerType = SERVERNT", sif, d)
            self.assertIn("[LicenseFilePrintData]", sif, d)


class Main(unittest.TestCase):
    def test_a_disk_with_no_hives_fails_the_service_assertion_rather_than_crashing(self):
        class Empty:
            def __init__(self, path):
                pass

            def cat(self, drive, name):
                return None

            def walk(self, drive):
                return []

        pc = load("probecheck")
        with mock.patch.object(pc, "Disk", Empty), mock.patch.object(checkinstall, "probecheck", lambda: pc), tempfile.NamedTemporaryFile("w", suffix=".toml", dir=os.environ.get("TMPDIR")) as m:
            m.write('[[service]]\nname = "ioc3kbd"\nstart = 1\n')
            m.flush()
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = checkinstall.main(["checkinstall", "disk.raw", m.name])
        self.assertEqual(rc, 1)
        self.assertIn("checkinstall: FAIL service ioc3kbd Start", out.getvalue())


class Unrecorded(unittest.TestCase):
    def refused(self, name, provenance=None):
        with tempfile.TemporaryDirectory() as t:
            if provenance is not None:
                pathlib.Path(t, "provenance.toml").write_text(provenance)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = checkinstall.main(["checkinstall", str(pathlib.Path(t, name)), "no-manifest.toml"])
        return rc, out.getvalue()

    def test_a_disk_named_unrecorded_is_refused_before_it_is_read(self):
        rc, out = self.refused("disk.UNRECORDED.raw")
        self.assertEqual((rc, out), (2, "checkinstall: refused: disk.UNRECORDED.raw is marked UNRECORDED\n"))

    def test_a_disk_whose_provenance_says_recorded_false_is_refused(self):
        rc, out = self.refused("disk.raw", "recorded = false\n")
        self.assertEqual(rc, 2)
        self.assertIn("says recorded = false", out)

    def test_a_provenance_that_does_not_parse_refuses_the_disk(self):
        self.assertEqual(self.refused("disk.raw", "recorded = [\n")[0], 2)

    def test_a_recorded_disk_and_a_disk_with_no_provenance_are_not_refused(self):
        for prov in ("recorded = true\n", None):
            with tempfile.TemporaryDirectory() as t:
                if prov:
                    pathlib.Path(t, "provenance.toml").write_text(prov)
                self.assertIsNone(checkinstall.unrecorded(pathlib.Path(t, "disk.raw")))


if __name__ == "__main__":
    unittest.main()
