"""Host test for the four audio drivers' unattend.inf: the setupapi INF Setup runs from cmdlines.txt must leave the end state
the applet route leaves (oemsetup.inf plus the DLL's DRV_INSTALL), which tools/bootcheck/installcheck assumes. It lives here because the four drivers share it."""
import configparser
import csv
import io
import os
import re
import tomllib
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
DRIVERS = os.path.join(os.path.dirname(os.path.dirname(HERE)), "drivers")
NAMES = ("hal2", "maceaud", "rad1", "ice1724")
STOCK = {"mmdrv.dll", "winmm.dll", "kernel32.dll", "ntoskrnl.exe", "hal.dll"}
REG_DWORD, REG_EXPAND_SZ = 0x00010001, 0x00020000


def parse(path):
    cp = configparser.ConfigParser(delimiters=("=",), allow_no_value=True, interpolation=None, strict=True)
    cp.optionxform = str
    with open(path, encoding="ascii") as f:
        cp.read_file(f)
    return cp


def addreg(cp, section):
    """{(key, value name): (flags, data)} of an AddReg section."""
    out = {}
    for line in cp[section]:
        root, key, name, flags, data = next(csv.reader(io.StringIO(line)))
        assert root == "HKLM", line
        out[(key, name)] = (int(flags, 0), data)
    return out


class Unattend(unittest.TestCase):
    def inf(self, name):
        return parse(os.path.join(DRIVERS, name, "unattend.inf"))

    def test_signature_and_default_install(self):
        for n in NAMES:
            cp = self.inf(n)
            self.assertEqual(cp["Version"]["Signature"], '"$Windows NT$"', n)
            self.assertEqual(cp["DefaultInstall"]["CopyFiles"], "Audio.Sys, Audio.Dll", n)
            self.assertEqual(cp["DefaultInstall"]["AddReg"], "Audio.Service, Audio.Drivers32", n)

    def test_copies_the_driver_pair_and_nothing_stock(self):
        for n in NAMES:
            cp = self.inf(n)
            self.assertEqual(list(cp["Audio.Sys"]), [f"{n}.sys"], n)
            self.assertEqual(list(cp["Audio.Dll"]), [f"{n}.dll"], n)
            # LDID 12 is system32\drivers, 11 is system32
            self.assertEqual(dict(cp["DestinationDirs"]), {"Audio.Sys": "12", "Audio.Dll": "11"}, n)
            self.assertEqual(set(cp["SourceDisksFiles"]), {f"{n}.sys", f"{n}.dll"}, n)
            self.assertFalse({f.lower() for f in cp["SourceDisksFiles"]} & STOCK, n)

    def test_service_is_what_drv_install_creates(self):
        for n in NAMES:
            svc = addreg(self.inf(n), "Audio.Service")
            key = rf"SYSTEM\CurrentControlSet\Services\{n}"
            self.assertEqual(svc, {
                (key, "Type"): (REG_DWORD, "1"),
                (key, "Start"): (REG_DWORD, "1"),
                (key, "ErrorControl"): (REG_DWORD, "1"),
                (key, "Group"): (0, "Base"),
                (key, "DisplayName"): (0, n),
                (key, "ImagePath"): (REG_EXPAND_SZ, rf"System32\drivers\{n}.sys"),
            }, n)

    def test_drivers32_names_the_chip_dll_for_the_types_oemsetup_declares(self):
        for n in NAMES:
            oem = parse(os.path.join(DRIVERS, n, "oemsetup.inf"))
            types = re.findall(r'"([a-z,]+)"', oem["Installable.Drivers"][n])
            self.assertEqual(types, ["wave,aux,mixer"], n)
            d32 = {name: data for (key, name), (_, data) in addreg(self.inf(n), "Audio.Drivers32").items()
                   if key == r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Drivers32"}
            self.assertEqual(d32, {"wave": f"{n}.dll", "aux": f"{n}.dll", "mixer": f"{n}.dll"}, n)

    def test_only_ascii_and_no_tabs(self):
        for n in NAMES:
            with open(os.path.join(DRIVERS, n, "unattend.inf"), "rb") as f:
                raw = f.read()
            raw.decode("ascii")
            self.assertNotIn(b"\t", raw, n)

    def test_every_family_cd_installs_its_audio_driver(self):
        for family, n in (("ip22", "hal2"), ("ip27", "rad1"), ("ip32", "maceaud"), ("ip35", "ice1724")):
            d = os.path.join(os.path.dirname(DRIVERS), family, "family")
            with open(os.path.join(d, "manifest.toml"), "rb") as f:
                files = {x["dest"]: x["source"] for x in tomllib.load(f)["file"]}
            up = n.upper()
            for dest, source in ((f"$OEM$/{up}/UNATTEND.INF", f"drv:{n}/unattend.inf"), (f"$OEM$/{up}/{up}.SYS", f"build:{n}.sys"),
                                 (f"$OEM$/{up}/{up}.DLL", f"build:{n}.dll")):
                self.assertEqual(files.get(dest), source, f"{family} {dest}")
            with open(os.path.join(d, "cmdlines.txt"), encoding="ascii") as f:
                self.assertIn(f".\\{up}\\UNATTEND.INF", f.read(), family)


if __name__ == "__main__":
    unittest.main()
