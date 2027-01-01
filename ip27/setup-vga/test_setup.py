"""The three Origin answer directories that run on a cirrus-vga card name no OEM display: the CD's own vga.sys draws on it.

Run from this directory: python3 -m unittest.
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

    def test_the_sets_leave_the_display_to_the_cds_own_vga(self):
        for d in self.each():
            self.assertNotIn("displaydrivers", answers(d))
            self.assertNotIn("display", oem(d))
            self.assertFalse([x for x in manifest(d)["file"] if "BOCHSVGA" in x["dest"].upper()])

    def test_the_display_drivers_inf_names_it(self):
        inf = (REPO / "drivers/bochsvga/oemsetup.inf").read_text()
        self.assertIn(f'bochsvgaDesc = "{DESCRIPTION}"', inf)
        self.assertIn("HKR,,InstalledDisplayDrivers,%REG_MULTI_SZ%,framebuf", inf)


class Stage(unittest.TestCase):
    STAGE = (REPO / "devarc/src/ip27.rs").read_text()

    def const(self, name):
        m = re.search(rf"const {name}: u32 = 0x([0-9a-f_]+);", self.STAGE)
        self.assertIsNotNone(m, name)
        return int(m.group(1).replace("_", ""), 16)

    def test_the_stage_keeps_a_16_mib_frame_buffer_clear_of_its_register_bar(self):
        bar0, bar2 = self.const("VGA_BAR0"), self.const("VGA_BAR2")
        self.assertGreaterEqual(bar2, bar0 + (16 << 20))
        self.assertEqual(bar0 % (16 << 20), 0, "a BAR is aligned to its size")

    def test_the_stage_places_both_bars_from_those_constants(self):
        self.assertIn("bridge32(cfg(d as u32, 0x10), VGA_BAR0);", self.STAGE)
        self.assertIn("bridge32(cfg(d as u32, 0x18), VGA_BAR2);", self.STAGE)


if __name__ == "__main__":
    unittest.main()
