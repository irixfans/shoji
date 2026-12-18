"""The O2's answer directory, its driver tables and the stage's tree agree: what the tree reports is what TXTSETUP.SIF maps.

Run from this directory: python3 -m unittest. The tree and the display crate are Rust that is not host-testable from here (devarc is a
no_std binary), so their identifiers are read from the source.
"""
import importlib.machinery
import importlib.util
import pathlib
import re
import sys
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
NTSETUP = REPO / "tools" / "ntsetup"
sys.path.insert(0, str(NTSETUP))
_loader = importlib.machinery.SourceFileLoader("mkoem", str(NTSETUP / "mkoem"))
mkoem = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkoem", _loader))
_loader.exec_module(mkoem)
from test_sifedit import SIF, sifedit  # noqa: E402

TREE = (REPO / "devarc/src/o2tree.rs").read_text()
MANIFEST = tomllib.loads((HERE / "manifest.toml").read_text())
DRIVERS = {d["name"]: d for d in MANIFEST["driver"]}
# the CD as lint reads it: Microsoft's keyboard and frame-buffer drivers and the retail TXTSETUP.SIF
CD = mkoem.Cd(["MIPS/SETUPLDR", "MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/KBDUS.DLL", "MIPS/TXTSETUP.SIF"], SIF)


def tree_string(name):
    m = re.search(rf"const {name}: &str = \"([^\"]+)\"", TREE)
    assert m, name
    return m.group(1)


class Lint(unittest.TestCase):
    def test_the_directory_lints_clean_against_the_cd(self):
        self.assertEqual(mkoem.lint(HERE, CD), [])

    def test_no_microsoft_file_is_replaced(self):
        for f in MANIFEST.get("file", []):
            self.assertNotIn(f["dest"], ("MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS"))
        self.assertNotIn("legacy_standins", MANIFEST)


class Display(unittest.TestCase):
    def test_the_stage_reports_the_identifier_the_manifest_maps(self):
        d = DRIVERS["crime"]
        self.assertEqual(d["class"], "display")
        self.assertEqual(tree_string("DISPLAY_ID"), d["identifier"])
        self.assertEqual(tree_string("DISPLAY_ID"), re.search(r'IDENTIFIER: &str = "([^"]+)"', (REPO / "crates/gbe/src/display.rs").read_text()).group(1))

    def test_the_tree_has_one_display_node_and_no_stand_in(self):
        self.assertEqual(TREE.count("DISPLAY_CONTROLLER"), 1)
        self.assertNotIn('"G364"', TREE)
        self.assertNotIn("SGI-CRM", TREE)

    def test_the_identifier_maps_to_our_driver_and_no_retail_pattern_matches_it(self):
        add = sifedit.driver_lines([DRIVERS["crime"]])
        self.assertEqual(add["Map.Display"], ["crime = *SGI-CRIME"])
        self.assertEqual(add["Display.Load"], ["crime = crime.sys"])
        self.assertEqual(sifedit.retail_collisions(SIF, [DRIVERS["crime"]]), [])

    def test_the_driver_and_its_dll_reach_the_cd_under_their_own_names(self):
        dests = {f["dest"] for f in mkoem.expand(DRIVERS["crime"])}
        self.assertEqual(dests, {"MIPS/CRIME.SYS", "MIPS/CRIME.DLL"})


class Keyboard(unittest.TestCase):
    def test_the_stage_names_the_keyboard_and_pointer_as_the_manifest_maps_them(self):
        d = DRIVERS["macekbd"]
        self.assertEqual(d["class"], "keyboard")
        self.assertEqual(tree_string("KEYBOARD_ID"), d["identifier"])
        self.assertEqual(tree_string("POINTER_ID"), d["pointer_identifier"])
        self.assertEqual((d["identifier"], d["pointer_identifier"]), ("SGI-MACE-KEYB", "SGI-MACEM"))

    def test_the_tree_keeps_no_retail_keyboard_name(self):
        for retail in ("PCAT_ENHANCED", "PS2 MOUSE"):
            self.assertNotIn(retail, TREE)

    def test_the_driver_table_maps_both_and_loads_the_driver_in_text_mode(self):
        add = sifedit.driver_lines([DRIVERS["macekbd"]])
        self.assertEqual(add["Map.Keyboard"], ["macekbd = SGI-MACE-KEYB"])
        self.assertEqual(add["Map.Mouse"], ['maceptr = "SGI-MACEM"'])
        self.assertEqual(add["Extenders.Load"], ["macekbd = macekbd.sys,4"])
        self.assertEqual(sifedit.retail_collisions(SIF, [DRIVERS["macekbd"]]), [])

    def test_the_service_is_ours_and_lands_in_keyboard_port(self):
        d = DRIVERS["macekbd"]
        self.assertEqual((d["name"], d["group"], d["start"], d["type"]), ("macekbd", "Keyboard Port", 1, 1))
        inf = (HERE / "inf/kbdport.inf").read_text()
        self.assertIn('Services\\macekbd","Group",0,"Keyboard Port"', inf)
        self.assertIn("KBDPORT.INF", (HERE / "cmdlines.txt").read_text())
        self.assertIn("$OEM$/KBDPORT.INF", {f["dest"] for f in MANIFEST["file"]})

    def test_stock_i8042prt_is_left_off_and_none_of_ours_has_its_name(self):
        installed = tomllib.loads((HERE / "installed.toml").read_text())
        self.assertIn({"name": "i8042prt", "start": 4}, installed["service"])
        self.assertIn("/WINNT/system32/drivers/i8042prt.sys", [a["path"] for a in installed["absent"]])
        for f in mkoem.expand(DRIVERS["macekbd"]):
            self.assertNotIn("I8042PRT", f["dest"].upper())
            self.assertNotIn("i8042prt", "".join(f.get("installed", [])))


