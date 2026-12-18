"""The Origin family's answer directories and the stage's tree agree: what the tree reports is what TXTSETUP.SIF maps, and no Microsoft file is replaced.

Run from this directory: python3 -m unittest. The stage (devarc) is a no_std binary that host tests cannot run, so its identifiers are read from the source.
"""
import pathlib
import re
import sys
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(REPO / "tools" / "ntsetup"))
from test_mkoem import CD_PATHS, SYNTH_SIF, mkoem, sifedit  # noqa: E402

TREE = (REPO / "devarc/src/ip27.rs").read_text()
DIRS = sorted(p.parent for p in HERE.glob("setup*/manifest.toml"))
# the display each directory installs, by the identifier its tree node reports ("" for the VGA fixture, which stock vga.sys serves)
DISPLAYS = {
    **{d: ("rad4", "SGI-RAD4", "rad4disp.dll") for d in ("setup-rad4", "setup-rad4-server", "setup-rad4km", "setup-rad4km-server", "setup-rad4km-mp", "setup-rad4km-mp-server")},
    **{d: ("kona", "SGI-KONA", "kona.dll") for d in ("setup-onyx2", "setup-onyx2-server")},
    "setup-impact": ("mgras", "SGI-MGRAS", "mgras.dll"),
}


def drivers(d):
    return {x["name"]: x for x in mkoem.load(d)[1].get("driver", [])}


