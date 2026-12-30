"""oemsetup.inf names what the drivers are built as: sections it refers to exist, every copied file is on the disk list,
and the OpenGLDrivers value pairs the display driver's own name with the ICD's file."""
import re
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def parse(text):
    sections, cur = {}, None
    for raw in text.splitlines():
        line = raw.split(";", 1)[0].strip()
        if not line:
            continue
        if line.startswith("[") and line.endswith("]"):
            cur = sections.setdefault(line[1:-1].lower(), [])
        elif cur is not None:
            cur.append(line)
    return sections


def keyed(lines):
    out = {}
    for line in lines:
        k, _, v = line.partition("=")
        out[k.strip().lower()] = v.strip()
    return out


class OemSetup(unittest.TestCase):
    def setUp(self):
        self.s = parse((HERE / "oemsetup.inf").read_text())

    def refs(self, section, key):
        return [n.strip() for n in keyed(self.s.get(section, [])).get(key, "").split(",") if n.strip()]

    def test_install_sections_exist(self):
        for sec in ("kona", "defaultinstall"):
            for key in ("copyfiles", "addreg"):
                names = self.refs(sec, key)
                self.assertTrue(names, (sec, key))
                for n in names:
                    self.assertIn(n.lower(), self.s, n)
            svc = self.s[sec + ".services"][0].split("=", 1)[1].split(",")
            self.assertIn(svc[2].strip().lower(), self.s)

    def test_the_applet_adds_the_device_values_from_software_settings(self):
        self.assertEqual(self.refs("kona.softwaresettings", "addreg"), ["Kona.Device"])
        self.assertNotIn("Kona.Device", self.refs("kona", "addreg"))

    def test_every_copied_file_is_on_the_disk_list(self):
        listed = set(keyed(self.s["sourcedisksfiles"]))
        copied = {f.lower() for n in self.refs("defaultinstall", "copyfiles") for f in self.s[n.lower()]}
        self.assertEqual(copied, {"kona.sys", "kona.dll", "konagl.dll"})
        self.assertEqual(listed, copied)
        dirs = keyed(self.s["destinationdirs"])
        for n in self.refs("defaultinstall", "copyfiles"):
            self.assertIn(n.lower(), dirs)

    def test_the_service_is_kona_and_loads_kona_sys_in_the_video_group(self):
        self.assertTrue(self.s["defaultinstall.services"][0].replace(" ", "").startswith("AddService=kona,"))
        svc = keyed(self.s["kona.service"])
        self.assertEqual(svc["servicebinary"], r"%12%\kona.sys")
        self.assertEqual(svc["loadordergroup"], "Video")
        self.assertEqual(svc["servicetype"], "1")

    def test_display_driver_is_named_as_the_dll_is_built(self):
        dll = (ROOT / "drivers/kona-dll/src/lib.rs").read_text()
        name = re.search(r'const NAME: &\'static str = "(\w+)"', dll).group(1)
        dev = [l for l in self.s["kona.device"] if "InstalledDisplayDrivers" in l][0]
        self.assertIn(f"0x00010000,\"{name}\"", dev)
        self.assertIn(f"{name}.dll", (ROOT / "drivers/kona-dll/build.sh").read_text())
        self.assertEqual(self.s["kona.dll"], [f"{name}.dll"])

    def test_opengl_value_names_the_display_driver_and_the_icd_file(self):
        (line,) = self.s["opengldrivers"]
        key, sub, name, flags, data = [p.strip() for p in line.split(",")]
        self.assertEqual(key, "HKLM")
        self.assertEqual(sub, '"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\OpenGLDrivers"')
        self.assertEqual(name, "kona")
        self.assertEqual(flags, "0")
        self.assertEqual(data, '"konagl"')
        self.assertEqual(self.s["kona.icd"], ["konagl.dll"])
        build = (ROOT / "drivers/kona-gl/build.sh").read_text()
        self.assertIn('build konagl ""', build)
        self.assertIn('echo "LIBRARY $1"', build)

    def test_every_string_token_is_defined(self):
        text = (HERE / "oemsetup.inf").read_text()
        body = re.sub(r";.*", "", text.split("[Strings]")[0])
        defined = set(keyed(self.s["strings"]))
        for tok in re.findall(r"%(\w[\w.]*)%", body):
            if not tok.isdigit():
                self.assertIn(tok.lower(), defined, tok)


if __name__ == "__main__":
    unittest.main()