class Icd(unittest.TestCase):
    """The ICD registers through the install, not through a test program."""

    def test_the_inf_names_the_display_driver_and_the_ics_file(self):
        inf = (HERE / "inf/opengl.inf").read_text()
        self.assertIn('OpenGLDrivers","crime",0,"crimegl"', inf)
        files = {f["dest"]: f for f in MANIFEST["file"]}
        icd = files["$OEM$/$$/SYSTEM32/CRIMEGL.DLL"]
        self.assertEqual(icd["source"], "build:crimegl.dll")
        self.assertEqual(icd["installed"], ["D:/WINNT/system32/crimegl.dll"])
        self.assertIn("$OEM$/OPENGL.INF", files)

    def test_cmdlines_runs_both_infs_and_the_serial_drivers(self):
        text = (HERE / "cmdlines.txt").read_text()
        self.assertEqual(re.findall(r"\.\\(\w+\.INF)", text), ["KBDPORT.INF", "OPENGL.INF", "POWEROFF.INF"])
        self.assertIn("128 .\\MACESER\\OEMSETUP.INF", text)
        files = {f["dest"]: f for f in MANIFEST["file"]}
        self.assertEqual(files["$OEM$/MACESER/MACESER.SYS"]["installed"], ["D:/WINNT/system32/drivers/maceser.sys"])
        self.assertEqual(files["$OEM$/MACESER/OEMSETUP.INF"]["source"], "drv:maceser/oemsetup.inf")

    def test_checkinstall_reads_the_registration_back(self):
        installed = tomllib.loads((HERE / "installed.toml").read_text())
        self.assertIn({"hive": "software", "key": "\\Microsoft\\Windows NT\\CurrentVersion\\OpenGLDrivers", "name": "crime", "expect": "crimegl"}, installed["value"])


class WelcomeBox(unittest.TestCase):
    """The first-logon Welcome box stays on this tree: the pointer test needs it and o2-setup closes it by key."""

    CHECKS = REPO / "tools/bootcheck/checks"

    def test_no_welcome_inf_while_a_check_on_this_disk_clicks_in_the_box(self):
        # o2-prom-desktop waits for the box and clicks Next Tip; without it the run ends "never showed" and the click's screens are missing
        clickers = [n for n in ("o2-prom-desktop", "o2-r10000-prom-desktop", "o2-prom-dualboot")
                    if tomllib.loads((self.CHECKS / f"{n}.toml").read_text()).get("click", {}).get("after") == "welcome"]
        self.assertEqual(len(clickers), 3)
        self.assertFalse((HERE / "inf/welcome.inf").exists())
        self.assertNotIn("WELCOME", (HERE / "cmdlines.txt").read_text().upper())
        self.assertNotIn("$OEM$/WELCOME.INF", [f["dest"] for f in MANIFEST["file"]])

    def test_the_setup_checks_close_the_box_by_key(self):
        for n in ("o2-setup", "o2-prom-setup"):
            self.assertTrue(tomllib.loads((self.CHECKS / f"{n}.toml").read_text()).get("close_welcome"), n)


class Poweroff(unittest.TestCase):
    """Winlogon turns Shut Down into a power-off when this value is "1" (inferred); the HAL's power-off path runs after that."""
    KEY = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon"

    def test_the_inf_asks_winlogon_to_power_down_after_shutdown(self):
        inf = (HERE / "inf/poweroff.inf").read_text()
        self.assertIn(f'HKLM,"{self.KEY}","PowerdownAfterShutdown",0,"1"', inf)
        self.assertIn("128 .\\POWEROFF.INF", (HERE / "cmdlines.txt").read_text())
        files = {f["dest"]: f for f in MANIFEST["file"]}
        self.assertEqual(files["$OEM$/POWEROFF.INF"]["source"], "inf/poweroff.inf")

    def test_checkinstall_reads_the_value_back(self):
        installed = tomllib.loads((HERE / "installed.toml").read_text())
        self.assertIn({"hive": "software", "key": "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon", "name": "PowerdownAfterShutdown", "expect": "1"}, installed["value"])


if __name__ == "__main__":
    unittest.main()
