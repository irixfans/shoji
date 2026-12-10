"""The Onyx2's answer set installs the HAL and the InfiniteReality display as their own files, and replaces no Microsoft file but the two stand-ins."""
import importlib.machinery
import importlib.util
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
NTSETUP = HERE.parent.parent / "tools" / "ntsetup"
sys.path.insert(0, str(NTSETUP))
loader = importlib.machinery.SourceFileLoader("mkoem", str(NTSETUP / "mkoem"))
mkoem = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkoem", loader))
loader.exec_module(mkoem)
loader = importlib.machinery.SourceFileLoader("checkinstall", str(NTSETUP / "checkinstall"))
checkinstall = importlib.util.module_from_spec(importlib.util.spec_from_loader("checkinstall", loader))
loader.exec_module(checkinstall)
from test_mkoem import CD_PATHS  # noqa: E402
from test_sifedit import SIF  # noqa: E402


class OnyxAnswers(unittest.TestCase):
    def test_lint_is_clean_with_and_without_a_cd(self):
        self.assertEqual(mkoem.lint(HERE), [])
        self.assertEqual(mkoem.lint(HERE, mkoem.Cd(CD_PATHS, SIF)), [])

    def test_the_text_mode_folder_holds_the_hal_and_the_pipes_driver_and_dll_under_their_own_names(self):
        cd = mkoem.Cd(CD_PATHS, SIF)
        with tempfile.TemporaryDirectory() as t:
            t = pathlib.Path(t)
            builds = {}
            for n in ("hal", "kbd", "display", "kona.sys", "kona.dll"):
                (t / n).write_bytes(n.encode())
                builds[n] = str(t / n)
            mkoem.build(HERE, t / "o", builds, cd)
            built = mkoem.tomllib.loads((t / "o/manifest.toml").read_text())
            where = {f["dest"]: f.get("installed") for f in built["file"]}
            self.assertEqual(where["$OEM$/TEXTMODE/KONA.SYS"], ["D:/WINNT/system32/drivers/kona.sys"])
            self.assertEqual(where["$OEM$/TEXTMODE/KONA.DLL"], ["D:/WINNT/system32/kona.dll"])
            textmode = sorted(p.name for p in (t / "o/cd/$OEM$/TEXTMODE").iterdir())
            self.assertEqual(textmode, ["KONA.DLL", "KONA.SYS", "ORIGINT.DLL", "TXTSETUP.OEM"])
            self.assertEqual((t / "o/cd/$OEM$/TEXTMODE/KONA.SYS").read_bytes(), b"kona.sys")

    def test_the_stand_ins_are_the_keyboard_and_the_loaders_display_only(self):
        manifest = mkoem.tomllib.loads((HERE / "manifest.toml").read_text())
        self.assertEqual(manifest["legacy_standins"], ["MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS"])

    def test_the_answer_file_selects_the_hal_and_the_oem_display_entry_txtsetup_defines(self):
        sif, oem = (HERE / "winnt.sif").read_text(), (HERE / "txtsetup.oem").read_text()
        self.assertIn('ComputerType = "SGI Onyx2 (IP27)", OEM', sif)
        self.assertIn('"SGI InfiniteReality (Onyx2)" = OEM', sif)
        self.assertIn('KONA = "SGI InfiniteReality (Onyx2)"', oem)
        self.assertIn("driver = d1, kona.sys, kona", oem)
        self.assertIn('value = "Device0", InstalledDisplayDrivers, REG_MULTI_SZ, "kona"', oem)

    def test_the_install_asks_for_no_key_and_checks_the_display_service(self):
        self.assertIn("NoWaitAfterGuiMode = 1", (HERE / "winnt.sif").read_text())
        merged = checkinstall.merge([mkoem.tomllib.loads((HERE / "installed.toml").read_text())])
        self.assertIn({"name": "kona", "start": 1, "type": 1}, merged["service"])

    def test_the_desktop_is_the_pipes_1280_by_1024_at_32_bits(self):
        sif = (HERE / "winnt.sif").read_text()
        for line in ("BitsPerPel = 32", "XResolution = 1280", "YResolution = 1024"):
            self.assertIn(line, sif)


if __name__ == "__main__":
    unittest.main()
