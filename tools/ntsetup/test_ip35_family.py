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
    "ip35/setup-origin350-up": ("SGI_IP35", "ioc4", False), "ip35/setup-tezro-up": ("SGI_IP35", "ioc4", False),
    "ip35/setup-tezro-audio-up": ("SGI_IP35", "ioc4", False),
    "ip35/setup-origin350-audio-up": ("SGI_IP35", "ioc4", False),
    "ip35/setup-onyx350-up": ("SGI_IP35", "ioc4", False), "ip35/setup-onyx350-audio-up": ("SGI_IP35", "ioc4", False),
    "ip35/setup-fuel": ("SGI_IP35", "ioc3", False), "ip35/setup-fuel-audio": ("SGI_IP35", "ioc3", False),
}
CHECKS = REPO / "tools/bootcheck/checks"
ALL = sorted(p.parent.relative_to(REPO).as_posix() for p in (REPO / "ip35").glob("setup*/txtsetup.oem"))


def answers(d):
    return mkoem.parse_ini((REPO / d / "winnt.sif").read_text())


def oem(d):
    return mkoem.parse_ini((REPO / d / "txtsetup.oem").read_text())


class Sets(unittest.TestCase):
    def test_every_set_has_the_one_oem_disk_and_a_computer_type_naming_product_and_board(self):
        self.assertGreaterEqual(len(ALL), 9)
        for d in ALL:
            self.assertEqual(oem(d)["disks"]["d1"].split(",")[:2], ['"SGI Windows NT Drivers"', " \\sindows.tag"], d)
            ctype = mkoem.unquote(answers(d)["unattended"]["computertype"].split(",")[0])
            self.assertRegex(ctype, r"^SGI (Origin 300|Origin 350|Tezro|Onyx 350|Fuel) \(IP\d\d\)", d)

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
            self.assertEqual(cid.endswith("_MP"), "Multiprocessor" in ctype, d)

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
        self.assertRegex(block, r'cfg!\(feature = "usb-input"\) \{\s*None\s*\} else if cfg!\(feature = "pic"\) \{\s*Some\(\("IOC4-PS2", "SGI-IOC4-KEYB", "SGI-IOC4M"\)\)')
        self.assertRegex(block, r'cfg!\(feature = "fuel"\) \{\s*Some\(\("IOC3-PS2", "SGI-IOC3-KEYB", "SGI-IOC3M"\)\)')
        self.assertIn("plat.vga = Some(", (REPO / "devarc/src/ip53.rs").read_text())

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


class FuelOptionCard(unittest.TestCase):
    D = "ip35/setup-fuel-isp"

    def test_the_set_names_the_cds_ql10wnt_beside_the_oem_miniport_and_expects_its_service(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / self.D), [])
        self.assertEqual(mkoem.lint(REPO / self.D, cd), [])
        # the description is the CD's [SCSI] entry for ql10wnt (TXTSETUP.SIF), and RETAIL asks for Microsoft's file by it
        drivers = {mkoem.unquote(k): v.strip().upper() for k, v in answers(self.D)["massstoragedrivers"].items()}
        self.assertEqual(drivers, {"sgi isp12160 scsi controller": "OEM", "qlogic pci scsi host adapter": "RETAIL"})
        installed = tomllib.loads((REPO / self.D / "installed.toml").read_text())
        self.assertIn({"name": "ql10wnt", "start": 0, "type": 1}, installed["service"])
        # no file of ours takes the stock driver's name, and the OEM scsi entry is still only the ISP12160's
        files = {f["dest"] for f in mkoem.load(REPO / self.D)[1]["file"]}
        self.assertFalse([n for n in files if "QL10WNT" in n.upper()])
        self.assertEqual(oem(self.D)["scsi"], oem("ip35/setup-fuel")["scsi"])

    def test_the_isp_setup_check_installs_from_it(self):
        check = tomllib.loads((CHECKS / "fuel-isp-setup.toml").read_text())
        self.assertIn("ip35/setup-fuel-isp", check["about"])


