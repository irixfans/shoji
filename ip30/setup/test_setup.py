"""Host test for the Octane's Setup answer sets: `python3 -m unittest test_setup` in this directory.

Six sets share the HAL, `ioc3kbd` and the net, serial and audio drivers and differ in the display (the Octane's IMPACT board, the Octane2's VPro board,
QEMU's VGA fixture, under each product name) and in the kernel (the multiprocessor id, under each product name). Checks the files agree with each other and with the names the stage's configuration tree
reports (devarc/src/ip30.rs), which is what Setup reads. tools/ntsetup/mkoem lint and build check the rest."""
import configparser
import pathlib
import re
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
IP30 = HERE.parent
REPO = IP30.parent
STAGE = (REPO / "devarc" / "src" / "ip30.rs").read_text()
SETS = {"setup": "impact", "setup-octane2": "vpro", "setup-vga": None, "setup-vga-mp": None, "setup-vga-octane2": None, "setup-vga-mp-octane2": None}
MP = ("setup-vga-mp", "setup-vga-mp-octane2")
HEADS = {"impact": ("mgras", "crates/mgras/src/display.rs"), "vpro": ("odsy", "crates/odsy/src/display.rs")}


def ini(d, name):
    c = configparser.ConfigParser(delimiters=("=",), comment_prefixes=(";",), interpolation=None, strict=False)
    c.optionxform = str
    c.read_string((IP30 / d / name).read_text())
    return c


def manifest(d):
    return tomllib.loads((IP30 / d / "manifest.toml").read_text())


def each():
    for d in SETS:
        with unittest.TestCase().subTest(d):
            yield d


