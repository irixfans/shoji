"""Host test for the Octane's Setup answer set: `python3 -m unittest test_setup` in this directory.

Checks the files agree with each other and with the names the stage's configuration tree reports (devarc/src/ip30.rs), which is what
Setup reads. tools/ntsetup/mkoem lint and build check the rest."""
import configparser
import pathlib
import re
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
STAGE = (HERE.parent.parent / "devarc" / "src" / "ip30.rs").read_text()


def ini(name):
    c = configparser.ConfigParser(delimiters=("=",), comment_prefixes=(";",), interpolation=None, strict=False)
    c.optionxform = str
    c.read_string((HERE / name).read_text())
    return c


class AnswerSet(unittest.TestCase):
    def test_the_answer_file_names_a_computer_the_oem_set_offers(self):
        desc = re.search(r'ComputerType\s*=\s*"([^"]+)",\s*OEM', (HERE / "winnt.sif").read_text()).group(1)
        offered = {v.split(",")[0].strip().strip('"'): k for k, v in ini("txtsetup.oem")["Computer"].items()}
        self.assertEqual(offered[desc], "SGI_IP30")

    def test_both_computer_ids_load_the_one_hal_and_only_the_mp_id_ends_in_mp(self):
        t = ini("txtsetup.oem")
        self.assertEqual(sorted(t["Computer"]), ["SGI_IP30", "SGI_IP30_MP"])
        for cid in t["Computer"]:
            self.assertEqual(t["Files.computer." + cid]["hal"], "d1, octant.dll")
        self.assertEqual(t["Defaults"]["computer"], "SGI_IP30")

    def test_the_manifest_ships_the_hal_the_oem_set_names_and_no_microsoft_file(self):
        m = tomllib.loads((HERE / "manifest.toml").read_text())
        dests = [f["dest"] for f in m["file"]]
        self.assertIn("$OEM$/TEXTMODE/OCTANT.DLL", dests)
        self.assertNotIn("legacy_standins", m, "no stock file is replaced")
        stock = {"MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/TXTSETUP.SIF", "MIPS/HAL.DLL"}
        self.assertFalse(stock & set(dests))
        self.assertEqual([d["name"] for d in m["driver"]], ["ioc3kbd"], "its own service and file name, not i8042prt")

    def test_cmdlines_runs_each_inf_the_manifest_ships(self):
        m = tomllib.loads((HERE / "manifest.toml").read_text())
        shipped = {pathlib.PurePosixPath(f["dest"]).name for f in m["file"] if f["dest"].endswith(".INF")}
        run = set(re.findall(r"\.\\(\w+\.INF)", (HERE / "cmdlines.txt").read_text()))
        self.assertEqual(run, shipped)
        for f in m["file"]:
            if f["dest"].endswith(".INF"):
                self.assertTrue((HERE / f["source"]).exists(), f["source"])

    def test_the_manifest_identifiers_are_the_ones_the_stage_names(self):
        d = tomllib.loads((HERE / "manifest.toml").read_text())["driver"][0]
        for ident in (d["identifier"], d["pointer_identifier"]):
            self.assertIn('"%s"' % ident, STAGE)
        self.assertIn('KEYBOARD_PERIPHERAL, INPUT, 0, "%s"' % d["identifier"], STAGE)
        self.assertIn('POINTER_PERIPHERAL, INPUT, 0, "%s"' % d["pointer_identifier"], STAGE)

    def test_the_stage_serves_no_stand_in_display_and_no_retail_keyboard_names(self):
        self.assertNotIn("G364", STAGE)
        self.assertNotIn("add_display(", STAGE)
        self.assertNotIn("PCAT_ENHANCED", STAGE)
        self.assertNotIn("PS2 MOUSE", STAGE)

    def test_a_head_is_named_by_its_own_identifier_and_a_vga_card_only_where_one_is_fitted(self):
        self.assertRegex(STAGE, r"DISPLAY_CONTROLLER, CONSOLE_OUT \| OUTPUT, 0, id,")
        self.assertRegex(STAGE, r"if vga && display\.is_none\(\)")
        self.assertIn('"S3"', STAGE)

    def test_installed_expects_the_stock_keyboard_service_off(self):
        i = tomllib.loads((HERE / "installed.toml").read_text())
        self.assertEqual([(s["name"], s["start"]) for s in i["service"]], [("i8042prt", 4)])


if __name__ == "__main__":
    unittest.main()