class FuelAudio(unittest.TestCase):
    D = "ip35/setup-fuel-audio"

    def test_the_set_is_the_fuel_set_plus_the_ice1724_files_and_command(self):
        fuel, audio = REPO / "ip35/setup-fuel", REPO / self.D
        for f in ("txtsetup.oem", "winnt.sif"):
            self.assertEqual((audio / f).read_text(), (fuel / f).read_text(), f)
        base = (fuel / "cmdlines.txt").read_text().splitlines()
        cmd = (audio / "cmdlines.txt").read_text().splitlines()
        self.assertEqual(cmd[:len(base)], base)
        self.assertIn(r'"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\ICE1724\UNATTEND.INF"', cmd)
        files = {f["source"]: f for f in mkoem.load(audio)[1]["file"]}
        self.assertEqual(files["drv:ice1724/unattend.inf"]["dest"], "$OEM$/ICE1724/UNATTEND.INF")
        self.assertEqual(files["build:ice1724.sys"]["installed"], ["D:/WINNT/system32/drivers/ice1724.sys"])
        self.assertEqual(files["build:ice1724.dll"]["installed"], ["D:/WINNT/system32/ice1724.dll"])
        self.assertIn({"name": "ice1724", "start": 1, "type": 1}, tomllib.loads((audio / "installed.toml").read_text())["service"])
        self.assertNotIn("ice1724", (fuel / "manifest.toml").read_text())

    def test_the_setup_check_installs_from_it_and_the_audio_check_boots_its_disk_with_the_dm8_in_head_e_device_1(self):
        setup = tomllib.loads((CHECKS / "fuel-audio-setup.toml").read_text())
        self.assertIn(self.D, setup["about"])
        self.assertTrue(any("ice1724: ready" in m["re"] for m in setup["marker"]))
        check = tomllib.loads((CHECKS / "fuel-audio.toml").read_text())
        # the driver names the slot it found the card in: device 1 of head E (NT bus 0), the slot QEMU's card is fitted in
        self.assertTrue(any(m["re"] == "ice1724: ICE1724 on PCI bus 00000000" for m in check["marker"]))
        self.assertTrue(any(m["re"] == "ice1724: ICE1724 in slot 00000001" for m in check["marker"]))
        # QEMU's default dm8 variant carries the Revolution 7.1 sub-device and an EEPROM, not the Tezro's AC'97 variant
        self.assertTrue(any(m["re"] == "ice1724: PCI subsystem 36301412" for m in check["marker"]))
        self.assertTrue(any(m["re"] == "ice1724: converters on the GPIO pins" for m in check["marker"]))
        # markers match in order, and the first guest run printed the driver's lines before the keyboard driver's
        for t in (setup, check):
            res = [m["re"] for m in t["marker"]]
            self.assertLess(max(i for i, r in enumerate(res) if r.startswith("ice1724:")), min(i for i, r in enumerate(res) if r.startswith("ioc3kbd:")), t["name"])
        tezro = tomllib.loads((CHECKS / "tezro-audio.toml").read_text())
        self.assertEqual(check["audio"], tezro["audio"])
        self.assertEqual(check["volume"], tezro["volume"])


class Origin350Audio(unittest.TestCase):
    D = "ip35/setup-origin350-audio-up"

    def test_the_set_is_the_uniprocessor_origin350_set_plus_the_ice1724_files_and_command(self):
        up, audio = REPO / "ip35/setup-origin350-up", REPO / self.D
        for f in ("txtsetup.oem", "winnt.sif"):
            self.assertEqual((audio / f).read_text(), (up / f).read_text(), f)
        base = (up / "cmdlines.txt").read_text().splitlines()
        cmd = (audio / "cmdlines.txt").read_text().splitlines()
        self.assertEqual(cmd[:len(base)], base)
        self.assertIn(r'"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\ICE1724\UNATTEND.INF"', cmd)
        files = {f["source"]: f for f in mkoem.load(audio)[1]["file"]}
        self.assertEqual(files["drv:ice1724/unattend.inf"]["dest"], "$OEM$/ICE1724/UNATTEND.INF")
        self.assertEqual(files["build:ice1724.sys"]["installed"], ["D:/WINNT/system32/drivers/ice1724.sys"])
        self.assertEqual(files["build:ice1724.dll"]["installed"], ["D:/WINNT/system32/ice1724.dll"])
        self.assertIn({"name": "ice1724", "start": 1, "type": 1}, tomllib.loads((audio / "installed.toml").read_text())["service"])
        self.assertNotIn("ice1724", (up / "manifest.toml").read_text())

    def test_the_setup_check_installs_from_it_and_the_audio_check_expects_the_dm8_on_head_1_the_models_dm8_variant(self):
        setup = tomllib.loads((CHECKS / "origin350-audio-up-setup.toml").read_text())
        self.assertIn(self.D, setup["about"])
        self.assertTrue(any("ice1724: ready" in m["re"] for m in setup["marker"]))
        check = tomllib.loads((CHECKS / "origin350-audio.toml").read_text())
        # head 1 is NT bus 1 (the HAL's platform table), and head 0 has no free slot beside the bench card
        res = [m["re"] for m in check["marker"]]
        for want in ("ice1724: ICE1724 on PCI bus 00000001", "ice1724: ICE1724 in slot 00000001", "ice1724: PCI subsystem 36301412",
                     "ice1724: configuration from the EEPROM", "ice1724: converters on the GPIO pins"):
            self.assertIn(want, res)
        # markers match in order: the stage's listing of the card, then the driver's lines before the keyboard driver's
        stage = next(i for i, r in enumerate(res) if r.startswith("PIC head 1 device 1: 1412:1724"))
        self.assertLess(max(i for i, r in enumerate(res) if r.startswith("PIC head 0 device ")), stage)
        self.assertLess(stage, min(i for i, r in enumerate(res) if r.startswith("ice1724:")))
        for t in (setup, check):
            res = [m["re"] for m in t["marker"]]
            self.assertLess(max(i for i, r in enumerate(res) if r.startswith("ice1724:")), min(i for i, r in enumerate(res) if r.startswith("ioc4kbd:")), t["name"])
        tezro = tomllib.loads((CHECKS / "tezro-audio.toml").read_text())
        self.assertEqual(check["audio"], tezro["audio"])
        self.assertEqual(check["volume"], tezro["volume"])