class Lint(unittest.TestCase):
    def test_every_directory_lints_clean_against_the_cd(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d in DIRS:
            self.assertEqual(mkoem.lint(d, cd), [], d.name)


class Keyboard(unittest.TestCase):
    def test_the_stage_names_the_keyboard_and_pointer_the_driver_tables_map(self):
        for retail in ("PCAT_ENHANCED", "PS2 MOUSE"):
            self.assertNotIn(retail, TREE)
        ids = dict(re.findall(r'const (KEYBOARD_ID|POINTER_ID): &str = "([^"]+)"', TREE))
        for d in DIRS:
            [drv] = [x for x in drivers(d).values() if x["class"] == "keyboard"]
            self.assertEqual((drv["name"], drv["group"], drv["start"], drv["type"]), ("ioc3kbd", "Keyboard Port", 1, 1), d.name)
            self.assertEqual((drv["identifier"], drv["pointer_identifier"]), (ids["KEYBOARD_ID"], ids["POINTER_ID"]), d.name)
        self.assertRegex(TREE, r"KEYBOARD_PERIPHERAL, INPUT, 0, KEYBOARD_ID")
        self.assertRegex(TREE, r"POINTER_PERIPHERAL, INPUT, 0, POINTER_ID")

    def test_no_directory_replaces_the_keyboard_driver_of_microsofts(self):
        for d in DIRS:
            m = mkoem.load(d)[1]
            self.assertNotIn("legacy_standins", m, d.name)
            self.assertFalse([f for f in m["file"] if "I8042PRT" in f["dest"].upper() or "i8042prt" in "".join(f.get("installed", []))], d.name)

    def test_an_inf_moves_the_service_to_keyboard_port(self):
        for d in DIRS:
            self.assertIn("KBDPORT.INF", (d / "cmdlines.txt").read_text().upper(), d.name)
            self.assertIn('Services\\ioc3kbd","Group",0,"Keyboard Port"', (d / "inf/kbdport.inf").read_text(), d.name)
            self.assertIn({"dest": "$OEM$/KBDPORT.INF", "source": "inf/kbdport.inf"}, mkoem.load(d)[1]["file"], d.name)

    def test_the_installed_disk_must_keep_the_stock_service_off_and_have_none_of_its_file(self):
        for d in DIRS:
            t = tomllib.loads((d / "installed.toml").read_text())
            self.assertIn({"name": "i8042prt", "start": 4}, t["service"], d.name)
            self.assertIn({"drive": "D", "path": "/WINNT/system32/drivers/i8042prt.sys"}, t["absent"], d.name)

    def test_the_cds_extended_file_maps_the_identifiers_and_loads_the_driver(self):
        for d in DIRS:
            text = sifedit.extended(SYNTH_SIF.encode("latin-1"), mkoem.load(d)[1]["driver"]).decode("latin-1")
            for line in ("ioc3kbd = SGI-IOC3-KEYB", 'ioc3ptr = "SGI-IOC3M"', "ioc3kbd = ioc3kbd.sys,4"):
                self.assertIn(line, text.splitlines(), d.name)


class Serial(unittest.TestCase):
    def test_every_directory_installs_ioc3ser_from_cmdlines(self):
        for d in DIRS:
            files = {f["dest"]: f for f in mkoem.load(d)[1]["file"]}
            self.assertEqual(files["$OEM$/IOC3SER/OEMSETUP.INF"]["source"], "drv:ioc3ser/oemsetup.inf", d.name)
            self.assertEqual(files["$OEM$/IOC3SER/IOC3SER.SYS"]["source"], "build:ioc3ser.sys", d.name)
            self.assertEqual(files["$OEM$/IOC3SER/IOC3SER.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3ser.sys"], d.name)
            self.assertIn("IOC3SER\\OEMSETUP.INF", (d / "cmdlines.txt").read_text().upper(), d.name)

    def test_no_directory_replaces_the_stock_serial_driver(self):
        for d in DIRS:
            m = mkoem.load(d)[1]
            self.assertFalse([f for f in m["file"] if f["dest"].upper().endswith("SERIAL.SYS") and "IOC3" not in f["dest"].upper()], d.name)


class Display(unittest.TestCase):
    def test_the_stage_names_one_node_for_each_board_and_no_stand_in(self):
        self.assertNotIn("G364", TREE)
        self.assertNotIn("stand_in", TREE)
        for ident in ("kona::display::IDENTIFIER", "mgras::display::IDENTIFIER", "rad4::display::IDENTIFIER"):
            self.assertEqual(len(re.findall(rf"t\.add_display\([^;]*{re.escape(ident)}", TREE)), 1, ident)

    def test_the_driver_tables_map_the_identifiers_the_boards_crates_report(self):
        for name, (svc, ident, dll) in DISPLAYS.items():
            d = HERE / name
            drv = drivers(d)[svc]
            crate = svc
            src = (REPO / f"crates/{crate}/src/display.rs").read_text()
            self.assertEqual(re.search(r'IDENTIFIER: &str = "([^"]+)"', src).group(1), ident)
            self.assertEqual((drv["class"], drv["identifier"], drv["sys"], drv["dll"]), ("display", ident, f"build:{svc}.sys", f"build:{dll}"), name)

    def test_the_identifier_maps_to_our_driver_and_no_retail_pattern_matches_it(self):
        for name, (svc, _, dll) in DISPLAYS.items():
            drv = drivers(HERE / name)[svc]
            add = sifedit.driver_lines([drv])
            self.assertEqual(add["Map.Display"], [f"{svc} = *{drv['identifier']}"], name)
            self.assertEqual(add["Display.Load"], [f"{svc} = {svc}.sys"], name)
            self.assertEqual(add["files." + svc], [f"{svc}.sys,4", f"{dll},2"], name)
            self.assertEqual(sifedit.retail_collisions(SYNTH_SIF, [drv]), [], name)

    def test_no_directory_lays_a_display_stand_in_over_the_cd(self):
        for d in DIRS:
            m = mkoem.load(d)[1]
            self.assertNotIn("MIPS/JAZZG364.SYS", m.get("legacy_standins", []), d.name)
            self.assertNotIn("MIPS/JAZZG364.SYS", [f["dest"] for f in m.get("file", [])], d.name)

    def test_the_rad4_draws_through_its_own_display_dll_not_the_cds_framebuf(self):
        oem = (HERE / "setup-rad4/txtsetup.oem").read_text()
        self.assertIn("dll = d1, rad4disp.dll", oem)
        self.assertIn('InstalledDisplayDrivers, REG_MULTI_SZ, "rad4disp"', oem)
        self.assertNotIn("framebuf", oem)
        files = {f["dest"]: f for f in mkoem.load(HERE / "setup-rad4")[1]["file"]}
        self.assertEqual(files["$OEM$/TEXTMODE/RAD4DISP.DLL"]["source"], "build:rad4disp.dll")


class Variants(unittest.TestCase):
    def test_a_server_set_asks_for_server_and_a_workstation_set_does_not(self):
        for d in DIRS:
            server = "AdvServerType = SERVERNT" in (d / "winnt.sif").read_text()
            self.assertEqual(server, d.name.endswith("-server"), d.name)
            self.assertEqual('expect = "ServerNT"' in (d / "installed.toml").read_text(), server, d.name)

    def test_a_two_node_set_names_the_multiprocessor_computer_and_a_one_node_set_does_not(self):
        for d in DIRS:
            sif = (d / "winnt.sif").read_text()
            self.assertEqual("Multiprocessor" in sif, "-mp" in d.name, d.name)

    def test_each_display_set_installs_a_service_that_starts_at_system_start(self):
        for name, (svc, _, _) in DISPLAYS.items():
            t = tomllib.loads((HERE / name / "installed.toml").read_text())
            self.assertIn({"name": svc, "start": 1, "type": 1}, t["service"], name)

    def test_each_display_set_runs_the_board_at_1280_x_1024_x_32(self):
        for name in DISPLAYS:
            sif = (HERE / name / "winnt.sif").read_text()
            self.assertRegex(sif, r"BitsPerPel = 32\s+XResolution = 1280\s+YResolution = 1024", name)

    def test_the_origin_2000_sets_are_not_named_for_the_origin_200(self):
        for d in DIRS:
            sif = (d / "winnt.sif").read_text()
            if d.name.startswith(("setup-rad4km", "setup-impact", "setup-vga", "setup-mp")) and d.name not in ("setup-vga-mp",):
                self.assertIn("Origin 2000", sif, d.name)

    def test_every_set_has_the_drivers_disk_label(self):
        for d in DIRS:
            self.assertIn('d1 = "SGI Windows NT Drivers", \\origint.tag', (d / "txtsetup.oem").read_text(), d.name)

    def test_an_autologon_names_the_domain_the_answer_file_gives_the_computer(self):
        # a stand-alone computer's accounts live in the domain of its own name, so another DefaultDomainName logs nothing on
        for d in DIRS:
            inf = d / "inf/autologn.inf"
            if inf.exists():
                name = re.search(r"^ComputerName = (\S+)", (d / "winnt.sif").read_text(), re.M).group(1)
                self.assertIn(f'"DefaultDomainName",0,"{name}"', inf.read_text(), d.name)


class Onyx2Server(unittest.TestCase):
    def lines(self, name, file):
        return {l for l in (HERE / name / file).read_text().splitlines() if l and not l.startswith(";")}

    def test_it_installs_what_the_onyx2_workstation_set_installs(self):
        for f in ("manifest.toml", "txtsetup.oem", "cmdlines.txt", "inf/kbdport.inf"):
            self.assertEqual((HERE / "setup-onyx2-server" / f).read_text(), (HERE / "setup-onyx2" / f).read_text(), f)

    def test_its_answer_file_adds_only_the_server_keys(self):
        ws, srv = self.lines("setup-onyx2", "winnt.sif"), self.lines("setup-onyx2-server", "winnt.sif")
        self.assertEqual(ws - srv, {"ComputerName = PROBE"})
        self.assertEqual(srv - ws, {"ComputerName = PROBESRV", "[LicenseFilePrintData]", "AutoMode = PerServer", "AutoUsers = 10", "AdvServerType = SERVERNT"})

    def test_it_checks_a_server_installation_besides_what_the_workstation_set_checks(self):
        ws = tomllib.loads((HERE / "setup-onyx2/installed.toml").read_text())
        srv = tomllib.loads((HERE / "setup-onyx2-server/installed.toml").read_text())
        product = {"hive": "system", "key": "\\ControlSet001\\Control\\ProductOptions", "name": "ProductType", "expect": "ServerNT"}
        self.assertEqual(srv.pop("value"), ws.pop("value") + [product])
        self.assertEqual(srv, ws)


if __name__ == "__main__":
    unittest.main()
