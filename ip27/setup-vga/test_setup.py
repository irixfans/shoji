"""The three Origin answer directories that run on QEMU's VGA card install bochsvga.sys as the display, an emulated-device driver of its own name.

Run from this directory: python3 -m unittest. The bochsvga crate is Rust, so the default mode is read from its source.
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
from test_sifedit import SIF  # noqa: E402

DIRS = ["ip27/setup-vga", "ip27/setup-vga-mp", "ip27/setup-vga-server"]
CD = mkoem.Cd(["MIPS/SETUPLDR", "MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/KBDUS.DLL", "MIPS/TXTSETUP.SIF"], SIF)
DESCRIPTION = "QEMU Bochs VGA (emulated device)"


def answers(d):
    return mkoem.parse_ini((REPO / d / "winnt.sif").read_text())


def oem(d):
    return mkoem.parse_ini((REPO / d / "txtsetup.oem").read_text())


def manifest(d):
    return tomllib.loads((REPO / d / "manifest.toml").read_text())


class Sets(unittest.TestCase):
    def each(self):
        for d in DIRS:
            with self.subTest(d=d):
                yield d

    def test_the_directories_lint_clean_against_the_cd(self):
        for d in self.each():
            self.assertEqual(mkoem.lint(REPO / d, CD), [])

    def test_the_answer_file_selects_the_oem_display_the_txtsetup_oem_lists(self):
        for d in self.each():
            self.assertEqual(answers(d)["displaydrivers"], {DESCRIPTION.lower(): "OEM"})
            self.assertEqual(oem(d)["display"], {"bochsvga": f'"{DESCRIPTION}"'})
            self.assertEqual(oem(d)["defaults"]["display"], "BOCHSVGA")

    def test_the_driver_has_its_own_name_and_sits_on_the_families_one_oem_disk(self):
        for d in self.each():
            t = oem(d)
            # text mode stops with "Illegal or missing file types" unless the entry has a driver and a dll type
            self.assertEqual(t["files.display.bochsvga"], {"driver": "d1, bochsvga.sys, bochsvga", "dll": "d1, bochsvga.sys"})
            self.assertEqual(list(t["disks"]), ["d1"])
            self.assertIn("origint.tag", t["disks"]["d1"])

    def test_the_miniport_is_laid_in_textmode_and_checked_where_setup_installs_it(self):
        for d in self.each():
            f = {x["dest"]: x for x in manifest(d)["file"]}["$OEM$/TEXTMODE/BOCHSVGA.SYS"]
            self.assertEqual((f["source"], f["installed"]), ("build:bochsvga.sys", ["D:/WINNT/system32/drivers/bochsvga.sys"]))

    def test_the_installed_system_draws_with_the_cds_own_framebuf_and_no_stock_file_is_replaced(self):
        for d in self.each():
            self.assertEqual(oem(d)["config.bochsvga"]["value"], '"Device0", VgaCompatible, REG_DWORD, 0')
            self.assertIn('"Device0", InstalledDisplayDrivers, REG_MULTI_SZ, "framebuf"', (REPO / d / "txtsetup.oem").read_text())
            m = manifest(d)
            self.assertNotIn("legacy_standins", m, "no stock file is replaced")
            self.assertFalse([x for x in m["file"] if x["dest"].upper() in ("MIPS/JAZZG364.SYS", "MIPS/VGA.SYS") or x["dest"].upper().endswith("FRAMEBUF.DLL")])

    def test_the_answer_files_mode_is_the_drivers_first_mode(self):
        lib = (REPO / "crates/bochsvga/src/lib.rs").read_text()
        m = re.search(r"DEFAULT_MODE: Mode = Mode \{ width: (\d+), height: (\d+), depth: Depth::Bits(\d+) \}", lib)
        self.assertIsNotNone(m)
        for d in self.each():
            disp = answers(d)["display"]
            self.assertEqual((disp["xresolution"], disp["yresolution"], disp["bitsperpel"]), m.groups())

    def test_the_names_agree_with_the_drivers_inf(self):
        inf = (REPO / "drivers/bochsvga/oemsetup.inf").read_text()
        self.assertIn(f'bochsvgaDesc = "{DESCRIPTION}"', inf)
        self.assertIn("HKR,,InstalledDisplayDrivers,%REG_MULTI_SZ%,framebuf", inf)


class Stage(unittest.TestCase):
    STAGE = (REPO / "devarc/src/ip27.rs").read_text()

    def const(self, name):
        m = re.search(rf"const {name}: u32 = 0x([0-9a-f_]+);", self.STAGE)
        self.assertIsNotNone(m, name)
        return int(m.group(1).replace("_", ""), 16)

    def test_the_stage_keeps_the_cards_16_mib_frame_buffer_clear_of_its_register_bar(self):
        bar0, bar2 = self.const("VGA_BAR0"), self.const("VGA_BAR2")
        self.assertGreaterEqual(bar2, bar0 + (16 << 20))
        self.assertEqual(bar0 % (16 << 20), 0, "a BAR is aligned to its size")

    def test_the_stage_places_both_bars_from_those_constants(self):
        self.assertIn("bridge32(cfg(d as u32, 0x10), VGA_BAR0);", self.STAGE)
        self.assertIn("bridge32(cfg(d as u32, 0x18), VGA_BAR2);", self.STAGE)


if __name__ == "__main__":
    unittest.main()
