"""Checks that oemsetup.inf names one consistent set of files, the service and the OpenGL driver (run: python3 -m unittest in this directory)."""
import re
import unittest
from pathlib import Path

INF = Path(__file__).with_name("oemsetup.inf")
STOCK = {"vga.sys", "vga.dll", "vga256.dll", "framebuf.dll", "opengl32.dll", "glu32.dll", "videoprt.sys", "win32k.sys"}


def sections(text):
    """Section name (lower case) to its non-comment lines."""
    out, cur = {}, None
    for line in text.splitlines():
        line = line.split(";")[0].rstrip() if not line.lstrip().startswith(";") else ""
        m = re.match(r"\[(.+)\]\s*$", line.strip())
        if m:
            cur = m.group(1).lower()
            out[cur] = []
        elif cur and line.strip():
            out[cur].append(line.strip())
    return out


def pairs(lines):
    """`key = value` lines as (key without quotes, value)."""
    return [(k.strip().strip('"'), v.strip()) for k, v in (l.split("=", 1) for l in lines if "=" in l)]


class OemSetup(unittest.TestCase):
    def setUp(self):
        self.s = sections(INF.read_text())

    def files(self, section):
        return {k: v.split(",")[1].split()[0].lower() for k, v in pairs(self.s[section])}

    def test_it_is_a_video_option(self):
        self.assertEqual(pairs(self.s["identification"]), [("OptionType", "VIDEO")])

    def test_the_option_names_the_miniport_with_the_firmwares_mode(self):
        (name, value), = pairs(self.s["options"])
        self.assertEqual([f.strip() for f in value.split(",")], ["odsy", "32", "1280", "1024", "60", "0"])
        self.assertIn(name, dict(pairs(self.s["optionstexteng"])))

    def test_the_miniport_is_its_own_service_in_group_video_with_our_display_dll(self):
        (drv, value), = pairs(self.s["miniportdrivers"])
        fields = [f.strip() for f in value.split(",")]
        self.assertEqual(drv, "odsy")
        self.assertEqual(fields[1], "Video")
        self.assertEqual(fields[4], "{odsy}")

    def test_the_files_are_ours_under_our_names(self):
        self.assertEqual(self.files("files-displayminiportdrivers"), {"odsy": "odsy.sys"})
        self.assertEqual(self.files("files-displaydlls"), {"odsy": "odsy.dll"})
        self.assertEqual(self.files("files-displayopengldrivers"), {"odsygl": "odsygl.dll"})
        for sect in ("files-displayminiportdrivers", "files-displaydlls", "files-displayopengldrivers"):
            self.assertFalse(set(self.files(sect).values()) & STOCK, sect)

    def test_opengl32_is_told_the_icd_of_the_display_driver(self):
        self.assertEqual(pairs(self.s["opengldrivers"]), [("odsy", "odsygl")])
        # the value is named after the miniport and holds an ICD that the file section carries
        self.assertIn("odsygl", self.files("files-displayopengldrivers"))
        text = INF.read_text()
        self.assertIn(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers", text)
        self.assertIn("SetRegValue $(KeyOpenGL) {$(MiniportDriver),$(NoTitle),$(!REG_VT_SZ),$(OpenGLDriver)}", text)

    def test_the_icd_is_copied_with_the_other_files(self):
        self.assertTrue(any("Files-DisplayOpenGLDrivers" in l for l in self.s["install-addcopyoption"]))


if __name__ == "__main__":
    unittest.main()
