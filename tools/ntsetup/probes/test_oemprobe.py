import importlib.util
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import test_mkoem as tm  # noqa: E402  (its Microsoft-named CD fixture and the mkoem module)
spec = importlib.util.spec_from_file_location("oemprobe", HERE / "oemprobe.py")
oemprobe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(oemprobe)

# a synthetic file with the shapes of the retail one: CRLF lines, a comment inside a section, a section that appears twice, a Ctrl-Z at the end
SIF = "[Map.Keyboard]\r\nSTANDARD = KBD\r\n\r\n; note\r\n[Keyboard]\r\nSTANDARD = \"x\",files.a,a\r\n\r\n[Strings]\r\nx = 1\r\n[Strings]\r\ny = 2\r\n\x1a"


class Extend(unittest.TestCase):
    def test_lines_go_after_the_last_entry_and_before_the_next_header(self):
        out = oemprobe.extend(SIF, {"Map.Keyboard": ["ours = OUR-KBD"]})
        self.assertIn("STANDARD = KBD\r\nours = OUR-KBD\r\n\r\n; note\r\n[Keyboard]", out)

    def test_original_lines_survive_with_their_endings_and_the_ctrl_z(self):
        out = oemprobe.extend(SIF, {"Keyboard": ["a = 1"], "Map.Keyboard": ["b = 2"]})
        self.assertTrue(oemprobe.added_only(SIF, out))
        self.assertTrue(out.endswith("\r\n\x1a"))
        self.assertNotIn("\n\n", out.replace("\r\n", ""))

    def test_a_new_section_goes_before_the_ctrl_z(self):
        out = oemprobe.extend(SIF, {"files.ours": ["ours.sys,4"]})
        self.assertTrue(out.endswith("\r\n[files.ours]\r\nours.sys,4\r\n\x1a"))

    def test_a_section_that_appears_twice_is_refused(self):
        with self.assertRaises(ValueError):
            oemprobe.extend(SIF, {"Strings": ["z = 3"]})

    def test_section_names_match_without_regard_to_case(self):
        out = oemprobe.extend(SIF, {"map.keyboard": ["k = v"]})
        self.assertEqual(out.count("[Map.Keyboard]"), 1)

    def test_added_only_notices_a_changed_line(self):
        self.assertFalse(oemprobe.added_only(SIF, SIF.replace("x = 1", "x = 9")))

    def test_comment_lines_in_an_add_file_are_not_content(self):
        add = oemprobe.parse_add("; header\n[A]\n; note\nl1\n  ; indented note\n")
        self.assertEqual(add, {"A": ["l1"]})

    def test_the_shipped_add_files_put_no_comment_into_the_sif(self):
        for f in sorted(HERE.glob("ext-*.add")) + [HERE / "kbd-oem-sif.add"]:
            for sec, body in oemprobe.parse_add(f.read_text()).items():
                self.assertFalse([l for l in body if l.lstrip().startswith(";")], f.name)

    def test_add_file_is_parsed_into_sections(self):
        self.assertEqual(oemprobe.parse_add("[A]\nl1\n\nl2\n[B]\nl3\n"), {"A": ["l1", "l2"], "B": ["l3"]})

    def test_the_shipped_add_files_parse_and_keep_a_stage_that_extends_cleanly(self):
        for f in sorted(HERE.glob("ext-*.add")) + [HERE / "kbd-oem-sif.add"]:
            add = oemprobe.parse_add(f.read_text())
            self.assertTrue(add, f.name)
            out = oemprobe.extend(SIF, add)
            self.assertTrue(oemprobe.added_only(SIF, out), f.name)

    def test_a_loader_section_adds_to_the_keyboard_entries_without_repeating_a_header(self):
        base = (HERE / "ext-kbd.add").read_text()
        for f in ("ext-kbd-load-key.add", "ext-kbd-load-id.add", "ext-mouse-load.add", "ext-extender.add"):
            add = oemprobe.parse_add(base + (HERE / f).read_text())
            names = [n.lower() for n in add]
            self.assertEqual(len(names), len(set(names)), f)
            self.assertTrue(oemprobe.added_only(SIF, oemprobe.extend(SIF, add)), f)


