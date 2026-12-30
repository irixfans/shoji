"""Checks the three graphics heads' display INFs (mgras, gr2, rad4) against the driver set they install.
Run: python3 -m unittest test_display_inf (in this directory)."""
import pathlib
import re
import unittest

DRIVERS = pathlib.Path(__file__).resolve().parent.parent
# head: (service, display DLL, ICD or None), named as D-0037 has them; BUILDS: the driver directories whose build.sh makes each image
HEADS = {
    "mgras": ("mgras", "mgras", "mgrasgl"),
    "gr2": ("gr2", "gr2", "gr2gl"),
    "rad4": ("rad4", "rad4disp", None),
}
BUILDS = {"mgras": ("mgras", "mgras-dll", "mgras-gl"), "gr2": ("gr2", "gr2-dll", "gr2-gl"), "rad4": ("rad4", "rad4disp-dll", None)}
STOCK = {"vga", "vga256", "vga64k", "framebuf", "win32k", "videoprt", "opengl32", "glu32", "gdi32", "ntoskrnl", "hal"}
GUID = "{4D36E968-E325-11CE-BFC1-08002BE10318}"


def parse(path):
    """{section: [lines]}, whole-line comments and blank lines dropped, section names lower-cased."""
    out, sec = {}, None
    for raw in path.read_text().splitlines():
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


def strings(inf):
    return {k: v.strip('"') for k, v in kv(inf["strings"]).items()}


class DisplayInf(unittest.TestCase):
    def inf(self, head):
        return parse(DRIVERS / head / "oemsetup.inf")

    def heads(self):
        for head, (svc, dll, icd) in HEADS.items():
            with self.subTest(head=head):
                yield head, svc, dll, icd, self.inf(head)

    def test_class_is_display(self):
        for head, svc, dll, icd, inf in self.heads():
            v = kv(inf["version"])
            self.assertEqual(v["signature"], '"$CHICAGO$"')
            self.assertEqual(v["class"], "Display")
            self.assertEqual(v["classguid"], GUID)

    def test_service_is_a_system_start_video_miniport_of_its_own_name(self):
        for head, svc, dll, icd, inf in self.heads():
            install = kv(inf[f"{svc}.services"])
            self.assertEqual(install["addservice"].split(",")[0].strip(), svc)
            s = kv(inf[f"{svc}_service_inst"])
            self.assertEqual((s["servicetype"], s["starttype"], s["loadordergroup"]), ("1", "1", "Video"))
            self.assertEqual(s["servicebinary"], rf"%12%\{svc}.sys")

    def test_device_key_names_our_display_dll_and_no_vga(self):
        for head, svc, dll, icd, inf in self.heads():
            self.assertEqual(kv(inf[f"{svc}.softwaresettings"]), {"addreg": f"{svc}_SoftwareDeviceSettings"})
            lines = inf[f"{svc}_softwaredevicesettings"]
            self.assertIn(f"HKR,,InstalledDisplayDrivers,%REG_MULTI_SZ%,{dll}", lines)
            self.assertIn("HKR,,VgaCompatible,%REG_DWORD%,0", lines)

    def test_files_copied_to_drivers_and_system32_and_all_on_the_disk(self):
        for head, svc, dll, icd, inf in self.heads():
            dest = kv(inf["destinationdirs"])
            self.assertEqual(inf[f"{svc}.miniport"], [f"{svc}.sys"])
            self.assertEqual(dest[f"{svc}.miniport".lower()], "12")
            self.assertEqual(dest[f"{svc}.display".lower()], "11")
            want = [f"{svc}.sys", f"{dll}.dll"] + ([f"{icd}.dll"] if icd else [])
            self.assertEqual(sorted(kv(inf["sourcedisksfiles"])), sorted(want))
            self.assertEqual(set(kv(inf["sourcedisksfiles"]).values()), {"1"})

    def test_no_stock_file_is_shipped_or_replaced(self):
        for head, svc, dll, icd, inf in self.heads():
            names = {k.rsplit(".", 1)[0] for k in kv(inf["sourcedisksfiles"])}
            self.assertFalse(names & STOCK, names)
            for sec, lines in inf.items():
                for l in lines:
                    self.assertNotRegex(l.lower(), r"\b(framebuf|vga256|vga64k|win32k)\b", sec)

    def test_icd_registered_under_the_display_dll_name_where_there_is_one(self):
        for head, svc, dll, icd, inf in self.heads():
            if icd is None:
                self.assertNotIn("opengldrivers", inf)
                self.assertNotIn("files-displayopengldrivers", inf)
                self.assertNotIn("opengldrivers", ",".join(inf[svc]).lower())
                continue
            key = r'HKLM,"SOFTWARE\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers"'
            self.assertEqual(inf["opengldrivers"], [f"{key},{dll},%REG_SZ%,{icd}"])
            self.assertIn("opengldrivers", kv(inf[svc])["addreg"].lower())
            self.assertEqual(inf["files-displayopengldrivers"], [f"{icd}.dll"])
            self.assertIn("files-displayopengldrivers", kv(inf[svc])["copyfiles"].lower())
            self.assertEqual(kv(inf["destinationdirs"])["files-displayopengldrivers"], "11")

    def test_every_section_the_install_names_exists(self):
        for head, svc, dll, icd, inf in self.heads():
            for k, v in (p for sec in (svc, f"{svc}.softwaresettings", f"{svc}.services") for p in kv(inf[sec]).items()):
                if k == "addservice":
                    refs = [x.strip() for x in v.split(",")[2:]]
                else:
                    refs = [x.strip() for x in v.split(",")]
                for r in refs:
                    self.assertIn(r.lower(), inf, f"{k} names the missing section {r}")

    def test_strings_resolve(self):
        for head, svc, dll, icd, inf in self.heads():
            have = {k.lower() for k in strings(inf)}
            for sec, lines in inf.items():
                for l in lines:
                    for t in re.findall(r"%([A-Za-z_][\w]*)%", l):
                        if t.isdigit() or t in {"SystemRoot"}:
                            continue
                        self.assertIn(t.lower(), have, f"[{sec}] uses %{t}%")

    def test_names_are_the_ones_the_driver_builds_make(self):
        for head, svc, dll, icd, inf in self.heads():
            sys_dir, dll_dir, icd_dir = BUILDS[head]
            self.assertRegex((DRIVERS / sys_dir / "build.sh").read_text(), rf"(?m)^(build|link) {svc}\b|-out:{svc}\.sys")
            self.assertRegex((DRIVERS / dll_dir / "build.sh").read_text(), rf"(?m)^build {dll}\b")
            if icd:
                self.assertRegex((DRIVERS / icd_dir / "build.sh").read_text(), rf"(?m)^build {icd}\b|-out:{icd}\.dll")

    def test_the_manifest_lint_finds_the_service_and_file(self):
        # tools/ntsetup/mkoem lint wants the INF to name `<service>.sys` and the service as a whole word
        for head, svc, dll, icd, inf in self.heads():
            text = (DRIVERS / head / "oemsetup.inf").read_text().lower()
            self.assertIn(f"{svc}.sys", text)
            self.assertRegex(text, rf"(?<![\w.]){svc}(?![\w.])")


if __name__ == "__main__":
    unittest.main()