class Onyx350Audio(unittest.TestCase):
    D = "ip35/setup-onyx350-audio-up"

    def test_the_set_is_the_onyx350_uniprocessor_set_plus_the_ice1724_files_and_command(self):
        up, audio = REPO / "ip35/setup-onyx350-up", REPO / self.D
        for f in ("txtsetup.oem", "winnt.sif"):
            self.assertEqual((audio / f).read_text(), (up / f).read_text(), f)
        base = (up / "cmdlines.txt").read_text().splitlines()
        cmd = (audio / "cmdlines.txt").read_text().splitlines()
        self.assertEqual(cmd[:len(base)], base)
        self.assertIn(r'"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\ICE1724\UNATTEND.INF"', cmd)
        files = {f["source"]: f for f in mkoem.load(audio)[1]["file"]}
        self.assertEqual(files["drv:ice1724/unattend.inf"]["dest"], "$OEM$/ICE1724/UNATTEND.INF")
        self.assertEqual(files["build:ice1724.sys"]["installed"], ["D:/WINNT/system32/drivers/ice1724.sys"])
        self.assertEqual(files["build:ice1724.dll"]["installed"], ["D:/WINNT/system32/ice1724.dll"])
        self.assertIn({"name": "ice1724", "start": 1, "type": 1}, tomllib.loads((audio / "installed.toml").read_text())["service"])
        self.assertNotIn("ice1724", (up / "manifest.toml").read_text())

    def test_the_setup_check_installs_from_it_and_the_audio_check_expects_the_dm8_on_head_1_the_models_dm8_variant(self):
        setup = tomllib.loads((CHECKS / "onyx350-audio-up-setup.toml").read_text())
        self.assertIn(self.D, setup["about"])
        check = tomllib.loads((CHECKS / "onyx350-audio.toml").read_text())
        # head 1 is NT bus 1 (the HAL's platform table); the stage lists the card at device 1, beside the bench card at device 2
        res = [m["re"] for m in check["marker"]]
        for want in ("PIC head 1 device 1: 1412:1724 class 040100", "ice1724: ICE1724 in slot 00000001", "ice1724: PCI subsystem 36301412",
                     "ice1724: configuration from the EEPROM", "ice1724: converters on the GPIO pins"):
            self.assertIn(want, res)
        # markers match in order: the stage's listing of the card, then the driver's lines before the keyboard driver's (group Base before Keyboard Port)
        stage = res.index("PIC head 1 device 1: 1412:1724 class 040100")
        self.assertLess(max(i for i, r in enumerate(res) if r.startswith("PIC head 0 device ")), stage)
        self.assertLess(stage, min(i for i, r in enumerate(res) if r.startswith("ice1724:")))
        for t in (setup, check):
            res = [m["re"] for m in t["marker"]]
            self.assertIn("ice1724: ready", res, t["name"])
            self.assertLess(max(i for i, r in enumerate(res) if r.startswith("ice1724:")), min(i for i, r in enumerate(res) if r.startswith("ioc4kbd:")), t["name"])
        tezro = tomllib.loads((CHECKS / "tezro-audio.toml").read_text())
        self.assertEqual(check["audio"], tezro["audio"])
        self.assertEqual(check["volume"], tezro["volume"])


PIC = [d for d, (_, chip, _) in DIRS.items() if chip == "ioc4"]


