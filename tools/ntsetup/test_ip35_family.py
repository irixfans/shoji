"""The answer sets of the PIC boards (Origin 350, Tezro, Onyx 350) and the Fuel: lint-clean, the onboard ISP12160 as an OEM SCSI entry, own keyboard names."""
import pathlib
import re
import shutil
import tempfile
import tomllib
import unittest

from test_mkoem import CD_PATHS, REPO, SYNTH_SIF, Tree, mkoem, sifedit

DIRS = {  # directory -> (computer id, chip, server)
    "ip35/setup-origin350": ("SGI_IP35_MP", "ioc4", False), "ip35/setup-origin350-server": ("SGI_IP35_MP", "ioc4", True),
    "ip35/setup-tezro": ("SGI_IP35_MP", "ioc4", False), "ip35/setup-tezro-server": ("SGI_IP35_MP", "ioc4", True),
    "ip35/setup-onyx350": ("SGI_IP35_MP", "ioc4", False), "ip35/setup-onyx350-server": ("SGI_IP35_MP", "ioc4", True),
    "ip35/setup-fuel": ("SGI_IP35", "ioc3", False),
}
CHECKS = REPO / "tools/bootcheck/checks"


def answers(d):
    return mkoem.parse_ini((REPO / d / "winnt.sif").read_text())


def oem(d):
    return mkoem.parse_ini((REPO / d / "txtsetup.oem").read_text())


