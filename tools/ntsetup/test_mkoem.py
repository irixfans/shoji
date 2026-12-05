import importlib.machinery
import importlib.util
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
loader = importlib.machinery.SourceFileLoader("mkoem", str(HERE / "mkoem"))
mkoem = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkoem", loader))
loader.exec_module(mkoem)
XORRISO = shutil.which("xorriso")

# what each family's answer file asks for, as `prepare` laid it over the CD before the manifests: the HAL and OEM files in TEXTMODE, the keyboard
# driver and the display stand-in in \MIPS
LAYOUTS = {
    "ip22/setup": ["WINDY.DLL", "WD33C93.SYS", "NEWPORT.SYS", "NEWPORT.DLL"],
    "ip32/setup": ["WINDO2.DLL", "CRIME.SYS", "CRIME.DLL"],
    "ip27/setup": ["ORIGINT.DLL"], "ip27/setup-vga": ["ORIGINT.DLL"], "ip27/setup-vga-mp": ["ORIGINT.DLL"], "ip27/setup-mp": ["ORIGINT.DLL"],
    "ip27/setup-rad4": ["ORIGINT.DLL", "RAD4.SYS", "RAD4.DLL"],
    "ip27/setup-server": ["ORIGINT.DLL"], "ip27/setup-vga-server": ["ORIGINT.DLL"], "ip27/setup-mp-server": ["ORIGINT.DLL"],
    "ip35/setup": ["SINDOWS.DLL"], "ip35/setup-server": ["SINDOWS.DLL"],
}
EXTRA = {"ip35/setup": ["$OEM$/AUTOLOGN.INF", "$OEM$/CMDLINES.TXT"]}
STAND = {"ip22/setup": ["JAZZG364.SYS"], "ip32/setup": ["I8042PRT.SYS", "JAZZG364.SYS"], "ip27/setup-rad4": ["I8042PRT.SYS", "JAZZG364.SYS"]}


def fake_builds(tmp, src):
    names = {"hal"} | {l.split("build:")[1].split('"')[0] for l in (REPO / src / "manifest.toml").read_text().splitlines() if "build:" in l}
    out = {}
    for n in names:
        f = tmp / ("b-" + n)
        f.write_bytes(n.encode())
        out[n] = str(f)
    return out