class PicNetworkAndSerial(unittest.TestCase):
    def test_the_adapter_is_the_bcm5701_on_pci_bus_0_from_the_oem_net_folder(self):
        for d in PIC:
            s = answers(d)
            adapters = s[s["network"]["installadapters"].lower()]
            self.assertEqual(adapters, {"bcm570x": "BCMNetParams, \\$OEM$\\NET\\BCM570X"}, d)
            self.assertEqual(s["bcmnetparams"], {"!autonetinterfacetype": "5", "!autonetbusnumber": "0"}, d)
            self.assertEqual(s[s["network"]["installprotocols"].lower()], {"tc": "TCParameters"}, d)
            self.assertEqual(s["tcparameters"], {"dhcp": "no", "ipaddress": "198.51.100.2", "subnet": "255.255.255.0", "gateway": "198.51.100.1"}, d)

    def test_no_station_address_is_written(self):
        for d in PIC:
            keys = [l for l in (REPO / d / "winnt.sif").read_text().splitlines() if not l.lstrip().startswith(";")]
            self.assertNotRegex("\n".join(keys), r"(?i)NetworkAddress|NET_MAC", d)

    def test_the_answer_files_option_is_the_one_the_adapter_inf_offers(self):
        options = re.search(r"(?ims)^\[Options\]\s*\n(.*?)^\[", (REPO / "drivers/bcm570x/oemsetup.inf").read_text()).group(1).split()
        self.assertEqual(options, ["bcm570x"])

    def test_the_serial_inf_runs_from_cmdlines_and_the_manifest_hashes_both_drivers(self):
        for d in PIC:
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/NET/BCM570X/OEMSETUP.INF"]["source"], "drv:bcm570x/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/NET/BCM570X/BCM570X.SYS"]["installed"], ["D:/WINNT/system32/drivers/bcm570x.sys"], d)
            self.assertEqual(files["$OEM$/IOC4SER/OEMSETUP.INF"]["source"], "drv:ioc4ser/oemsetup.inf", d)
            self.assertEqual(files["$OEM$/IOC4SER/IOC4SER.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc4ser.sys"], d)
            self.assertIn(r"InstallHinfSection DefaultInstall 128 .\IOC4SER\OEMSETUP.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            installed = tomllib.loads((REPO / d / "installed.toml").read_text())
            self.assertIn({"name": "ioc4ser", "start": 1, "type": 1}, installed["service"], d)

    def test_the_serial_inf_leaves_stock_serial_running(self):
        inf = (REPO / "drivers/ioc4ser/oemsetup.inf").read_text()
        default = re.search(r"(?ims)^\[DefaultInstall\]\s*\n(.*?)^\[", inf).group(1)
        self.assertNotIn("Stock.Disable", default)


USB = "ip35/setup-origin300-usb"


class Origin300Usb(unittest.TestCase):
    """The Origin 300 with no Cad Duo: the IO-8's OpenHCI controller is the input, under usbohci.sys's own service, and ioc3ser.sys is the COM port."""

    def test_it_lints_clean_against_the_cd_and_names_the_multiprocessor_kernel(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / USB), [])
        self.assertEqual(mkoem.lint(REPO / USB, cd), [])
        self.assertEqual(oem(USB)["defaults"]["computer"], "SGI_IP35_MP")
        self.assertEqual(oem(USB)["disks"]["d1"].split(",")[0], '"SGI Windows NT Drivers"')

    def test_usbohci_installs_as_its_own_keyboard_service_and_never_as_i8042prt(self):
        m = mkoem.load(REPO / USB)[1]
        [drv] = m["driver"]
        self.assertEqual((drv["name"], drv["sys"], drv["group"], drv["start"], drv["type"]), ("usbohci", "build:usbohci.sys", "Keyboard Port", 1, 1))
        self.assertEqual((drv["identifier"], drv["pointer_identifier"]), ("SGI-USB-KEYB", "SGI-USBM"))
        self.assertIn('Services\\usbohci","Group",0,"Keyboard Port"', (REPO / USB / "inf/kbdport.inf").read_text())
        self.assertFalse([f for f in m["file"] if "I8042PRT" in f["dest"].upper()])

    def test_the_extended_cd_file_maps_the_usb_nodes_and_loads_the_driver(self):
        text = sifedit.extended(SYNTH_SIF.encode("latin-1"), mkoem.load(REPO / USB)[1]["driver"]).decode("latin-1")
        for line in ("usbohci = SGI-USB-KEYB", 'usbptr = "SGI-USBM"', "usbohci = usbohci.sys,4"):
            self.assertIn(line, text.splitlines())

    def test_the_serial_driver_installs_from_cmdlines_under_its_own_service(self):
        files = {f["dest"]: f for f in mkoem.load(REPO / USB)[1]["file"]}
        self.assertEqual(files["$OEM$/IOC3SER/OEMSETUP.INF"]["source"], "drv:ioc3ser/oemsetup.inf")
        self.assertEqual(files["$OEM$/IOC3SER/IOC3SER.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3ser.sys"])
        self.assertIn(r"InstallHinfSection DefaultInstall 128 .\IOC3SER\OEMSETUP.INF", (REPO / USB / "cmdlines.txt").read_text())
        installed = tomllib.loads((REPO / USB / "installed.toml").read_text())
        for name in ("usbohci", "ioc3ser"):
            self.assertIn({"name": name, "start": 1, "type": 1}, installed["service"])

    def test_the_setup_check_markers_name_the_kernel_and_the_usb_driver(self):
        check = tomllib.loads((CHECKS / "origin300-usb-setup.toml").read_text())
        markers = [m["re"] for m in check["marker"]]
        self.assertIn("usbohci: ready", markers)
        self.assertFalse([m for m in markers if "ioc3kbd" in m or "IOC3 card" in m])
        self.assertTrue(any(m.startswith("2 System Processors") for m in markers))


ONYX_USB = "ip35/setup-onyx350-usb"


