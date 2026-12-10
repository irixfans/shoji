"""Checks the Display applet INFs of crime and newport (drivers/crime/oemsetup.inf, drivers/newport/oemsetup.inf) against the
sources that name the same things: the display DLL's name, the ICD's file name and what `OPENGL_GETINFO` answers. Run
`python3 -m unittest` in this directory."""
import re
import unittest
from pathlib import Path

DRIVERS = Path(__file__).resolve().parent.parent
# (service and display driver name, display DLL crate, ICD file stem, ICD crate)
HEADS = [("crime", "crime-dll", "crimegl", "crime-gl"), ("newport", "newport-dll", "newptgl", "newport-gl")]
# files Microsoft ships; an OEM set never carries or replaces them
STOCK = {"vga.sys", "vga256.dll", "vga64k.dll", "framebuf.dll", "jazzg364.sys", "i8042prt.sys", "opengl32.dll", "win32k.sys"}


def uncomment(raw):
    """The line without its `;` comment: a semicolon inside double quotes is data."""
    quoted = False
    for i, c in enumerate(raw):
        quoted ^= c == '"'
        if c == ";" and not quoted:
            return raw[:i].strip()
    return raw.strip()


def parse(path):
    """Sections of an INF as {lowercase name: [lines]}, without comments and blank lines."""
    out, cur = {}, None
    for raw in path.read_text().splitlines():
        line = uncomment(raw)
        if not line:
            continue
        m = re.fullmatch(r"\[(.+)\]", line)
        if m:
            cur = out.setdefault(m.group(1).lower(), [])
        elif cur is not None:
            cur.append(line)
    return out


def values(lines):
    return {k.strip().lower(): v.strip() for k, _, v in (l.partition("=") for l in lines if "=" in l)}


class DisplayInf(unittest.TestCase):
    def check_head(self, name, dll_crate, icd, icd_crate):
        inf = parse(DRIVERS / name / "oemsetup.inf")
        install = values(inf[name])
        copies = [c.strip().lower() for c in install["copyfiles"].split(",")]
        files = {}
        for sec in copies:
            self.assertIn(sec, inf, f"CopyFiles names a missing section {sec}")
            files[sec] = [f.lower() for f in inf[sec]]
        listed = {f for fs in files.values() for f in fs}
        # our own three files, each under its own name
        self.assertEqual(listed, {f"{name}.sys", f"{name}.dll", f"{icd}.dll"})
        self.assertFalse(listed & STOCK)
        self.assertEqual(sorted(inf["sourcedisksfiles"]), sorted(f"{f} = 1" for f in listed))
        self.assertIn(f"{icd}.dll", files["files-displayopengldrivers"])
        # the destinations: the miniport in system32\drivers (12), the two DLLs in system32 (11)
        dest = values(inf["destinationdirs"])
        self.assertEqual(dest[f"{name}.miniport".lower()].split()[0], "12")
        self.assertEqual(dest[f"{name}.display".lower()].split()[0], "11")
        self.assertEqual(dest["files-displayopengldrivers"].split()[0], "11")
        self.assertEqual(files[f"{name}.miniport"], [f"{name}.sys"])

    def test_the_files_the_install_copies_are_ours_and_listed(self):
        for h in HEADS:
            with self.subTest(h[0]):
                self.check_head(*h)

    def test_the_service_is_the_miniport_under_its_own_name(self):
        for name, *_ in HEADS:
            with self.subTest(name):
                inf = parse(DRIVERS / name / "oemsetup.inf")
                svc = values(inf[f"{name}_service_inst"])
                self.assertEqual(svc["servicebinary"].split()[0], f"%12%\\{name}.sys")
                self.assertEqual((svc["servicetype"].split()[0], svc["starttype"].split()[0], svc["loadordergroup"]), ("1", "1", "Video"))
                self.assertTrue(any(l.startswith(f"AddService = {name},") for l in inf[f"{name}.services"]))

    def test_device0_names_our_display_dll_and_no_vga(self):
        for name, *_ in HEADS:
            with self.subTest(name):
                inf = parse(DRIVERS / name / "oemsetup.inf")
                rows = {l.split(",")[2]: l.split(",")[4] for l in inf[f"{name}_softwaredevicesettings"]}
                self.assertEqual(rows, {"InstalledDisplayDrivers": name, "VgaCompatible": "0"})

    def test_the_icd_is_registered_under_the_name_the_display_dll_answers(self):
        for name, dll_crate, icd, icd_crate in HEADS:
            with self.subTest(name):
                inf = parse(DRIVERS / name / "oemsetup.inf")
                self.assertIn(f"AddReg = OpenGLDrivers", inf[name])
                (row,) = inf["opengldrivers"]
                key, _, val_name, kind, data = [f.strip() for f in row.split(",")]
                self.assertEqual(key, "HKLM")
                self.assertEqual(row.split(",")[1].strip(), '"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\OpenGLDrivers"')
                self.assertEqual((val_name, kind, data), (name, "%REG_SZ%", f'"{icd}"'))
                src = (DRIVERS / dll_crate / "src" / "lib.rs").read_text()
                self.assertIn(f'const NAME: &\'static str = "{name}";', src)

    def test_the_build_scripts_make_the_files_the_inf_lists(self):
        for name, dll_crate, icd, icd_crate in HEADS:
            with self.subTest(name):
                self.assertIn(f"build {name} \"\"", (DRIVERS / dll_crate / "build.sh").read_text())
                self.assertIn(f"build {icd} \"\"", (DRIVERS / icd_crate / "build.sh").read_text())
                self.assertTrue((DRIVERS / name / "build.sh").exists())


if __name__ == "__main__":
    unittest.main()