class Tree(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR"))
        self.addCleanup(self.tmp.cleanup)
        self.t = pathlib.Path(self.tmp.name)

    def copy(self, src="ip35/setup-server"):
        d = pathlib.Path(tempfile.mkdtemp(dir=self.t)) / "src"
        shutil.copytree(REPO / src, d)
        return d

    def edit(self, d, name, old, new):
        f = d / name
        text = f.read_text()
        self.assertIn(old, text)
        f.write_text(text.replace(old, new))


class Lint(Tree):
    def test_every_committed_family_is_clean(self):
        for src in LAYOUTS:
            self.assertEqual(mkoem.lint(REPO / src), [], src)

    def test_unknown_answer_file_key(self):
        d = self.copy()
        self.edit(d, "winnt.sif", "OemSkipEula = yes", "OemSkipEula = yes\nNoWaitAfterGuiMod = 1")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: [unattended] nowaitafterguimod is not in the key list"])

    def test_computer_type_not_in_txtsetup_oem(self):
        d = self.copy()
        self.edit(d, "winnt.sif", 'ComputerType = "SGI Origin 300 (IP35) Multiprocessor"', 'ComputerType = "SGI Origin 3000"')
        self.assertIn("winnt.sif: ComputerType 'SGI Origin 3000' is not a [Computer] entry of txtsetup.oem", mkoem.lint(d))

    def test_oem_display_without_txtsetup_entry(self):
        d = self.copy("ip22/setup")
        self.edit(d, "winnt.sif", '"SGI Newport (Indy)" = OEM', '"SGI Newport" = OEM')
        self.assertTrue(any("'sgi newport' = OEM has no [display] entry" in p for p in mkoem.lint(d)))

    def test_txtsetup_names_a_file_the_textmode_folder_lacks(self):
        d = self.copy("ip22/setup")
        self.edit(d, "manifest.toml", '"$OEM$/TEXTMODE/NEWPORT.DLL"', '"$OEM$/TEXTMODE/NEWPORT.XXX"')
        self.assertTrue(any("names newport.dll, which TEXTMODE does not hold" in p for p in mkoem.lint(d)))

    def test_oem_boot_file_not_in_textmode(self):
        d = self.copy()
        self.edit(d, "winnt.sif", "[UserData]", "[OemBootFiles]\nsindows.dll\nmissing.dll\n\n[UserData]")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: [OemBootFiles] missing.dll is not in TEXTMODE"])

    def test_name_not_8_3_and_a_microsoft_file_replaced(self):
        d = self.copy()
        self.edit(d, "manifest.toml", "TEXTMODE/SINDOWS.DLL", "TEXTMODE/SINDOWSXY.DLL")
        self.assertTrue(any("has a name that is not 8.3" in p for p in mkoem.lint(d)))
        d = self.copy()
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "MIPS/SETUPLDR"\nsource = "winnt.sif"\nreplaces = true\n')
        self.assertTrue(any("MIPS/SETUPLDR replaces a Microsoft file" in p for p in mkoem.lint(d)))

    def test_the_system_root_folder_is_a_legal_name(self):
        d = self.copy()
        (d / "a.bin").write_bytes(b"a")
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "$OEM$/$$/SYSTEM32/DRIVERS/A.SYS"\nsource = "a.bin"\n')
        self.assertEqual(mkoem.lint(d), [])

    def test_path_over_64_characters(self):
        d = self.copy()
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "$OEM$/$$/SYSTEM32/DRIVERS/AAAAAAAA/BBBBBBBB/CCCCCCCC/DDDDDDDD/EEEEEEEE.SYS"\nsource = "winnt.sif"\n')
        self.assertTrue(any("characters; the DOS first phase takes 64" in p for p in mkoem.lint(d)))

    def test_cmdlines_names_an_inf_the_tree_lacks(self):
        d = self.copy()
        (d / "cmdlines.txt").write_text('[Commands]\r\n"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\GONE.INF"\r\n')
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "$OEM$/CMDLINES.TXT"\nsource = "cmdlines.txt"\n')
        self.assertEqual(mkoem.lint(d), ["cmdlines.txt: GONE.INF is not in the tree"])

    def test_no_wait_after_gui_mode_needs_the_autologon(self):
        d = self.copy()
        self.edit(d, "winnt.sif", "NoWaitAfterTextMode = 1", "NoWaitAfterTextMode = 1\nNoWaitAfterGuiMode = 1")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: NoWaitAfterGuiMode = 1 with no INF that sets AutoAdminLogon leaves Setup at Begin Logon"])


class Build(Tree):
    def test_each_family_assembles_what_prepare_laid_over_the_cd(self):
        for src, tm in LAYOUTS.items():
            out = self.t / src.replace("/", "-")
            mkoem.build(REPO / src, out, fake_builds(self.t, src))
            got = sorted(str(p.relative_to(out / "cd")) for p in (out / "cd").rglob("*") if p.is_file())
            want = sorted(["MIPS/WINNT.SIF", "$OEM$/TEXTMODE/TXTSETUP.OEM"] + ["$OEM$/TEXTMODE/" + n for n in tm]
                          + EXTRA.get(src, []) + ["MIPS/" + n for n in (STAND.get(src) or (["I8042PRT.SYS"] if src.startswith(("ip27", "ip35")) else []))])
            self.assertEqual(got, want, src)
            self.assertEqual(sorted(p.name for p in (out / "textmode").iterdir()), sorted(["TXTSETUP.OEM"] + tm), src)

    def test_a_missing_build_file_stops_the_build(self):
        with self.assertRaises(SystemExit):
            mkoem.build(REPO / "ip35/setup", self.t / "o", {})

    def test_manifest_has_each_hash(self):
        mkoem.build(REPO / "ip35/setup", self.t / "o", fake_builds(self.t, "ip35/setup"))
        text = (self.t / "o" / "manifest.toml").read_text()
        self.assertIn(mkoem.sha(self.t / "b-hal"), text)
        self.assertIn('dest = "MIPS/I8042PRT.SYS"', text)


@unittest.skipUnless(XORRISO, "needs xorriso")
class Overlay(Tree):
    """The overlay CD is the user's CD plus the manifest's files and nothing else."""

    def setUp(self):
        super().setUp()
        cd = self.t / "cd"
        (cd / "MIPS").mkdir(parents=True)
        for n in ("SETUPLDR", "I8042PRT.SYS", "JAZZG364.SYS", "KBDUS.DLL"):
            (cd / "MIPS" / n).write_bytes(b"ms-" + n.encode())
        self.iso = self.t / "nt.iso"
        self.xorriso("-outdev", self.iso, "-map", cd, "/", "-commit")
        mkoem.build(REPO / "ip35/setup", self.t / "o", fake_builds(self.t, "ip35/setup"))
        self.over = self.t / "setup.iso"
        self.overlay(self.t / "o" / "cd")

    def xorriso(self, *a):
        subprocess.run(["xorriso", *map(str, a)], check=True, capture_output=True)

    def overlay(self, stage):
        self.over.unlink(missing_ok=True)
        self.xorriso("-indev", self.iso, "-outdev", self.over, "-compliance", "omit_version:no_force_dots:full_ascii:allow_dir_id_ext:iso_9660_level=1",
                     "-map", stage, "/", "-commit")

    def verify(self):
        return mkoem.verify(self.t / "o" / "manifest.toml", self.iso, self.over)

    def test_the_assembled_overlay_is_clean(self):
        self.assertEqual(self.verify(), [])

    def test_a_changed_microsoft_file_fails(self):
        stage = self.t / "o" / "cd"
        (stage / "MIPS" / "KBDUS.DLL").write_bytes(b"ours")
        self.overlay(stage)
        self.assertEqual(self.verify(), ["MIPS/KBDUS.DLL is a Microsoft file and differs from the CD's"])

    def test_a_file_the_manifest_lacks_fails(self):
        stage = self.t / "o" / "cd"
        (stage / "MIPS" / "EXTRA.TXT").write_bytes(b"x")
        self.overlay(stage)
        self.assertEqual(self.verify(), ["MIPS/EXTRA.TXT was added and is not in the manifest"])

    def test_a_removed_microsoft_file_fails(self):
        self.over.unlink()
        self.xorriso("-indev", self.iso, "-outdev", self.over, "-rm", "/MIPS/SETUPLDR", "--", "-map", self.t / "o" / "cd", "/", "-commit")
        self.assertEqual(self.verify(), ["MIPS/SETUPLDR is on the CD and not in the overlay"])

    def test_a_stand_in_that_is_not_ours_fails(self):
        stage = self.t / "o" / "cd"
        (stage / "MIPS" / "I8042PRT.SYS").write_bytes(b"other")
        self.overlay(stage)
        self.assertEqual(self.verify(), ["MIPS/I8042PRT.SYS on the overlay differs from the manifest's hash"])


@unittest.skipUnless(XORRISO and shutil.which("mcopy"), "needs xorriso and mtools")
class Prepare(Tree):
    """prepare lays the manifest's files over the CD, checks the overlay and stages the local source."""

    def test_overlay_cd_and_local_source(self):
        cd = self.t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        (cd / "KBDUS.DLL").write_bytes(b"kbd")
        (cd / "I8042PRT.SYS").write_bytes(b"ms")
        iso = self.t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", iso, "-map", self.t / "cd", "/", "-commit"], check=True, capture_output=True)
        b = fake_builds(self.t, "ip35/setup")
        env = {**os.environ, "MTOOLS_SKIP_CHECK": "1", "NT_CD": str(iso), "HAL": b["hal"], "KBD": b["kbd"], "SETUP": str(REPO / "ip35/setup")}
        r = subprocess.run(["bash", HERE / "prepare", self.t / "m"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(sorted(p for p in mkoem.iso_files(self.t / "m" / "setup.iso") if "/" in p and "KBDUS" not in p),
                         ["$OEM$/AUTOLOGN.INF", "$OEM$/CMDLINES.TXT", "$OEM$/TEXTMODE/SINDOWS.DLL", "$OEM$/TEXTMODE/TXTSETUP.OEM", "MIPS/I8042PRT.SYS", "MIPS/WINNT.SIF"])
        ls = subprocess.run(["mdir", "-b", "-i", f"{self.t / 'm' / 'disk.raw'}@@{12320 * 512}", "::$WIN_NT$.~LS/$OEM$/TEXTMODE"], env=env, capture_output=True, text=True)
        self.assertIn("SINDOWS.DLL", ls.stdout.upper())


if __name__ == "__main__":
    unittest.main()
