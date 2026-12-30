"""Checks bochsvga's display INF: its own service and file, the stock frame-buffer DLL named but never copied, and the emulated-device label.
Run: python3 -m unittest test_oemsetup (in this directory)."""
import pathlib
import re
import unittest

HERE = pathlib.Path(__file__).resolve().parent
STOCK = {"vga.sys", "vga256.dll", "vga64k.dll", "framebuf.dll", "win32k.sys", "videoprt.sys", "opengl32.dll", "gdi32.dll", "ntoskrnl.exe"}


def parse(text):
    out, sec = {}, None
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(";"):
            continue
        m = re.fullmatch(r"\[(.+)\]", line)
        if m:
            sec = m.group(1).lower()
            out.setdefault(sec, [])
        else:
            out[sec].append(line)
    return out


def kv(lines):
    return {k.strip().lower(): v.strip() for k, _, v in (l.partition("=") for l in lines)}


class Inf(unittest.TestCase):
    def setUp(self):
        self.text = (HERE / "oemsetup.inf").read_text()
        self.inf = parse(self.text)

    def test_the_class_is_display(self):
        v = kv(self.inf["version"])
        self.assertEqual((v["class"], v["classguid"]), ("Display", "{4D36E968-E325-11CE-BFC1-08002BE10318}"))
        self.assertEqual(v["signature"].lower(), '"$windows nt$"')

    def test_the_service_is_ours_a_system_start_video_driver(self):
        self.assertEqual(kv(self.inf["bochsvga.services"])["addservice"].split(",")[0].strip(), "bochsvga")
        s = kv(self.inf["bochsvga_service_inst"])
        self.assertEqual((s["servicetype"], s["starttype"], s["loadordergroup"], s["servicebinary"]), ("1", "1", "Video", r"%12%\bochsvga.sys"))

    def test_the_device_key_names_the_stock_frame_buffer_dll_and_is_not_vga_compatible(self):
        self.assertEqual(kv(self.inf["bochsvga.softwaresettings"]), {"addreg": "bochsvga_SoftwareDeviceSettings"})
        lines = self.inf["bochsvga_softwaredevicesettings"]
        self.assertIn("HKR,,InstalledDisplayDrivers,%REG_MULTI_SZ%,framebuf", lines)
        self.assertIn("HKR,,VgaCompatible,%REG_DWORD%,0", lines)

    def test_every_display_inf_has_the_split_install_sections(self):
        # the NT 4.0 Display applet refused a driver whose AddService sat in the install section
        for path in sorted(HERE.parent.glob("*/oemsetup.inf")):
            inf = parse(path.read_text(errors="replace"))
            if kv(inf.get("version", [])).get("class", "").lower() == "display":
                for model in (l.partition("=")[2].split(",")[0].strip().lower() for s, body in inf.items() if s.endswith(".mfg") for l in body):
                    with self.subTest(inf=path.parent.name, model=model):
                        self.assertNotIn("addservice", kv(inf[model]))
                        self.assertIn("addservice", kv(inf[model + ".services"]))
                        self.assertIn("addreg", kv(inf.get(model + ".softwaresettings", [])))

    def test_it_copies_only_our_miniport_and_no_microsoft_file(self):
        self.assertEqual(self.inf["bochsvga.miniport"], ["bochsvga.sys"])
        self.assertEqual(self.inf["sourcedisksfiles"], ["bochsvga.sys = 1"])
        copied = {l.lower() for sec in ("bochsvga.miniport", "sourcedisksfiles") for l in self.inf[sec]}
        self.assertFalse({c.split("=")[0].strip() for c in copied} & STOCK)

    def test_the_description_says_emulated_and_the_disk_has_the_family_label(self):
        s = kv(self.inf["strings"])
        self.assertIn("emulated device", s["bochsvgadesc"])
        self.assertEqual("\"SGI Windows NT Drivers\"", s["diskid"])
        self.assertIn("EMULATED", self.text.splitlines()[0])


if __name__ == "__main__":
    unittest.main()