class Onyx350Usb(unittest.TestCase):
    """The Onyx 350 with the USB card as its input: usbohci.sys takes the card's OpenHCI functions and usbehci.sys its EHCI function, after usbohci."""

    def test_it_lints_clean_against_the_cd_and_names_the_uniprocessor_kernel_on_the_one_oem_disk(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / ONYX_USB), [])
        self.assertEqual(mkoem.lint(REPO / ONYX_USB, cd), [])
        self.assertEqual(oem(ONYX_USB)["defaults"]["computer"], "SGI_IP35")
        self.assertEqual(oem(ONYX_USB)["disks"]["d1"].split(",")[0], '"SGI Windows NT Drivers"')

    def test_usbohci_maps_the_stages_usb_nodes_and_ioc4kbd_is_not_installed(self):
        m = mkoem.load(REPO / ONYX_USB)[1]
        [drv] = m["driver"]
        self.assertEqual((drv["name"], drv["identifier"], drv["pointer_identifier"], drv["group"]), ("usbohci", "SGI-USB-KEYB", "SGI-USBM", "Pointer Port"))
        self.assertFalse([f for f in m["file"] if "IOC4KBD" in f["dest"].upper() or "I8042PRT" in f["dest"].upper()])
        self.assertFalse((REPO / ONYX_USB / "inf/kbdport.inf").exists(), "text mode already gives usbohci the Pointer Port group")

    def test_usbehci_loads_in_a_later_group_than_usbohci_and_before_the_class_drivers(self):
        # the I/O manager starts system drivers by their group's place in ServiceGroupOrder and ignores DependOnService (oem-driver-install.md)
        order = ["Base", "Pointer Port", "Keyboard Port", "Pointer Class", "Keyboard Class"]
        [drv] = mkoem.load(REPO / ONYX_USB)[1]["driver"]
        group = re.search(r"LoadOrderGroup\s*=\s*(.+)", (REPO / "drivers/usbehci/oemsetup.inf").read_text()).group(1).strip()
        self.assertLess(order.index(drv["group"]), order.index(group))
        self.assertLess(order.index(group), order.index("Pointer Class"))

    def test_usbehci_installs_from_an_inf_as_its_own_service(self):
        files = {f["dest"]: f for f in mkoem.load(REPO / ONYX_USB)[1]["file"]}
        self.assertEqual(files["$OEM$/USBEHCI/OEMSETUP.INF"]["source"], "drv:usbehci/oemsetup.inf")
        self.assertEqual(files["$OEM$/USBEHCI/USBEHCI.SYS"]["installed"], ["D:/WINNT/system32/drivers/usbehci.sys"])
        self.assertIn(r"InstallHinfSection DefaultInstall 128 .\USBEHCI\OEMSETUP.INF", (REPO / ONYX_USB / "cmdlines.txt").read_text())
        inf = (REPO / "drivers/usbehci/oemsetup.inf").read_text()
        self.assertNotIn("DependOnService", inf)
        self.assertRegex(inf, r"AddService\s*=\s*usbehci,")
        installed = tomllib.loads((REPO / ONYX_USB / "installed.toml").read_text())
        for name in ("usbohci", "usbehci"):
            self.assertIn({"name": name, "start": 1, "type": 1}, installed["service"])

    def test_the_keyboard_class_connects_both_port_pairs_to_one_class_device(self):
        # stock Kbdclass makes one class device per port (ConnectMultiplePorts 0) and the Windows subsystem reads only KeyboardClass0, usbohci's emptied port
        inf = (REPO / "drivers/usbehci/oemsetup.inf").read_text()
        self.assertRegex(inf, r"(?m)^AddReg\s*=\s*Ehci\.ClassPorts\b")
        self.assertRegex(inf, r'(?mi)^HKLM,"System\\CurrentControlSet\\Services\\Kbdclass\\Parameters",ConnectMultiplePorts,0x00010001,1\s*$')
        installed = tomllib.loads((REPO / ONYX_USB / "installed.toml").read_text())
        self.assertIn(("\\ControlSet001\\Services\\Kbdclass\\Parameters", "ConnectMultiplePorts", "dword:00000001"),
                      [(v["key"], v["name"], v["expect"]) for v in installed["value"]])
        facts = [(f["key"], f["name"]) for f in tomllib.loads((CHECKS / "onyx350-usb.toml").read_text())["fact"] if "key" in f]
        for service in ("Kbdclass", "mouclass"):
            self.assertIn((f"HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\{service}\\Parameters", "ConnectMultiplePorts"), facts)

    def test_the_setup_check_and_the_desktop_check_name_the_usb_driver_not_the_ps2_one(self):
        for name in ("onyx350-usb-setup", "onyx350-usb"):
            markers = [m["re"] for m in tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            self.assertIn("usbohci: ready", markers, name)
            self.assertFalse([m for m in markers if "ioc4kbd" in m], name)
        self.assertTrue(any(m.startswith("1 System Processor") for m in markers))


ORIGIN_USB = "ip35/setup-origin350-usb"


class Origin350Usb(unittest.TestCase):
    """The Origin 350 with an optional NEC USB card as its input: origin350-up-setup's answers with usbohci.sys, which takes the card's OpenHCI functions and leaves the EHCI function alone."""

    def test_it_lints_clean_against_the_cd_and_keeps_the_origin_350_up_answers_and_names(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / ORIGIN_USB), [])
        self.assertEqual(mkoem.lint(REPO / ORIGIN_USB, cd), [])
        for f in ("winnt.sif", "txtsetup.oem"):
            self.assertEqual((REPO / ORIGIN_USB / f).read_text().splitlines()[1:], (REPO / "ip35/setup-origin350-up" / f).read_text().splitlines()[1:], f)
        self.assertEqual(oem(ORIGIN_USB)["computer"], oem("ip35/setup-origin350-up")["computer"])
        self.assertEqual(oem(ORIGIN_USB)["scsi"], oem("ip35/setup-origin350-up")["scsi"])

    def test_usbohci_alone_maps_the_stages_usb_nodes_and_neither_the_ps2_driver_nor_usbehci_is_installed(self):
        # usbehci would take the ports from the OpenHCI functions, and no key reaches NT through it on this board (origin350-usb)
        m = mkoem.load(REPO / ORIGIN_USB)[1]
        [drv] = m["driver"]
        self.assertEqual((drv["name"], drv["identifier"], drv["pointer_identifier"], drv["group"]), ("usbohci", "SGI-USB-KEYB", "SGI-USBM", "Pointer Port"))
        self.assertFalse([f for f in m["file"] if any(n in f["dest"].upper() for n in ("IOC4KBD", "I8042PRT", "USBEHCI"))])
        self.assertNotIn("usbehci", (REPO / ORIGIN_USB / "cmdlines.txt").read_text().lower())
        self.assertNotIn("usbehci", [s["name"] for s in tomllib.loads((REPO / ORIGIN_USB / "installed.toml").read_text())["service"]])

    def test_the_setup_check_and_the_desktop_check_name_the_usb_driver_not_the_ps2_one(self):
        for name in ("origin350-usb-setup", "origin350-usb"):
            markers = [m["re"] for m in tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            for want in ("usbohci: ready", "PIC head 0 device 2: 1033:0035 class 0c0310", r"1 System Processor \["):
                self.assertIn(want, markers, name)
            self.assertFalse([m for m in markers if "ioc4kbd" in m or "usbehci" in m], name)
        markers = [m["re"] for m in tomllib.loads((CHECKS / "origin350-usb-setup.toml").read_text())["marker"]]
        self.assertIn(r"Setup is loading files \(SGI Origin 350 \(IP53\)\)", markers)


class TezroUsb(unittest.TestCase):
    """The Tezro with a NEC USB card as its input: tezro-up-setup's answers with usbohci.sys, which takes the card's OpenHCI functions and leaves the EHCI function alone."""
    D = "ip35/setup-tezro-usb"

    def test_it_lints_clean_against_the_cd_and_keeps_tezro_ups_answers_and_names_the_tezro_hal(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / self.D), [])
        self.assertEqual(mkoem.lint(REPO / self.D, cd), [])
        self.assertEqual((REPO / self.D / "winnt.sif").read_text(), (REPO / "ip35/setup-tezro-up/winnt.sif").read_text())
        self.assertEqual(oem(self.D)["scsi"], oem("ip35/setup-tezro-up")["scsi"])
        self.assertEqual(oem(self.D)["defaults"]["computer"], "SGI_IP35")
        self.assertIn('"SGI Tezro (IP53)"', (REPO / self.D / "txtsetup.oem").read_text())

    def test_usbohci_alone_maps_the_stages_usb_nodes_and_neither_the_ps2_driver_nor_usbehci_is_installed(self):
        # usbehci would take the ports from the OpenHCI functions, and no key reaches NT through it (origin350-usb, tezro-usb)
        m = mkoem.load(REPO / self.D)[1]
        [drv] = m["driver"]
        self.assertEqual((drv["name"], drv["identifier"], drv["pointer_identifier"], drv["group"]), ("usbohci", "SGI-USB-KEYB", "SGI-USBM", "Pointer Port"))
        self.assertFalse([f for f in m["file"] if any(n in f["dest"].upper() for n in ("IOC4KBD", "I8042PRT", "USBEHCI"))])
        self.assertNotIn("usbehci", (REPO / self.D / "cmdlines.txt").read_text().lower())
        installed = tomllib.loads((REPO / self.D / "installed.toml").read_text())
        self.assertIn({"name": "usbohci", "start": 1, "type": 1}, installed["service"])
        self.assertNotIn("usbehci", [s["name"] for s in installed["service"]])
        self.assertNotIn("ioc4kbd", [s["name"] for s in installed["service"]])
        self.assertIn("$OEM$/IOC4SER/IOC4SER.SYS", {f["dest"] for f in m["file"]})

    def test_both_checks_name_the_usb_driver_not_the_ps2_one_and_tezro_usb_checks_the_card_in_head_1(self):
        for name in ("tezro-usb-setup", "tezro-usb"):
            markers = [m["re"] for m in tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            for want in ("usbohci: ready", "PIC head 1 device 3: 1033:0035 class 0c0310", r"1 System Processor \["):
                self.assertIn(want, markers, name)
            self.assertFalse([m for m in markers if "ioc4kbd" in m or "usbehci" in m or "ice1724" in m], name)
        setup = tomllib.loads((CHECKS / "tezro-usb-setup.toml").read_text())
        self.assertIn(self.D, setup["about"])
        markers = [m["re"] for m in tomllib.loads((CHECKS / "tezro-usb.toml").read_text())["marker"]]
        # device 3 of head 1 is NT slot 3 on bus 1; function 2 is slot 3 | 2 << 5; the stage's BARs are 0x10600000 + 0x4000 * device + 0x1000 * function
        for want in ("usbohci: EHCI function at slot 00000043", "usbohci: bus address 1060c000", "usbohci: bus address 1060d000", "usbohci: HID boot interfaces 00000002"):
            self.assertIn(want, markers)


class FuelUsb(unittest.TestCase):
    """The Fuel with the USB controller as its input: fuel-setup's set with usbohci.sys in place of ioc3kbd.sys."""
    D = "ip35/setup-fuel-usb"

    def test_it_lints_clean_against_the_cd_and_keeps_fuel_setups_answers_and_scsi_entry(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.assertEqual(mkoem.lint(REPO / self.D), [])
        self.assertEqual(mkoem.lint(REPO / self.D, cd), [])
        fuel = REPO / "ip35/setup-fuel"
        for f in ("winnt.sif", "cmdlines.txt"):
            self.assertEqual((REPO / self.D / f).read_text(), (fuel / f).read_text(), f)
        self.assertEqual(oem(self.D)["scsi"], oem("ip35/setup-fuel")["scsi"])
        self.assertEqual(oem(self.D)["defaults"]["computer"], "SGI_IP35")

    def test_usbohci_maps_the_stages_usb_nodes_and_the_ps2_driver_is_not_installed(self):
        m = mkoem.load(REPO / self.D)[1]
        [drv] = m["driver"]
        self.assertEqual((drv["name"], drv["identifier"], drv["pointer_identifier"], drv["group"]), ("usbohci", "SGI-USB-KEYB", "SGI-USBM", "Keyboard Port"))
        self.assertFalse([f for f in m["file"] if "IOC3KBD" in f["dest"].upper() or "I8042PRT" in f["dest"].upper() or f["source"] == "build:ioc3kbd.sys"])
        self.assertIn('Services\\usbohci","Group",0,"Keyboard Port"', (REPO / self.D / "inf/kbdport.inf").read_text())
        self.assertNotIn("ioc3kbd", (REPO / self.D / "inf/kbdport.inf").read_text())
        installed = tomllib.loads((REPO / self.D / "installed.toml").read_text())
        self.assertIn({"name": "usbohci", "start": 1, "type": 1}, installed["service"])
        self.assertNotIn("ioc3kbd", [s["name"] for s in installed["service"]])

    def test_the_serial_driver_stays_and_the_network_adapter_is_the_ioc3s(self):
        files = {f["dest"] for f in mkoem.load(REPO / self.D)[1]["file"]}
        self.assertIn("$OEM$/IOC3SER/IOC3SER.SYS", files)
        self.assertIn("$OEM$/NET/IOC3NET/IOC3NET.SYS", files)

    def test_both_checks_name_the_usb_driver_not_the_ps2_one_and_fuel_usb_checks_the_enumeration(self):
        for name in ("fuel-usb-setup", "fuel-usb"):
            markers = [m["re"] for m in tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            self.assertIn("usbohci: ready", markers, name)
            self.assertFalse([m for m in markers if "ioc3kbd" in m or "ice1724" in m], name)
            self.assertIn("1 System Processor \\[", " ".join(markers), name)
        setup = tomllib.loads((CHECKS / "fuel-usb-setup.toml").read_text())
        self.assertIn(self.D, setup["about"])
        markers = [m["re"] for m in tomllib.loads((CHECKS / "fuel-usb.toml").read_text())["marker"]]
        # head F device 5 is NT slot 5 on bus 1; the stage gives it BAR0 at 0x10100000; the model's two ports carry QEMU's keyboard and mouse
        for want in ("usbohci: controller at slot 00000005", "usbohci: bus address 10100000", "usbohci: root hub ports 00000002", "usbohci: HID boot interfaces 00000002"):
            self.assertIn(want, markers)


class FuelSerial(unittest.TestCase):
    def test_the_fuels_ioc3_serial_port_installs_under_ioc3ser_from_cmdlines(self):
        d = "ip35/setup-fuel"
        files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
        self.assertEqual(files["$OEM$/IOC3SER/OEMSETUP.INF"]["source"], "drv:ioc3ser/oemsetup.inf")
        self.assertEqual(files["$OEM$/IOC3SER/IOC3SER.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3ser.sys"])
        self.assertIn(r"InstallHinfSection DefaultInstall 128 .\IOC3SER\OEMSETUP.INF", (REPO / d / "cmdlines.txt").read_text())
        self.assertIn({"name": "ioc3ser", "start": 1, "type": 1}, tomllib.loads((REPO / d / "installed.toml").read_text())["service"])


VPRO = ["ip35/setup-fuel-vpro", "ip35/setup-tezro-vpro-up", "ip35/setup-onyx350-vpro-up"]


class Vpro(unittest.TestCase):
    """The V12 as an OEM display entry on the family's one OEM disk, and its OpenGL driver registered from an INF."""

    def test_the_sets_lint_clean_against_the_cd(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d in VPRO:
            self.assertEqual(mkoem.lint(REPO / d), [], d)
            self.assertEqual(mkoem.lint(REPO / d, cd), [], d)

    def test_the_display_is_an_oem_entry_on_the_one_oem_disk_under_its_own_names(self):
        for d in VPRO:
            setup, sif = oem(d), answers(d)
            self.assertEqual(list(setup["disks"]), ["d1"], d)
            self.assertEqual(setup["defaults"]["display"], "ODSY", d)
            self.assertEqual(setup["files.display.odsy"], {"driver": "d1, odsy.sys, odsy", "dll": "d1, odsy.dll"}, d)
            [(desc, how)] = sif["displaydrivers"].items()
            self.assertEqual((mkoem.unquote(desc), how.strip().upper()), ("sgi vpro (odyssey)", "OEM"), d)
            self.assertEqual(mkoem.unquote(desc), mkoem.unquote(setup["display"]["odsy"]).lower(), d)
            self.assertEqual((sif["display"]["bitsperpel"], sif["display"]["xresolution"], sif["display"]["yresolution"]), ("32", "1280", "1024"), d)

    def test_the_stages_display_identifier_maps_to_the_driver_and_the_cds_files_are_untouched(self):
        for d in VPRO:
            [drv] = [x for x in mkoem.load(REPO / d)[1]["driver"] if x["class"] == "display"]
            self.assertEqual((drv["name"], drv["identifier"], drv["group"], drv["sys"], drv["dll"]), ("odsy", "SGI-ODSY", "Video", "build:odsy.sys", "build:odsy.dll"), d)
            text = sifedit.extended(SYNTH_SIF.encode("latin-1"), [drv]).decode("latin-1")
            for line in ("odsy = *SGI-ODSY", "odsy = odsy.sys", "odsy.dll,2"):
                self.assertIn(line, text.splitlines(), d)

    def test_the_icd_is_registered_from_an_inf_run_by_cmdlines(self):
        for d in VPRO:
            self.assertIn('"odsy",0,"odsygl"', (REPO / d / "inf/opengl.inf").read_text(), d)
            self.assertIn(r"InstallHinfSection DefaultInstall 128 .\OPENGL.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/$$/SYSTEM32/ODSYGL.DLL"]["installed"], ["D:/WINNT/system32/odsygl.dll"], d)

    def test_the_vpro_family_tag_matches_the_applets_disk(self):
        inf = (REPO / "drivers/odsy/oemsetup.inf").read_text()
        self.assertIn("TAGFILE = sgiodsy", inf)


KONA_SET = "ip35/setup-onyx350-kona-up"


class Kona(unittest.TestCase):
    """The Onyx 350's InfiniteReality4 pipe as an OEM display entry on the family's one OEM disk, over the uniprocessor set's other drivers."""

    def test_the_set_lints_clean_against_the_cd(self):
        self.assertEqual(mkoem.lint(REPO / KONA_SET), [])
        self.assertEqual(mkoem.lint(REPO / KONA_SET, mkoem.Cd(CD_PATHS, SYNTH_SIF)), [])

    def test_the_display_is_an_oem_entry_on_the_one_oem_disk_at_the_pipes_mode(self):
        setup, sif = oem(KONA_SET), answers(KONA_SET)
        self.assertEqual(list(setup["disks"]), ["d1"])
        self.assertEqual((setup["defaults"]["display"], setup["defaults"]["computer"]), ("KONA", "SGI_IP35"))
        self.assertEqual(setup["files.display.kona"], {"driver": "d1, kona.sys, kona", "dll": "d1, kona.dll"})
        [(desc, how)] = sif["displaydrivers"].items()
        self.assertEqual((mkoem.unquote(desc), how.strip().upper()), ("sgi infinitereality (onyx 350)", "OEM"))
        self.assertEqual(mkoem.unquote(desc), mkoem.unquote(setup["display"]["kona"]).lower())
        self.assertEqual((sif["display"]["bitsperpel"], sif["display"]["xresolution"], sif["display"]["yresolution"]), ("32", "1280", "1024"))

    def test_the_stages_display_identifier_maps_to_the_driver_and_the_set_is_the_uniprocessor_onyx_350s_otherwise(self):
        [drv] = [x for x in mkoem.load(REPO / KONA_SET)[1]["driver"] if x["class"] == "display"]
        self.assertEqual((drv["name"], drv["identifier"], drv["group"], drv["sys"], drv["dll"]), ("kona", "SGI-KONA", "Video", "build:kona.sys", "build:kona.dll"))
        text = sifedit.extended(SYNTH_SIF.encode("latin-1"), [drv]).decode("latin-1")
        for line in ("kona = *SGI-KONA", "kona = kona.sys", "kona.dll,2"):
            self.assertIn(line, text.splitlines())
        base = oem("ip35/setup-onyx350-up")
        self.assertEqual(oem(KONA_SET)["files.computer.sgi_ip35"], base["files.computer.sgi_ip35"])
        self.assertEqual(oem(KONA_SET)["files.scsi.ql12160"], base["files.scsi.ql12160"])


class IocNet(unittest.TestCase):
    def test_the_ioc3_sets_install_ioc3net_on_the_onboard_head_f_bus(self):
        # the IOC3 sits on head F, PCI bus 1; the INF's own default is bus 0
        for d in ("ip35/setup-fuel", "ip35/setup-origin300-usb"):
            a = answers(d)
            self.assertEqual(a["network"]["installadapters"], "IOC3Adapters", d)
            self.assertEqual(a["ioc3netparams"]["!autonetbusnumber"], "1", d)
            self.assertEqual(a["ioc3netparams"]["!autonetinterfacetype"], "5", d)
            self.assertNotIn("networkaddress", {k.lower() for sec in a.values() for k in sec}, d)
            files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
            self.assertEqual(files["$OEM$/NET/IOC3NET/IOC3NET.SYS"]["installed"], ["D:/WINNT/system32/drivers/ioc3net.sys"], d)

    def test_ioc3net_s_parameters_end_with_the_bus_the_answer_file_names(self):
        # Setup sets no !AutoNet variable for an adapter INF, so the INF's own override never ran. What reaches the registry is the INF's defaults, then every
        # key of the answer's section, which UTILITY.INF's AddDefaultNetCardParameters writes over them (guest FACTS.TXT: both !AutoNet keys appear as values).
        inf = (REPO / "drivers/ioc3net/oemsetup.inf").read_text()
        got = {k: int(re.search(rf"^{k}Default\s*=\s*(\d+)", inf, re.M)[1]) for k in ("BusType", "BusNumber")}
        for d in ("ip35/setup-fuel", "ip35/setup-fuel-isp", "ip35/setup-fuel-audio", "ip35/setup-fuel-usb", "ip35/setup-origin300-usb", "ip35/setup-origin300-usb-up"):
            params = {k.lower(): v for k, v in answers(d)["ioc3netparams"].items()}
            self.assertEqual(int(params.get("busnumber", got["BusNumber"])), 1, d)
            self.assertEqual(int(params.get("bustype", got["BusType"])), 5, d)


class Built(Tree):
    def test_the_built_tree_holds_the_hal_the_miniport_and_our_keyboard_and_no_stock_name(self):
        cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        for d, (_, chip, _) in DIRS.items():
            names = {"hal", "ql12160.sys", f"{chip}kbd.sys"} | ({"bcm570x.sys", "ioc4ser.sys"} if chip == "ioc4" else {"ioc3ser.sys", "ioc3net.sys"})
            audio = d.endswith(("-audio-up", "-audio"))
            names |= {"ice1724.sys", "ice1724.dll"} if audio else set()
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
            if chip == "ioc4":
                for want in ("$OEM$/NET/BCM570X/OEMSETUP.INF", "$OEM$/NET/BCM570X/BCM570X.SYS", "$OEM$/IOC4SER/OEMSETUP.INF", "$OEM$/IOC4SER/IOC4SER.SYS"):
                    self.assertIn(want, got, d)
            else:
                for want in ("$OEM$/NET/IOC3NET/OEMSETUP.INF", "$OEM$/NET/IOC3NET/IOC3NET.SYS"):
                    self.assertIn(want, got, d)
            self.assertNotIn("MIPS/I8042PRT.SYS", got, d)
            for want in ("$OEM$/ICE1724/UNATTEND.INF", "$OEM$/ICE1724/ICE1724.SYS", "$OEM$/ICE1724/ICE1724.DLL"):
                self.assertEqual(want in got, audio, (d, want))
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
            count = 1 if "fuel" in name or "-up-" in name else (4 if server else 2)
            self.assertTrue(any(m.startswith(f"{count} System Processor") for m in markers), name)


if __name__ == "__main__":
    unittest.main()
