"""The O2's depth and Server answer directories differ from ip32/setup only in what their name says.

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
IP32 = HERE.parent
REPO = IP32.parent
NTSETUP = REPO / "tools" / "ntsetup"
sys.path.insert(0, str(NTSETUP))
_loader = importlib.machinery.SourceFileLoader("mkoem", str(NTSETUP / "mkoem"))
mkoem = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkoem", _loader))
_loader.exec_module(mkoem)
from test_sifedit import SIF  # noqa: E402

CD = mkoem.Cd(["MIPS/SETUPLDR", "MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/KBDUS.DLL", "MIPS/TXTSETUP.SIF"], SIF)
VARIANTS = {"setup-16": 16, "setup-32": 32, "setup-server": 8}
SHARED = ("cmdlines.txt", "manifest.toml", "txtsetup.oem", "inf/kbdport.inf", "inf/opengl.inf", "inf/poweroff.inf")


def sif(d):
    """winnt.sif as {section: {key: value}}, comments dropped."""
    out, sec = {}, None
    for line in (d / "winnt.sif").read_text().splitlines():
        line = line.strip()
        if not line or line.startswith(";"):
            continue
        if line.startswith("["):
            sec = out.setdefault(line.strip("[]"), {})
        else:
            k, _, v = line.partition("=")
            sec[k.strip()] = v.strip()
    return out


BASE = sif(HERE)


def without_welcome(f, data):
    """A variant's cmdlines.txt or manifest.toml minus the Welcome-box INF's lines."""
    if f == "cmdlines.txt":
        return b"".join(l for l in data.splitlines(True) if b"WELCOME.INF" not in l)
    if f == "manifest.toml":
        return re.sub(rb'\n(#[^\n]*\n)?\[\[file\]\]\ndest = "\$OEM\$/WELCOME.INF"\nsource = "inf/welcome.inf"\n', b"", data)
    return data


def diff(a, b):
    """(section, key): (a's value, b's value) wherever the two answer files disagree."""
    out = {}
    for s in a.keys() | b.keys():
        for k in a.get(s, {}).keys() | b.get(s, {}).keys():
            x, y = a.get(s, {}).get(k), b.get(s, {}).get(k)
            if x != y:
                out[(s, k)] = (x, y)
    return out


class Variants(unittest.TestCase):
    def test_each_directory_lints_clean_against_the_cd(self):
        for name in VARIANTS:
            with self.subTest(name):
                self.assertEqual(mkoem.lint(IP32 / name, CD), [])

    def test_the_shared_files_are_ip32_setup_byte_for_byte(self):
        for name in VARIANTS:
            for f in SHARED:
                with self.subTest(name=name, file=f):
                    self.assertEqual(without_welcome(f, (IP32 / name / f).read_bytes()), (HERE / f).read_bytes())

    def test_only_the_scene_depth_trees_turn_the_welcome_box_off(self):
        # ip32/setup keeps the box for the pointer test (o2-prom-desktop clicks Next Tip in it) and o2-setup closes it by key;
        # the 16 and 32 bit trees have no pointer test; the Server tree has no scene check
        for name, off in (("setup-16", True), ("setup-32", True), ("setup-server", False)):
            with self.subTest(name=name):
                self.assertEqual((IP32 / name / "inf/welcome.inf").exists(), off)
                self.assertEqual(b"WELCOME.INF" in (IP32 / name / "cmdlines.txt").read_bytes().upper(), off)
        self.assertFalse((HERE / "inf/welcome.inf").exists())
        self.assertNotIn(b"WELCOME", (HERE / "cmdlines.txt").read_bytes().upper())

    def test_depth_variants_change_only_the_depth(self):
        for name, bits in (("setup-16", 16), ("setup-32", 32)):
            with self.subTest(name):
                self.assertEqual(diff(BASE, sif(IP32 / name)), {("Display", "BitsPerPel"): ("8", str(bits))})

    def test_depths_are_modes_the_gbe_offers_at_that_size(self):
        text = (REPO / "crates/gbe/src/mode.rs").read_text()
        self.assertIn("DEPTHS: [Depth; 3] = [Depth::Bits8, Depth::Bits16, Depth::Bits32]", text)
        self.assertIn("width: 1280, height: 1024", text)
        for name, bits in (("setup-16", 16), ("setup-32", 32)):
            d = sif(IP32 / name)["Display"]
            self.assertEqual((d["XResolution"], d["YResolution"], d["BitsPerPel"]), ("1280", "1024", str(bits)))

    def test_depth_variants_keep_ip32_setups_installed_checks(self):
        for name in ("setup-16", "setup-32"):
            # the expectations, not the comments: those say which disks they were seen on
            self.assertEqual(tomllib.loads((IP32 / name / "installed.toml").read_text()), tomllib.loads((HERE / "installed.toml").read_text()))


class Server(unittest.TestCase):
    def test_the_server_file_adds_the_licence_and_the_product_and_names_its_computer(self):
        want = {
            ("LicenseFilePrintData", "AutoMode"): (None, "PerServer"),
            ("LicenseFilePrintData", "AutoUsers"): (None, "10"),
            ("GuiUnattended", "AdvServerType"): (None, "SERVERNT"),
            ("UserData", "ComputerName"): ("PROBE", "PROBESRV"),
        }
        self.assertEqual(diff(BASE, sif(IP32 / "setup-server")), want)

    def test_checkinstall_asks_for_the_server_product_and_nothing_else_is_dropped(self):
        base = tomllib.loads((HERE / "installed.toml").read_text())
        srv = tomllib.loads((IP32 / "setup-server" / "installed.toml").read_text())
        self.assertIn({"hive": "system", "key": "\\ControlSet001\\Control\\ProductOptions", "name": "ProductType", "expect": "ServerNT"}, srv["value"])
        for table in ("service", "absent", "value"):
            for row in base[table]:
                self.assertIn(row, srv[table])

    def test_the_depth_variants_stay_workstation(self):
        for name in ("setup-16", "setup-32"):
            s = sif(IP32 / name)
            self.assertNotIn("LicenseFilePrintData", s)
            self.assertNotIn("AdvServerType", s["GuiUnattended"])

    def test_every_answer_file_asks_for_the_scene_checks_mode(self):
        # the drawing and OpenGL checks are written for 1280 x 1024; no 1024 x 768 set is left
        for d in (HERE, *(IP32 / n for n in VARIANTS)):
            with self.subTest(d.name):
                disp = sif(d)["Display"]
                self.assertEqual((disp["XResolution"], disp["YResolution"]), ("1280", "1024"))

    def test_the_server_file_stays_at_the_base_depth(self):
        self.assertEqual(sif(IP32 / "setup-server")["Display"]["BitsPerPel"], str(VARIANTS["setup-server"]))

    def test_the_oem_disk_carries_the_one_family_label_and_tag(self):
        # a vendor's driver disk has one label for the family; the product and board are in ComputerType
        for d in (HERE, *(IP32 / n for n in VARIANTS)):
            with self.subTest(d.name):
                text = (d / "txtsetup.oem").read_text()
                self.assertIn('d1 = "SGI Windows NT Drivers", \\windo2.tag, \\', text)
                self.assertIn('SGI_IP32 = "SGI O2 (IP32)", SGI_IP32', text)
                self.assertNotIn("support disk", text)


if __name__ == "__main__":
    unittest.main()


class Network(unittest.TestCase):
    def test_every_set_binds_the_mace_ethernet_on_the_internal_bus_at_the_bench_address(self):
        for d in (HERE, *(IP32 / n for n in VARIANTS)):
            with self.subTest(d.name):
                a = sif(d)
                self.assertEqual(a["Network"]["InstallAdapters"], "MaceAdapters")
                self.assertEqual(a["MaceAdapters"]["macenet"], r"MaceNetParams, \$OEM$\NET\MACENET")
                self.assertEqual((a["MaceNetParams"]["!AutoNetInterfaceType"], a["MaceNetParams"]["!AutoNetBusNumber"]), ("0", "0"))
                self.assertEqual((a["TCParameters"]["IPAddress"], a["TCParameters"]["Gateway"], a["TCParameters"]["DHCP"]), ("198.51.100.2", "198.51.100.1", "no"))
                self.assertNotIn("NetworkAddress", a["MaceNetParams"])
                # tcpcfg.dll's unattended reader rejects an octet of 0 in IPAddress and Gateway (observed: "The IPAddress key has an invalid IP address")
                for key in ("IPAddress", "Gateway"):
                    octets = [int(o) for o in a["TCParameters"][key].split(".")]
                    self.assertTrue(all(1 <= o <= 255 for o in octets) and octets[0] <= 223, (key, octets))
                dests = {f["dest"]: f for f in tomllib.loads((d / "manifest.toml").read_text())["file"]}
                self.assertEqual(dests["$OEM$/NET/MACENET/MACENET.SYS"]["source"], "build:macenet.sys")
                self.assertEqual(dests["$OEM$/NET/MACENET/OEMSETUP.INF"]["source"], "drv:macenet/oemsetup.inf")
