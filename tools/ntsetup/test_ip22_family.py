"""The Indy's and Indigo2's answer sets: one OEM disk label, the computer type naming product and board, sccser installed from cmdlines.txt, and the Express set's own display entries."""
import unittest

from test_mkoem import CD_PATHS, REPO, SYNTH_SIF, mkoem

DIRS = ("ip22/setup", "ip22/setup-indigo2", "ip22/setup-indigo2-express")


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

    def test_the_seeq_is_installed_from_the_net_directory_and_bound_by_the_answer_file(self):
        for d in DIRS:
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/NET/SEEQ8003/OEMSETUP.INF"]["source"], "drv:seeq8003/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/NET/SEEQ8003/SEEQ8003.SYS"]["source"], "build:seeq8003.sys", d)
            self.assertEqual(files["$OEM$/NET/SEEQ8003/SEEQ8003.SYS"]["installed"], ["D:/WINNT/system32/drivers/seeq8003.sys"], d)
            sif = mkoem.parse_ini((REPO / d / "winnt.sif").read_text())
            self.assertEqual(sif["network"]["installadapters"], "SeeqAdapters", d)
            self.assertEqual(sif["seeqadapters"]["seeq8003"].replace(" ", ""), "SeeqParams,\\$OEM$\\NET\\SEEQ8003", d)
            # the HPC3's Ethernet is NdisInterfaceInternal (0) on bus 0, what the INF writes too
            self.assertEqual((sif["seeqparams"]["!autonetinterfacetype"], sif["seeqparams"]["!autonetbusnumber"]), ("0", "0"), d)

    def test_tcpip_takes_its_address_from_irises_dhcp_because_nt_rejects_a_zero_octet_in_ipaddress(self):
        # stock TCPCFG.DLL's unattended IPAddress check needs every octet 1..255 (first 1..223): 192.168.0.2 stops Setup
        for d in DIRS:
            tc = mkoem.parse_ini((REPO / d / "winnt.sif").read_text())["tcparameters"]
            self.assertEqual(tc, {"dhcp": "yes"}, d)

    def test_both_sets_lint_clean_and_keep_microsofts_files(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d in DIRS:
            self.assertEqual(mkoem.lint(REPO / d), [], d)
            self.assertEqual(mkoem.lint(REPO / d, cd), [], d)

    def test_the_express_set_installs_gr2_under_its_own_names_and_no_newport_file(self):
        d = "ip22/setup-indigo2-express"
        m = mkoem.load(REPO / d)[1]
        [disp] = [x for x in m["driver"] if x["class"] == "display"]
        self.assertEqual((disp["name"], disp["identifier"], disp["sys"], disp["dll"]), ("gr2", "SGI-GR2", "build:gr2.sys", "build:gr2.dll"))
        files = {f["dest"]: f for f in m["file"]}
        self.assertEqual(files["$OEM$/$$/SYSTEM32/GR2GL.DLL"]["source"], "build:gr2gl.dll")
        self.assertIn("GR2GL.INF", (REPO / d / "cmdlines.txt").read_text().upper())
        self.assertIn('"gr2",0,"gr2gl"', (REPO / d / "inf/gr2gl.inf").read_text())
        self.assertFalse([n for n in files if "NEWP" in n.upper()], d)
        oem = mkoem.parse_ini((REPO / d / "txtsetup.oem").read_text())
        self.assertEqual(oem["files.display.gr2"]["driver"], "d1, gr2.sys, gr2")


if __name__ == "__main__":
    unittest.main()