class AnswerSet(unittest.TestCase):
    def test_there_are_six_sets(self):
        self.assertEqual(sorted(p.name for p in IP30.glob("setup*") if (p / "winnt.sif").is_file()), sorted(SETS))

    def test_the_answer_file_names_a_computer_the_oem_set_offers(self):
        for d in SETS:
            desc = re.search(r'ComputerType\s*=\s*"([^"]+)",\s*OEM', (IP30 / d / "winnt.sif").read_text()).group(1)
            offered = {v.split(",")[0].strip().strip('"'): k for k, v in ini(d, "txtsetup.oem")["Computer"].items()}
            self.assertEqual(offered[desc], ini(d, "txtsetup.oem")["Defaults"]["computer"], d)

    def test_only_the_multiprocessor_set_names_an_id_ending_in_mp_and_every_id_loads_the_one_hal(self):
        for d in SETS:
            t = ini(d, "txtsetup.oem")
            cid = t["Defaults"]["computer"]
            self.assertEqual(list(t["Computer"]), [cid], d)
            self.assertEqual(cid.endswith("_MP"), d in MP, d)
            self.assertEqual(t["Files.computer." + cid]["hal"], "d1, octant.dll", d)

    def test_the_product_names_follow_the_machine(self):
        names = {d: re.search(r'ComputerType\s*=\s*"([^"]+)"', (IP30 / d / "winnt.sif").read_text()).group(1) for d in SETS}
        self.assertEqual(names["setup"], "SGI Octane (IP30)")
        self.assertEqual(names["setup-octane2"], "SGI Octane2 (IP30)")
        self.assertEqual(names["setup-vga-octane2"], "SGI Octane2 (IP30)")
        self.assertEqual(names["setup-vga"], "SGI Octane (IP30)")
        self.assertEqual(names["setup-vga-mp"], "SGI Octane (IP30) Multiprocessor")
        self.assertEqual(names["setup-vga-mp-octane2"], "SGI Octane2 (IP30) Multiprocessor")

    def test_the_oem_disk_has_the_one_label_and_the_families_one_tag_file(self):
        for d in SETS:
            self.assertEqual(ini(d, "txtsetup.oem")["Disks"]["d1"], '"SGI Windows NT Drivers", \\octant.tag, \\', d)

    def test_the_manifest_ships_the_hal_and_no_microsoft_file(self):
        stock = {"MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/TXTSETUP.SIF", "MIPS/HAL.DLL"}
        for d in SETS:
            m = manifest(d)
            dests = [f["dest"] for f in m["file"]]
            self.assertIn("$OEM$/TEXTMODE/OCTANT.DLL", dests, d)
            self.assertNotIn("legacy_standins", m, "no stock file is replaced")
            self.assertFalse(stock & set(dests), d)

    def test_each_set_declares_the_keyboard_driver_and_the_head_by_their_own_names(self):
        for d, head in SETS.items():
            self.assertEqual([x["name"] for x in manifest(d)["driver"]], ([HEADS[head][0]] if head else []) + ["ioc3kbd"], d)

    def test_the_serial_and_audio_drivers_install_from_their_own_directories_with_their_own_services(self):
        for d in SETS:
            files = {f["dest"]: f for f in manifest(d)["file"]}
            self.assertEqual(files["$OEM$/IOC3SER/IOC3SER.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3ser.sys"], d)
            self.assertEqual(files["$OEM$/IOC3SER/OEMSETUP.INF"]["source"], "drv:ioc3ser/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/RAD1/RAD1.SYS"]["installed"], ["D:/WINNT/system32/drivers/rad1.sys"], d)
            self.assertEqual(files["$OEM$/RAD1/RAD1.DLL"]["installed"], ["D:/WINNT/system32/rad1.dll"], d)
            self.assertEqual(files["$OEM$/RAD1/UNATTEND.INF"]["source"], "drv:rad1/unattend.inf", d)
            cmd = (IP30 / d / "cmdlines.txt").read_text()
            self.assertIn("128 .\\IOC3SER\\OEMSETUP.INF", cmd, d)
            self.assertIn("128 .\\RAD1\\UNATTEND.INF", cmd, d)
            services = {x["name"]: x for x in tomllib.loads((IP30 / d / "installed.toml").read_text())["service"]}
            for name in ("ioc3ser", "rad1"):
                self.assertEqual((services[name]["start"], services[name]["type"]), (1, 1), (d, name))

    def test_cmdlines_runs_each_inf_the_manifest_ships(self):
        for d in SETS:
            m = manifest(d)
            # the INFs directly under $OEM$, and the drivers' own directories each with a line of its own
            shipped = {f["dest"][len("$OEM$/"):].upper() for f in m["file"] if f["dest"].endswith(".INF") and "/NET/" not in f["dest"]}
            run = {p.replace("\\", "/").upper() for p in re.findall(r"\.\\([\w\\]+\.INF)", (IP30 / d / "cmdlines.txt").read_text(), re.I)}
            self.assertEqual(run, shipped, d)
            for f in m["file"]:
                if f["source"].endswith(".inf") and not f["source"].startswith("drv:"):
                    self.assertTrue((IP30 / d / f["source"]).exists(), f["source"])

    def test_the_keyboard_identifiers_are_the_ones_the_stage_names(self):
        for d in SETS:
            k = next(x for x in manifest(d)["driver"] if x["name"] == "ioc3kbd")
            for ident in (k["identifier"], k["pointer_identifier"]):
                self.assertIn('"%s"' % ident, STAGE, d)
            self.assertIn('const ID_KEYBOARD_PERIPHERAL: &str = "%s";' % k["identifier"], STAGE)
            self.assertIn('const ID_POINTER_PERIPHERAL: &str = "%s";' % k["pointer_identifier"], STAGE)
            self.assertRegex(STAGE, r"KEYBOARD_PERIPHERAL, INPUT, 0, ID_KEYBOARD_PERIPHERAL")
            self.assertRegex(STAGE, r"POINTER_PERIPHERAL, INPUT, 0, ID_POINTER_PERIPHERAL")

    def test_a_head_set_installs_the_display_under_the_identifier_its_crate_reports(self):
        for d, head in SETS.items():
            if not head:
                continue
            name, src = HEADS[head]
            ident = re.search(r'pub const IDENTIFIER: &str = "([^"]+)"', (REPO / src).read_text()).group(1)
            x = next(x for x in manifest(d)["driver"] if x["name"] == name)
            self.assertEqual((x["class"], x["identifier"], x["routes"], x["group"]), ("display", ident, ["text"], "Video"), d)
            dests = {f["dest"] for f in manifest(d)["file"]}
            self.assertLessEqual({f"$OEM$/TEXTMODE/{name.upper()}.SYS", f"$OEM$/TEXTMODE/{name.upper()}.DLL"}, dests, "the installed system's [Display] entry reads them")
            t = ini(d, "txtsetup.oem")
            opt = t["Defaults"]["display"]
            self.assertEqual(t["Files.display." + opt]["driver"], f"d1, {name}.sys, {name}")
            self.assertEqual(t["Files.display." + opt]["dll"], f"d1, {name}.dll")
            winnt = ini(d, "winnt.sif")
            self.assertEqual(list(winnt["DisplayDrivers"].items()), [('"%s"' % t["Display"][opt].strip('"'), "OEM")], "the answer file picks the OEM entry")
            self.assertEqual({k: winnt["Display"][k] for k in ("BitsPerPel", "XResolution", "YResolution")}, {"BitsPerPel": "32", "XResolution": "1280", "YResolution": "1024"}, "the board's one mode")

    def test_the_vga_sets_install_the_card_as_the_emulated_device_bochsvga_with_the_fixtures_mode(self):
        for d, head in SETS.items():
            if head:
                continue
            t = ini(d, "txtsetup.oem")
            self.assertEqual(t["Display"], {"BOCHSVGA": '"QEMU Bochs VGA (emulated device)"'}, d)
            self.assertEqual(t["Defaults"]["display"], "BOCHSVGA", d)
            # text mode stops with "Illegal or missing file types" unless the entry has both a driver and a dll type (observed on a guest)
            self.assertEqual(t["Files.display.BOCHSVGA"], {"driver": "d1, bochsvga.sys, bochsvga", "dll": "d1, bochsvga.sys"}, "on the family's one disk")
            self.assertEqual(list(t["Disks"]), ["d1"], d)
            self.assertIn('"Device0", InstalledDisplayDrivers, REG_MULTI_SZ, "framebuf"', (IP30 / d / "txtsetup.oem").read_text(), d)
            self.assertEqual(list(ini(d, "winnt.sif")["DisplayDrivers"].items()), [('"QEMU Bochs VGA (emulated device)"', "OEM")], d)
            f = {x["dest"]: x for x in manifest(d)["file"]}["$OEM$/TEXTMODE/BOCHSVGA.SYS"]
            self.assertEqual((f["source"], f["installed"]), ("build:bochsvga.sys", ["D:/WINNT/system32/drivers/bochsvga.sys"]), d)
            self.assertEqual(ini(d, "winnt.sif")["Display"]["XResolution"], "800", d)

    def test_the_vga_sets_that_differ_only_in_product_name_agree_in_everything_else(self):
        for one, two in (("setup-vga", "setup-vga-octane2"), ("setup-vga-mp", "setup-vga-mp-octane2")):
            a, b = IP30 / one, IP30 / two
            self.assertEqual(sorted(p.relative_to(a) for p in a.rglob("*") if p.is_file()), sorted(p.relative_to(b) for p in b.rglob("*") if p.is_file()), two)
            for f in (p for p in a.rglob("*") if p.is_file()):
                x, y = f.read_text(), (b / f.relative_to(a)).read_text()
                if f.name in ("winnt.sif", "txtsetup.oem"):
                    x, y = x.replace("Octane (IP30)", "Octane2 (IP30)").replace("the Octane with", "the Octane2 with"), y
                self.assertEqual(x, y, (two, f.name))

    def test_the_net_adapter_comes_from_oem_net_at_the_fixed_bench_address_and_no_station_address_is_written(self):
        for d in SETS:
            text = (IP30 / d / "winnt.sif").read_text()
            w = ini(d, "winnt.sif")
            self.assertEqual(dict(w["IOC3Adapters"]), {"ioc3net": "IOC3NetParams, \\$OEM$\\NET\\IOC3NET"}, d)
            self.assertEqual(dict(w["TCParameters"]), {"DHCP": "no", "IPAddress": "198.51.100.2", "Subnet": "255.255.255.0", "Gateway": "198.51.100.1"}, d)
            self.assertNotRegex("\n".join(l for l in text.splitlines() if not l.lstrip().startswith(";")), r"(?i)NetworkAddress|NET_MAC", d)
            files = {f["dest"]: f for f in manifest(d)["file"]}
            self.assertEqual(files["$OEM$/NET/IOC3NET/OEMSETUP.INF"]["source"], "drv:ioc3net/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/NET/IOC3NET/IOC3NET.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3net.sys"], d)

    def test_the_addresses_pass_tcpcfg_dlls_unattended_check(self):
        # it rejects an IPAddress or Gateway with a zero octet and a first octet outside 1..223 ("The IPAddress key has an invalid IP address")
        for d in SETS:
            t = dict(ini(d, "winnt.sif")["TCParameters"])
            for key in ("IPAddress", "Gateway"):
                octets = [int(o) for o in t[key].split(".")]
                self.assertEqual(len(octets), 4, (d, key))
                self.assertTrue(1 <= octets[0] < 224 and all(1 <= o < 256 for o in octets[1:]), (d, key, t[key]))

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
        for d in SETS:
            i = tomllib.loads((IP30 / d / "installed.toml").read_text())
            self.assertEqual([(s["name"], s["start"]) for s in i["service"]], [("i8042prt", 4), ("ioc3ser", 1), ("rad1", 1)], d)


if __name__ == "__main__":
    unittest.main()