class Sections(unittest.TestCase):
    def test_counts_skip_comments_and_blank_lines(self):
        self.assertEqual(oemprobe.section_counts(SIF), [("Map.Keyboard", 1), ("Keyboard", 1), ("Strings", 1), ("Strings", 1)])


class Retag(unittest.TestCase):
    def test_same_length_once(self):
        self.assertEqual(oemprobe.retag(b"aPCAT_ENHANCEDb", b"PCAT_ENHANCED", b"SGI-IOC3-KEYB"), b"aSGI-IOC3-KEYBb")

    def test_different_length_is_refused(self):
        with self.assertRaises(ValueError):
            oemprobe.retag(b"abc", b"abc", b"ab")

    def test_absent_or_repeated_is_refused(self):
        for data in (b"xyz", b"abcabc"):
            with self.assertRaises(ValueError):
                oemprobe.retag(data, b"abc", b"abd")


class RetagFile(unittest.TestCase):
    def test_a_refused_retag_leaves_the_file_alone(self):
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "flash.bin"
            f.write_bytes(b"no such text")
            r = subprocess.run([sys.executable, "-I", str(HERE / "oemprobe.py"), "retag", str(f), "S3", "XY"], capture_output=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertEqual(f.read_bytes(), b"no such text")


class Phases(unittest.TestCase):
    OS = "executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"
    LOG = f"k: text\nboot\n{OS}\nk: gui\nk: gui2\nk: gui3\n{OS}\nnothing\n"

    def test_lines_fall_in_the_phase_the_loader_lines_mark(self):
        self.assertEqual([(n, len(h)) for n, h in oemprobe.phases(self.LOG, "k:")], [("text mode", 1), ("GUI mode", 3), ("the installed system", 0)])

    def test_report_quotes_the_first_two(self):
        text = oemprobe.phase_lines(self.LOG, "k:")
        self.assertEqual(text[0], "text mode prints 'k:': yes (1 lines; 'k: text')")
        self.assertEqual(text[1], "GUI mode prints 'k:': yes (3 lines; 'k: gui'; 'k: gui2')")
        self.assertTrue(text[2].startswith("the installed system prints 'k:': no (0 lines"))


class Manifest(unittest.TestCase):
    BASE = '# head\n\n[[file]]\ndest = "MIPS/WINNT.SIF"\nsource = "winnt.sif"\n\n[[file]]\ndest = "MIPS/I8042PRT.SYS"\nsource = "build:kbd"\nreplaces = true\n'

    def test_drop_removes_the_whole_table(self):
        out = oemprobe.manifest(self.BASE, ["MIPS/I8042PRT.SYS"], [])
        self.assertIn("WINNT.SIF", out)
        self.assertNotIn("I8042PRT", out)
        self.assertNotIn("replaces", out)

    def test_add_appends_a_table(self):
        out = oemprobe.manifest(self.BASE, [], [("MIPS/IOC3KBD.SYS", "build:kbd")])
        self.assertTrue(out.endswith('[[file]]\ndest = "MIPS/IOC3KBD.SYS"\nsource = "build:kbd"\n'))


    def test_no_driver_drops_the_tables(self):
        base = self.BASE + '\n[[driver]]\nname = "ioc3kbd"\n\n[[file]]\ndest = "MIPS/X.SYS"\nsource = "x"\n'
        out = oemprobe.manifest(base, [], [], True)
        self.assertNotIn("[[driver]]", out)
        self.assertIn("X.SYS", out)
        self.assertNotIn("legacy_standins", out)

    def test_driverlines_are_the_lines_the_cd_builder_adds(self):
        text = (tm.REPO / "ip35/setup/manifest.toml").read_text()
        out = oemprobe.driver_add(text)
        add = oemprobe.parse_add(out)
        self.assertEqual(add["Map.Keyboard"], ["usbohci = SGI-USB-KEYB"])
        self.assertEqual(add["Extenders.Load"], ["usbohci = usbohci.sys,4"])


def probe_cases():
    """[(name, manifest file, nodriver, drop, add, ext files, withdrv)] from the case table of tools/ntsetup/probe."""
    out = []
    for line in (HERE.parent / "probe").read_text().splitlines():
        m = re.match(r"^([A-Za-z0-9][A-Za-z0-9-]*)(?: \| [^)]*)?\) (.*) ;;$", line)
        if not m or "prepare=0" in line:
            continue
        name, rest = m.groups()
        arr = lambda k: shlex.split(re.search(rf"\b{k}=\(([^)]*)\)", rest).group(1)) if re.search(rf"\b{k}=\(", rest) else []
        man = re.search(r"\bmanifest=\$here/probes/(\S+)", rest)
        ext = re.findall(r"\bext2?=\$here/probes/(\S+)", rest)
        out.append((name, man.group(1) if man else None, "nodriver=1" in rest, arr("drop"), arr("add"), ext, "withdrv=1" in rest))
    return out


@unittest.skipUnless(shutil.which("xorriso"), "needs xorriso")
class ProbeCds(unittest.TestCase):
    """Each probe's OEM tree builds, lints and verifies offline against a CD with Microsoft's names, as the probe script builds it."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR"))
        t = cls.t = pathlib.Path(cls.tmp.name)
        cd = t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        for n in ("SETUPLDR", "I8042PRT.SYS", "JAZZG364.SYS", "KBDUS.DLL"):
            (cd / n).write_bytes(b"ms-" + n.encode())
        (cd / "TXTSETUP.SIF").write_bytes(tm.SYNTH_SIF.encode("latin-1"))
        cls.iso = t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", cls.iso, "-map", t / "cd", "/", "-commit"], check=True, capture_output=True)
        cls.cd = tm.mkoem.Cd.from_iso(cls.iso)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_the_case_table_is_read(self):
        names = {c[0] for c in probe_cases()}
        self.assertLessEqual({"oem-stock", "oem-kbd", "oem-fileN", "q-keys", "oem-cd"}, names)

    def test_every_probe_builds_lints_and_verifies(self):
        for name, man, nodriver, drop, add, ext, withdrv in probe_cases():
            with self.subTest(probe=name):
                src = self.t / name / "setup"
                shutil.copytree(tm.REPO / "ip35/setup", src)
                base = HERE / man if man else tm.REPO / "ip35/setup/manifest.toml"
                text = oemprobe.manifest(base.read_text(), drop, [tuple(a.split("=", 1)) for a in add], nodriver)
                (src / "manifest.toml").write_text(text)
                if "MIPS/TXTSETUP.SIF=txtsetup.sif" in add:
                    adds = ([oemprobe.driver_add((tm.REPO / "ip35/setup/manifest.toml").read_text())] if withdrv else [])
                    adds += [(HERE / e).read_text() for e in ext]
                    sif = oemprobe.extend(tm.SYNTH_SIF, oemprobe.parse_add("".join(adds)))
                    (src / "txtsetup.sif").write_bytes(sif.encode("latin-1"))
                (src / "sgiprbn.txt").write_text("x")
                if name == "oem-fileN":
                    self.assertIn("MIPS/SGIPRBN.TXT=sgiprbn.txt", add)
                builds = {}
                for n in set(re.findall(r'"build:([^"]+)"', text)) | {"hal", "kbd"}:
                    f = self.t / name / ("b-" + n)
                    f.write_bytes(n.encode())
                    builds[n] = str(f)
                self.assertEqual(tm.mkoem.lint(src, self.cd, tm.REPO / "drivers"), [])
                out = self.t / name / "o"
                tm.mkoem.build(src, out, builds, self.cd, drivers_dir=tm.REPO / "drivers")
                (out / "cd" / "$OEM$" / "PROBE.TXT").write_bytes(b"a probe's own tree")
                new = self.t / name / "setup.iso"
                r = subprocess.run(["sh", HERE.parent / "mkiso.sh", new, out / "cd", out / "manifest.toml", "$OEM$/"],
                                   env={**os.environ, "NT_CD": str(self.iso)}, capture_output=True, text=True)
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


if __name__ == "__main__":
    unittest.main()
