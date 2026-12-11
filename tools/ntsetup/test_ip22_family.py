"""The Indy's and Indigo2's answer sets: one OEM disk label, the computer type naming product and board, and sccser installed from cmdlines.txt."""
import unittest

from test_mkoem import CD_PATHS, REPO, SYNTH_SIF, mkoem

DIRS = ("ip22/setup", "ip22/setup-indigo2")


class Sets(unittest.TestCase):
    def test_both_sets_share_the_oem_disk_and_name_the_product_and_board(self):
        for d in DIRS:
            oem = mkoem.parse_ini((REPO / d / "txtsetup.oem").read_text())
            self.assertEqual(oem["disks"]["d1"].split(",")[:2], ['"SGI Windows NT Drivers"', " \\windy.tag"], d)
            sif = mkoem.parse_ini((REPO / d / "winnt.sif").read_text())
            self.assertRegex(mkoem.unquote(sif["unattended"]["computertype"].split(",")[0]), r"^SGI (Indy|Indigo2) \(IP22\)$", d)

    def test_sccser_is_laid_beside_its_inf_and_the_inf_runs_from_cmdlines(self):
        for d in DIRS:
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/SCCSER/OEMSETUP.INF"]["source"], "drv:sccser/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/SCCSER/SCCSER.SYS"]["source"], "build:sccser.sys", d)
            self.assertEqual(files["$OEM$/SCCSER/SCCSER.SYS"]["installed"], ["D:/WINNT/system32/drivers/sccser.sys"], d)
            self.assertIn(".\\SCCSER\\OEMSETUP.INF", (REPO / d / "cmdlines.txt").read_text().upper(), d)

    def test_both_sets_lint_clean_and_keep_microsofts_files(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d in DIRS:
            self.assertEqual(mkoem.lint(REPO / d), [], d)
            self.assertEqual(mkoem.lint(REPO / d, cd), [], d)


if __name__ == "__main__":
    unittest.main()