class Sets(unittest.TestCase):
    def test_every_set_lints_clean_and_keeps_microsofts_files(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d in DIRS:
            self.assertEqual(mkoem.lint(REPO / d), [], d)
            self.assertEqual(mkoem.lint(REPO / d, cd), [], d)
            self.assertNotIn("legacy_standins", mkoem.load(REPO / d)[1], d)

    def test_the_onboard_isp12160_is_an_oem_scsi_entry_under_its_own_name(self):
        for d in DIRS:
            sif, setup = answers(d), oem(d)
            [(desc, how)] = sif["massstoragedrivers"].items()
            self.assertEqual(how.strip().upper(), "OEM", d)
            self.assertEqual(mkoem.unquote(desc), "sgi isp12160 scsi controller", d)
            [(key, value)] = setup["scsi"].items()
            self.assertEqual([x.strip().strip('"') for x in value.split(",")], ["SGI ISP12160 SCSI Controller", "ql12160"], d)
            self.assertEqual(setup[f"files.scsi.{key.lower()}"]["driver"], "d1, ql12160.sys, ql12160", d)
            self.assertEqual(setup["defaults"]["scsi"].lower(), key, d)
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/TEXTMODE/QL12160.SYS"]["source"], "build:ql12160.sys", d)
            self.assertEqual(files["$OEM$/TEXTMODE/QL12160.SYS"]["installed"], ["D:/WINNT/system32/drivers/ql12160.sys"], d)
            self.assertFalse([n for n in files if "QL10WNT" in n.upper()], d)

    def test_the_computer_id_picks_the_kernel(self):
        for d, (cid, _, _) in DIRS.items():
            setup = oem(d)
            self.assertEqual(setup["defaults"]["computer"], cid, d)
            [(key, value)] = setup["computer"].items()
            self.assertEqual(key, cid.lower(), d)
            ctype = answers(d)["unattended"]["computertype"]
            self.assertEqual(mkoem.unquote(ctype.split(",")[0]).lower(), mkoem.unquote(value.split(",")[0]).lower(), d)
            self.assertEqual(cid.endswith("_MP"), "Fuel" not in ctype, d)

    def test_the_server_sets_ask_for_the_server_product_and_the_workstation_sets_log_on_alone(self):
        for d, (_, _, server) in DIRS.items():
            sif = answers(d)
            installed = tomllib.loads((REPO / d / "installed.toml").read_text())
            product = [v for v in installed.get("value", []) if v["name"] == "ProductType"]
            self.assertEqual(sif["guiunattended"].get("advservertype") == "SERVERNT", server, d)
            self.assertEqual([v["expect"] for v in product], ["ServerNT"] if server else [], d)
            self.assertEqual("nowaitafterguimode" in sif["unattended"], not server, d)
            self.assertEqual((REPO / d / "inf/autologn.inf").is_file(), not server, d)
            self.assertIn("service", installed)
            self.assertIn({"name": "ql12160", "start": 0, "type": 1}, installed["service"], d)

    def test_each_set_installs_its_own_chips_keyboard_and_nothing_under_i8042prt(self):
        tree = (REPO / "devarc/src/ip35.rs").read_text()
        for d, (_, chip, _) in DIRS.items():
            m = mkoem.load(REPO / d)[1]
            [drv] = m["driver"]
            self.assertEqual((drv["name"], drv["group"], drv["start"], drv["type"]), (f"{chip}kbd", "Keyboard Port", 1, 1), d)
            self.assertEqual(drv["identifier"], f"SGI-{chip.upper()}-KEYB", d)
            self.assertEqual(drv["pointer_identifier"], f"SGI-{chip.upper()}M", d)
            for ident in (drv["identifier"], drv["pointer_identifier"]):
                self.assertIn(f'"{ident}"', tree, d)
            inf = (REPO / d / "inf/kbdport.inf").read_text()
            self.assertIn(f'Services\\{chip}kbd","Group",0,"Keyboard Port"', inf, d)
            self.assertIn("KBDPORT.INF", (REPO / d / "cmdlines.txt").read_text().upper(), d)
            self.assertFalse([f for f in m["file"] if "I8042PRT" in f["dest"].upper()], d)

    def test_the_stage_names_the_pic_boards_chip_and_the_fuels_with_the_set_that_maps_it(self):
        tree = (REPO / "devarc/src/ip35.rs").read_text()
        block = re.search(r"const ONBOARD_PS2.*?\n\};", tree, re.S).group(0)
        self.assertRegex(block, r'cfg!\(feature = "pic"\) \{\s*Some\(\("IOC4-PS2", "SGI-IOC4-KEYB", "SGI-IOC4M"\)\)')
        self.assertRegex(block, r'cfg!\(feature = "fuel"\) \{\s*Some\(\("IOC3-PS2", "SGI-IOC3-KEYB", "SGI-IOC3M"\)\)')
        self.assertIn("plat.vga = true", (REPO / "devarc/src/ip53.rs").read_text())

    def test_the_cds_extended_file_maps_the_set_s_identifiers_and_loads_its_driver(self):
        for d, (_, chip, _) in DIRS.items():
            text = sifedit.extended(SYNTH_SIF.encode("latin-1"), mkoem.load(REPO / d)[1]["driver"]).decode("latin-1")
            for line in (f"{chip}kbd = SGI-{chip.upper()}-KEYB", f'{chip}ptr = "SGI-{chip.upper()}M"', f"{chip}kbd = {chip}kbd.sys,4"):
                self.assertIn(line, text.splitlines(), d)

    def test_lint_binds_the_answer_files_scsi_description_to_the_entry(self):
        with tempfile.TemporaryDirectory() as t:
            d = pathlib.Path(t) / "src"
            shutil.copytree(REPO / "ip35/setup-fuel", d)
            f = d / "winnt.sif"
            f.write_text(f.read_text().replace("SGI ISP12160 SCSI Controller", "SGI ISP12160"))
            self.assertTrue(any("'sgi isp12160' = OEM has no [scsi] entry" in p for p in mkoem.lint(d)))


class Built(Tree):
    def test_the_built_tree_holds_the_hal_the_miniport_and_our_keyboard_and_no_stock_name(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d, (_, chip, _) in DIRS.items():
            names = {"hal", "ql12160.sys", f"{chip}kbd.sys"}
            builds = {}
            for n in names:
                (self.t / f"b-{d.replace('/', '-')}-{n}").write_bytes(n.encode())
                builds[n] = str(self.t / f"b-{d.replace('/', '-')}-{n}")
            out = self.t / d.replace("/", "-")
            mkoem.build(REPO / d, out, builds, cd)
            got = sorted(str(p.relative_to(out / "cd")) for p in (out / "cd").rglob("*") if p.is_file())
            self.assertIn("$OEM$/TEXTMODE/QL12160.SYS", got, d)
            self.assertIn("$OEM$/TEXTMODE/SINDOWS.DLL", got, d)
            self.assertIn(f"MIPS/{chip.upper()}KBD.SYS", got, d)
            self.assertNotIn("MIPS/I8042PRT.SYS", got, d)
            merged = tomllib.loads((out / "manifest.toml").read_text())
            self.assertEqual([x["name"] for x in merged["driver"]], [f"{chip}kbd"], d)


class Checks(unittest.TestCase):
    def test_each_set_has_the_check_that_installs_from_it(self):
        for d, (_, _, server) in DIRS.items():
            name = d.removeprefix("ip35/setup-").replace("-server", "") + ("-server" if server else "") + "-setup"
            check = tomllib.loads((CHECKS / f"{name}.toml").read_text())
            self.assertEqual((check["name"], check["run"]), (name, f"tools/bootcheck/boot {name}"), d)
            markers = [m["re"] for m in check["marker"]]
            ctype = answers(d)["unattended"]["computertype"].split(",")[0].strip().strip('"')
            self.assertIn("Setup is loading files \\(" + ctype.replace("(", "\\(").replace(")", "\\)") + "\\)", markers, d)
            self.assertIn(r"executing scsi\(0\)cdrom\(4\)fdisk\(0\)\\mips\\setupldr", markers, d)
            self.assertEqual(("install" in check), not server, name)
            self.assertEqual("begin_logon" in check, server, name)
            kbd = mkoem.load(REPO / d)[1]["driver"][0]["name"]
            self.assertIn(f"{kbd}: ready", markers, d)
            count = 1 if "fuel" in name else (4 if server else 2)
            self.assertTrue(any(m.startswith(f"{count} System Processor") for m in markers), name)


if __name__ == "__main__":
    unittest.main()
