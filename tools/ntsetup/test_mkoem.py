import hashlib
import importlib.machinery
import importlib.util
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
loader = importlib.machinery.SourceFileLoader("mkoem", str(HERE / "mkoem"))
mkoem = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkoem", loader))
loader.exec_module(mkoem)
XORRISO = shutil.which("xorriso")
loader = importlib.machinery.SourceFileLoader("mktxtsetup", str(HERE / "mktxtsetup"))
mktxtsetup = importlib.util.module_from_spec(importlib.util.spec_from_loader("mktxtsetup", loader))
loader.exec_module(mktxtsetup)
loader = importlib.machinery.SourceFileLoader("checkinstall", str(HERE / "checkinstall"))
checkinstall = importlib.util.module_from_spec(importlib.util.spec_from_loader("checkinstall", loader))
loader.exec_module(checkinstall)
from test_sifedit import SIF as SYNTH_SIF, sifedit  # noqa: E402

# the CD's paths, as lint reads them: Microsoft's keyboard and frame-buffer drivers stay on it, and no manifest replaces them
CD_PATHS = ["MIPS/SETUPLDR", "MIPS/I8042PRT.SYS", "MIPS/JAZZG364.SYS", "MIPS/KBDUS.DLL", "MIPS/TXTSETUP.SIF", "DRVLIB/STORAGE/RETIRED/X86/WD33C93.SYS"]
INF = "[Version]\nSignature=\"$Windows NT$\"\n[Add]\nCopyFiles=Files\nAddService=ioc3kbd,,Svc\n[Files]\nioc3kbd.sys\n"

# what each family's answer file asks for, as `prepare` laid it over the CD before the manifests: the HAL and OEM files in TEXTMODE, the keyboard
# driver and the display driver in \MIPS
LAYOUTS = {
    "ip22/setup": ["WINDY.DLL", "WD33C93.SYS", "NEWPORT.SYS", "NEWPORT.DLL"],
    "ip30/setup": ["OCTANT.DLL", "MGRAS.SYS", "MGRAS.DLL"],
    "ip32/setup": ["WINDO2.DLL", "CRIME.SYS", "CRIME.DLL"],
    "ip27/setup": ["ORIGINT.DLL"], "ip27/setup-vga": ["ORIGINT.DLL", "BOCHSVGA.SYS"], "ip27/setup-vga-mp": ["ORIGINT.DLL", "BOCHSVGA.SYS"], "ip27/setup-mp": ["ORIGINT.DLL"],
    "ip27/setup-rad4": ["ORIGINT.DLL", "RAD4.SYS", "RAD4DISP.DLL"], "ip27/setup-onyx2": ["ORIGINT.DLL", "KONA.SYS", "KONA.DLL"],
    "ip27/setup-onyx2-server": ["ORIGINT.DLL", "KONA.SYS", "KONA.DLL"],
    "ip27/setup-server": ["ORIGINT.DLL"], "ip27/setup-vga-server": ["ORIGINT.DLL", "BOCHSVGA.SYS"], "ip27/setup-mp-server": ["ORIGINT.DLL"],
    "ip35/setup": ["SINDOWS.DLL"], "ip35/setup-server": ["SINDOWS.DLL"],
}
NET = ["$OEM$/NET/IOC3NET/IOC3NET.SYS", "$OEM$/NET/IOC3NET/OEMSETUP.INF"]
SEEQ = ["$OEM$/NET/SEEQ8003/SEEQ8003.SYS", "$OEM$/NET/SEEQ8003/OEMSETUP.INF"]
MACENET = ["$OEM$/NET/MACENET/MACENET.SYS", "$OEM$/NET/MACENET/OEMSETUP.INF"]
# a serial driver's two files in the OEM tree: the INF that cmdlines.txt runs and the driver beside it, which the INF copies
SER = {n: [f"$OEM$/{n.upper()}/{n.upper()}.SYS", f"$OEM$/{n.upper()}/OEMSETUP.INF"] for n in ("ioc3ser", "maceser", "sccser")}
EXTRA = {"ip27/setup-onyx2": ["$OEM$/AUTOLOGN.INF", "$OEM$/CMDLINES.TXT", "MIPS/KONA.DLL", "MIPS/KONA.SYS"] + NET,
         "ip22/setup": ["$OEM$/$$/SYSTEM32/NEWPTGL.DLL", "$OEM$/CMDLINES.TXT", "$OEM$/NEWPTGL.INF", "$OEM$/POWEROFF.INF", "$OEM$/WELCOME.INF", "MIPS/NEWPORT.DLL", "MIPS/NEWPORT.SYS", *SER["sccser"], *SEEQ],
         "ip32/setup": ["$OEM$/CMDLINES.TXT", "$OEM$/$$/SYSTEM32/CRIMEGL.DLL", "$OEM$/KBDPORT.INF", "$OEM$/OPENGL.INF", "$OEM$/POWEROFF.INF", "MIPS/CRIME.DLL", "MIPS/CRIME.SYS", "MIPS/MACEKBD.SYS", *SER["maceser"], *MACENET],
         "ip35/setup": ["$OEM$/AUTOLOGN.INF", "$OEM$/CMDLINES.TXT", "$OEM$/KBDPORT.INF", "$OEM$/WELCOME.INF", "MIPS/USBOHCI.SYS"],
         "ip35/setup-server": ["$OEM$/CMDLINES.TXT", "$OEM$/KBDPORT.INF", "$OEM$/WELCOME.INF", "MIPS/USBOHCI.SYS"]}
IOC3KBD = ["$OEM$/CMDLINES.TXT", "$OEM$/KBDPORT.INF", "MIPS/IOC3KBD.SYS"]
EXTRA["ip30/setup"] = NET + IOC3KBD + SER["ioc3ser"] + ["$OEM$/$$/SYSTEM32/MGRASGL.DLL", "$OEM$/AUTOLOGN.INF", "$OEM$/OPENGL.INF", "$OEM$/WELCOME.INF", "$OEM$/RAD1/RAD1.DLL",
                                                     "$OEM$/RAD1/RAD1.SYS", "$OEM$/RAD1/UNATTEND.INF", "MIPS/MGRAS.DLL", "MIPS/MGRAS.SYS"]
EXTRA.update({d: NET + IOC3KBD + SER["ioc3ser"] for d in LAYOUTS if d.startswith("ip27/") and not d.startswith("ip27/setup-onyx2")})
for _d in ("ip27/setup", "ip27/setup-vga", "ip27/setup-vga-mp", "ip27/setup-mp", "ip27/setup-mp-server", "ip27/setup-vga-server", "ip27/setup-server"):
    EXTRA[_d] = EXTRA[_d] + ["$OEM$/WELCOME.INF"]
EXTRA["ip27/setup-rad4"] = NET + IOC3KBD + SER["ioc3ser"] + ["$OEM$/WELCOME.INF", "MIPS/RAD4.SYS", "MIPS/RAD4DISP.DLL"]
EXTRA["ip27/setup-onyx2"] = EXTRA["ip27/setup-onyx2"] + ["$OEM$/KBDPORT.INF", "MIPS/IOC3KBD.SYS"] + SER["ioc3ser"]
EXTRA["ip27/setup-onyx2"] = EXTRA["ip27/setup-onyx2"] + ["$OEM$/$$/SYSTEM32/KONAGL.DLL", "$OEM$/OPENGL.INF"]
EXTRA["ip27/setup-onyx2-server"] = EXTRA["ip27/setup-onyx2"]
TAGS = {"ip22": "WINDY.TAG", "ip30": "OCTANT.TAG", "ip27": "ORIGINT.TAG", "ip32": "WINDO2.TAG", "ip35": "SINDOWS.TAG"}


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
    def test_every_family_has_a_layout_and_a_tag(self):
        families = set(mkoem.FAMILY_TAGS)
        self.assertEqual({s.split("/")[0] for s in LAYOUTS}, families)
        self.assertEqual({f: t.lower() for f, t in TAGS.items()}, mkoem.FAMILY_TAGS)

    def test_every_committed_answer_set_is_clean(self):
        sets = sorted(p.parent for p in REPO.glob("ip*/*/manifest.toml"))
        self.assertLessEqual({REPO / s for s in LAYOUTS}, set(sets))
        for src in sets:
            self.assertEqual(mkoem.lint(src), [], src)

    def test_unknown_answer_file_key(self):
        d = self.copy()
        self.edit(d, "winnt.sif", "OemSkipEula = yes", "OemSkipEula = yes\nNoWaitAfterGuiMod = 1")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: [unattended] nowaitafterguimod is not in the key list"])

    def test_every_committed_oem_disk_has_the_one_label_and_its_familys_tag(self):
        for oem in sorted(REPO.glob("ip*/setup*/txtsetup.oem")):
            setup = mkoem.parse_ini(oem.read_text())
            self.assertEqual(mkoem.lint_disks(setup, oem.parts[-3]), [], oem)
            self.assertEqual(mkoem.oem_disks(setup), [(mkoem.OEM_DISK_LABEL, mkoem.FAMILY_TAGS[oem.parts[-3]])], oem)

    def test_a_disk_with_another_label_is_refused(self):
        d = self.copy()
        self.edit(d, "txtsetup.oem", "SGI Windows NT Drivers", "SGI Origin 300 support disk")
        self.assertIn("txtsetup.oem: the disk is labelled 'SGI Origin 300 support disk', not 'SGI Windows NT Drivers'", mkoem.lint(d))

    def test_every_driver_inf_asks_for_the_one_oem_disk(self):
        infs = sorted(REPO.glob("drivers/*/*.inf"))
        labels = {str(p.relative_to(REPO)): mkoem.inf_disk_labels(p.read_text(errors="replace")) for p in infs}
        self.assertGreater(len([v for v in labels.values() if v]), 30)
        self.assertEqual({p: v for p, v in labels.items() if set(v) - {mkoem.OEM_DISK_LABEL}}, {})

    def test_a_driver_inf_with_another_disk_label_is_refused(self):
        drivers = self.t / "drivers"
        shutil.copytree(REPO / "drivers/ioc3net", drivers / "ioc3net")
        inf = drivers / "ioc3net/oemsetup.inf"
        inf.write_text(inf.read_text().replace(mkoem.OEM_DISK_LABEL, "SGI IOC3 Ethernet driver disk"))
        d = {"name": "ioc3net", "class": "net", "sys": "build:ioc3net.sys", "routes": ["unattended"], "type": 1, "start": 3, "group": "NDIS",
             "files": ["drv:ioc3net/oemsetup.inf"]}
        self.assertEqual(mkoem.lint_driver(d, drivers),
                         ["driver ioc3net: drv:ioc3net/oemsetup.inf asks for the disk 'SGI IOC3 Ethernet driver disk', not 'SGI Windows NT Drivers'"])

    def test_two_adapters_of_one_kind_name_both_parameter_sections(self):
        a = mkoem.parse_ini("[Network]\nInstallAdapters = A\n[A]\nioc3net = one, \\d\nioc3net = two, \\d\n")
        self.assertLessEqual({"one", "two"}, mkoem.network_sections(a))

    def test_a_tag_file_of_another_family_is_refused(self):
        setup = mkoem.parse_ini('[Disks]\nd1 = "SGI Windows NT Drivers", \\windy.tag, \\\n')
        self.assertEqual(mkoem.lint_disks(setup, "ip35"), ["txtsetup.oem: the tag file is 'windy.tag', not the ip35 family's 'sindows.tag'"])
        self.assertEqual(mkoem.lint_disks(setup, "ip22"), [])

    def test_a_second_disk_is_refused(self):
        setup = mkoem.parse_ini('[Disks]\nd1 = "SGI Windows NT Drivers", \\sindows.tag, \\\nd2 = "SGI Windows NT Drivers", \\sindows.tag, \\\n')
        self.assertEqual(mkoem.lint_disks(setup, "ip35"), ["txtsetup.oem: [Disks] has 2 disks; there is one OEM disk per family"])

    def test_the_tag_file_is_built_into_textmode_and_the_manifest(self):
        out = self.t / "o"
        mkoem.build(REPO / "ip35/setup", out, fake_builds(self.t, "ip35/setup"))
        self.assertEqual((out / "textmode" / "SINDOWS.TAG").read_bytes(), b"SGI Windows NT Drivers\r\n")
        self.assertIn('dest = "$OEM$/TEXTMODE/SINDOWS.TAG"', (out / "manifest.toml").read_text())
        self.assertFalse((out / "oem.tag").exists())

    def test_a_computer_type_names_an_sgi_product_and_its_board(self):
        d = self.copy()
        for name in ("Origin 300", "SGI Origin 300"):
            self.edit(d, "winnt.sif", 'ComputerType = "SGI Origin 300 (IP35) Multiprocessor"', f'ComputerType = "{name}"')
            self.assertTrue(any("is not an SGI product name and board" in p for p in mkoem.lint(d)), name)
            self.edit(d, "winnt.sif", f'ComputerType = "{name}"', 'ComputerType = "SGI Origin 300 (IP35) Multiprocessor"')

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

    def test_name_not_8_3(self):
        d = self.copy()
        self.edit(d, "manifest.toml", "TEXTMODE/SINDOWS.DLL", "TEXTMODE/SINDOWSXY.DLL")
        self.assertTrue(any("has a name that is not 8.3" in p for p in mkoem.lint(d)))

    def test_the_replaces_flag_is_gone(self):
        d = self.copy()
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "MIPS/OTHER.SYS"\nsource = "txtsetup.oem"\nreplaces = true\n')
        self.assertIn("MIPS/OTHER.SYS: `replaces` is gone; Microsoft's files are not replaced", mkoem.lint(d))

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
        d = self.copy("ip27/setup-mp")
        (d / "cmdlines.txt").write_text('[Commands]\r\n"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\GONE.INF"\r\n')
        self.assertEqual(mkoem.lint(d), ["cmdlines.txt: GONE.INF is not in the tree"])

    def test_the_sections_network_names_are_free_and_an_unnamed_one_is_not(self):
        d = self.copy("ip27/setup-mp")
        self.assertEqual(mkoem.lint(d), [])
        self.edit(d, "winnt.sif", "[ProtocolsSection]", "[Stray]\nKey = 1\n\n[ProtocolsSection]")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: section [stray] is not in the key list"])

    def test_the_adapter_search_section_is_free_and_an_unnamed_one_is_not(self):
        for src in ("ip27/family", "ip35/family"):
            d = self.copy(src)
            self.assertEqual(mkoem.lint(d), [], src)
            self.edit(d, "winnt.sif", "[ProtocolsSection]", "[Stray]\nKey = 1\n\n[ProtocolsSection]")
            self.assertEqual(mkoem.lint(d), ["winnt.sif: section [stray] is not in the key list"], src)
            shutil.rmtree(d)

    def test_an_adapter_inf_under_net_needs_no_cmdlines(self):
        d = self.copy("ip27/setup-mp")
        self.assertIn("$OEM$/NET/IOC3NET/OEMSETUP.INF", (d / "manifest.toml").read_text())
        self.assertEqual(mkoem.lint(d), [])

    def test_no_wait_after_gui_mode_needs_the_autologon(self):
        d = self.copy("ip27/setup-mp")
        self.edit(d, "winnt.sif", "NoWaitAfterTextMode = 1", "NoWaitAfterTextMode = 1\nNoWaitAfterGuiMode = 1")
        self.assertEqual(mkoem.lint(d), ["winnt.sif: NoWaitAfterGuiMode = 1 with no INF that sets AutoAdminLogon leaves Setup at Begin Logon"])


class CdLint(Tree):
    """With the CD's names, lint fails on a Microsoft file's path or name, and on a manifest that still lists stand-ins."""

    def setUp(self):
        super().setUp()
        self.cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)

    def add(self, d, dest):
        (d / "x.bin").write_bytes(b"x")
        with open(d / "manifest.toml", "a") as f:
            f.write(f'\n[[file]]\ndest = "{dest}"\nsource = "x.bin"\n')

    def test_every_committed_family_is_clean_against_a_cd(self):
        for src in LAYOUTS:
            self.assertEqual(mkoem.lint(REPO / src, self.cd), [], src)

    def test_a_replacement_for_a_microsoft_file_is_refused(self):
        d = self.copy("ip27/setup-mp")
        self.add(d, "MIPS/I8042PRT.SYS")
        self.assertEqual(mkoem.lint(d, self.cd), ["MIPS/I8042PRT.SYS is a file on the CD; Microsoft's files are not replaced (only MIPS/TXTSETUP.SIF is extended)"])

    def test_the_legacy_list_is_refused_even_when_it_names_nothing_on_the_cd(self):
        d = self.copy("ip27/setup-mp")
        self.edit(d, "manifest.toml", "\n[[file]]", '\nlegacy_standins = ["MIPS/I8042PRT.SYS"]\n\n[[file]]')
        self.assertEqual(mkoem.lint(d, self.cd), ["legacy_standins is gone; Microsoft's files are not replaced"])

    def test_a_microsoft_file_name_in_another_folder(self):
        d = self.copy()
        self.add(d, "$OEM$/KBDUS.DLL")
        self.assertEqual(mkoem.lint(d, self.cd), ["$OEM$/KBDUS.DLL has the name of a Microsoft file on the CD"])

    def test_the_compressed_form_counts(self):
        cd = mkoem.Cd(["MIPS/OLD.SY_"], "")
        d = self.copy()
        self.add(d, "MIPS/OLD.SYS")
        self.assertIn("MIPS/OLD.SYS has the name of a Microsoft file on the CD", mkoem.lint(d, cd))

    def test_a_file_the_sif_lists_counts_though_the_cd_lacks_it(self):
        d = self.copy()
        self.add(d, "MIPS/OLD.SYS")
        self.assertEqual(mkoem.lint(d, self.cd), ["MIPS/OLD.SYS has the name of a Microsoft file on the CD"])

    def test_another_platforms_file_is_not_a_name_on_this_one(self):
        d = self.copy()
        self.add(d, "$OEM$/TEXTMODE/WD33C93.SYS")
        self.assertEqual(mkoem.lint(d, self.cd), [])


class Drivers(Tree):
    """A [[driver]] table stands for its files, its service and its TXTSETUP.SIF lines."""

    DRIVER = ('\n[[driver]]\nname = "ioc3kbd"\nclass = "keyboard"\nsys = "build:ioc3kbd.sys"\nroutes = ["text"]\ntype = 1\nstart = 1\ngroup = "Pointer Port"\n'
              'identifier = "SGI-IOC3-KEYB"\npointer_identifier = "SGI-IOC3M"\npointer_key = "ioc3ptr"\ndescription = "SGI IOC3 keyboard"\n'
              'pointer_description = "SGI IOC3 pointer"\n')

    # the Indy's keyboard: our identifiers on the real 8042, mapped onto Microsoft's i8042prt entries
    STOCK = ('\n[[driver]]\nname = "ioc2kbd"\nclass = "keyboard"\nroutes = ["text"]\nstock = "i8042prt"\n'
             'identifier = "SGI-IOC2-KEYB"\npointer_identifier = "SGI-IOC2M"\npointer_key = "ioc2ptr"\n')

    def setUp(self):
        super().setUp()
        self.cd = mkoem.Cd(CD_PATHS, SYNTH_SIF)
        self.drv = self.t / "drivers"
        (self.drv / "ioc3kbd").mkdir(parents=True)
        (self.drv / "ioc3kbd" / "oemsetup.inf").write_text(INF)
        (self.drv / "ioc3kbd" / "setup.cmd").write_text("rem")

    def src(self, driver=None):
        """ip35/setup with this class's driver table (or DRIVER given) in place of its own."""
        d = self.copy("ip35/setup")
        text = (d / "manifest.toml").read_text()
        kept = "".join(b for b in re.split(r"(?m)^(?=\[\[)", text) if not b.startswith("[[driver]]"))
        (d / "manifest.toml").write_text(kept + (self.DRIVER if driver is None else driver))
        return d

    def lint(self, d):
        return mkoem.lint(d, self.cd, self.drv)

    def builds(self):
        b = fake_builds(self.t, "ip35/setup")
        (self.t / "b-ioc3kbd.sys").write_bytes(b"ours")
        (self.t / "b-ioc3kbd.dll").write_bytes(b"dll")
        return {**b, "ioc3kbd.sys": str(self.t / "b-ioc3kbd.sys"), "ioc3kbd.dll": str(self.t / "b-ioc3kbd.dll")}

    def test_a_driver_with_no_boot_edit_is_clean(self):
        self.assertEqual(self.lint(self.src()), [])

    def test_the_text_route_puts_the_driver_on_the_cd_under_its_own_name(self):
        out = self.t / "o"
        mkoem.build(self.src(), out, self.builds(), self.cd, drivers_dir=self.drv)
        self.assertEqual((out / "cd/MIPS/IOC3KBD.SYS").read_bytes(), b"ours")
        self.assertFalse((out / "cd/MIPS/I8042PRT.SYS").exists())
        self.assertFalse((out / "cd/MIPS/TXTSETUP.SIF").exists())

    def test_the_built_manifest_lists_the_service_and_where_setup_leaves_the_file(self):
        out = self.t / "o"
        mkoem.build(self.src(), out, self.builds(), self.cd, drivers_dir=self.drv)
        merged = checkinstall.merge([mkoem.tomllib.loads((out / "manifest.toml").read_text())])
        self.assertIn({"name": "ioc3kbd", "start": 1, "type": 1, "group": "Pointer Port"}, merged["service"])
        self.assertIn({"drive": "D", "path": "/WINNT/system32/drivers/ioc3kbd.sys", "sha256": mkoem.sha(self.t / "b-ioc3kbd.sys")}, merged["file"])
        self.assertEqual(mkoem.tomllib.loads((out / "manifest.toml").read_text())["driver"][0]["identifier"], "SGI-IOC3-KEYB")

    def test_the_unattended_route_puts_the_files_in_the_oem_tree(self):
        d = self.src(self.DRIVER.replace('["text"]', '["unattended"]\nfiles = ["drv:ioc3kbd/oemsetup.inf"]\ndll = "build:ioc3kbd.dll"'))
        out = self.t / "o"
        mkoem.build(d, out, self.builds(), self.cd, drivers_dir=self.drv)
        got = sorted("$OEM$/" + str(p.relative_to(out / "cd" / "$OEM$")) for p in (out / "cd" / "$OEM$").rglob("*") if p.is_file() and "TEXTMODE" not in p.parts and "IOC3" in str(p))
        self.assertEqual(got, ["$OEM$/$$/SYSTEM32/DRIVERS/IOC3KBD.SYS", "$OEM$/$$/SYSTEM32/IOC3KBD.DLL", "$OEM$/IOC3KBD/OEMSETUP.INF"])
        self.assertTrue((out / "ls/IOC3KBD/OEMSETUP.INF").is_file())

    def test_a_dll_with_a_name_of_its_own_is_copied_and_installed_under_it(self):
        d = self.src(self.DRIVER.replace('["text"]', '["text", "unattended"]\nfiles = ["drv:ioc3kbd/oemsetup.inf"]\ndll = "build:ioc3disp.dll"'))
        self.assertEqual([x["dest"] for x in mkoem.expand(mkoem.load(d)[1]["driver"][0]) if x["dest"].endswith(".DLL")],
                         ["MIPS/IOC3DISP.DLL", "$OEM$/$$/SYSTEM32/IOC3DISP.DLL"])
        first = [x for x in mkoem.expand(mkoem.load(d)[1]["driver"][0]) if x["dest"] == "MIPS/IOC3DISP.DLL"][0]
        self.assertEqual(first["installed"], ["D:/WINNT/system32/ioc3disp.dll"])

    def test_a_dll_that_is_not_a_short_dll_name_is_refused(self):
        for bad in ("build:ioc3kbd.sys", "build:toolongname.dll", "build:Caps.dll"):
            d = self.src(self.DRIVER.replace('["text"]', '["text"]\ndll = "%s"' % bad))
            self.assertTrue(any("dll is build:NAME.dll" in p for p in self.lint(d)), bad)

    def test_a_stock_keyboard_map_is_clean_and_installs_nothing_of_ours(self):
        d = self.src(self.STOCK)
        self.assertEqual(self.lint(d), [])
        out = self.t / "o"
        mkoem.build(d, out, self.builds(), self.cd, drivers_dir=self.drv)
        built = mkoem.tomllib.loads((out / "manifest.toml").read_text())
        self.assertEqual(built["driver"][0]["stock"], "i8042prt")
        self.assertNotIn("service", built)
        self.assertFalse(any("IOC2" in f["dest"].upper() for f in built["file"]))
        self.assertFalse((out / "cd/MIPS/I8042PRT.SYS").exists())
        self.assertEqual(sifedit.driver_lines(built["driver"], SYNTH_SIF)["Map.Keyboard"], ["ioc2kbd = SGI-IOC2-KEYB"])

    def test_a_stock_keyboard_map_beside_a_driver_of_ours_keeps_the_service_list_to_ours(self):
        out = self.t / "o"
        mkoem.build(self.src(self.STOCK + self.DRIVER.replace("SGI-IOC3", "SGI-IOC4")), out, self.builds(), self.cd, drivers_dir=self.drv)
        built = mkoem.tomllib.loads((out / "manifest.toml").read_text())
        self.assertEqual([s["name"] for s in built["service"]], ["ioc3kbd"])

    def test_lint_fails_on_a_stock_map_that_carries_a_driver_of_ours(self):
        for extra, want in (('sys = "build:ioc3kbd.sys"\n', "sys"), ('start = 1\n', "start"), ('group = "Pointer Port"\n', "group"),
                            ('description = "SGI IOC2 keyboard"\n', "description"), ('files = ["drv:ioc3kbd/oemsetup.inf"]\n', "files")):
            self.assertIn(f"driver ioc2kbd: a stock driver has no {want}; nothing of ours is installed", self.lint(self.src(self.STOCK + extra)), want)

    def test_lint_fails_on_a_wrong_stock_table(self):
        for old, new, want in (
            ('class = "keyboard"', 'class = "display"', "driver ioc2kbd: a stock driver is a keyboard map (class 'display')"),
            ('["text"]', '["text", "unattended"]', "driver ioc2kbd: a stock driver has the text route only (routes ['text', 'unattended'])"),
            ('pointer_key = "ioc2ptr"\n', "", "driver ioc2kbd: pointer_key is missing"),
            ('name = "ioc2kbd"', 'name = "ioc2kbd_long"', "driver ioc2kbd_long: the name is the entry key, so 1 to 8 lower-case letters, digits or _"),
            ('stock = "i8042prt"', 'stock = "kbdhid"', "driver ioc2kbd: the stock service kbdhid is not on the CD"),
        ):
            self.assertIn(want, self.lint(self.src(self.STOCK.replace(old, new))), want)

    def test_lint_fails_on_a_stock_map_with_no_retail_entry_and_on_a_retail_identifier(self):
        self.assertTrue(any("retail entries for service i8042prt" in p for p in self.lint(self.src(self.STOCK)) + mkoem.lint(
            self.src(self.STOCK), mkoem.Cd(CD_PATHS, SYNTH_SIF.replace("i8042prt", "other")), self.drv)))
        self.assertTrue(any("matches the retail pattern" in p for p in self.lint(self.src(self.STOCK.replace("SGI-IOC2-KEYB", "PCAT_ENHANCED")))))

    def test_lint_fails_on_a_stock_service_name(self):
        d = self.src(self.DRIVER.replace('name = "ioc3kbd"', 'name = "i8042prt"'))
        self.assertIn("driver i8042prt: the service name is Microsoft's", self.lint(d))

    def test_lint_fails_on_an_identifier_a_retail_pattern_matches(self):
        d = self.src(self.DRIVER.replace("SGI-IOC3-KEYB", "PCAT_ENHANCED"))
        self.assertTrue(any(p.startswith("identifier: [map.keyboard]") and "matches the retail pattern" in p for p in self.lint(d)))

    def test_lint_fails_on_a_display_identifier_with_a_retail_substring_in_it(self):
        d = self.src(self.DRIVER.replace("keyboard", "display").replace("SGI-IOC3-KEYB", "SGI-S3-X"))
        self.assertTrue(any("matches the retail pattern s3 = '*S3'" in p for p in self.lint(d)))

    def test_lint_fails_on_a_text_driver_and_a_listed_sif(self):
        d = self.src()
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "MIPS/TXTSETUP.SIF"\nsource = "txtsetup.oem"\n')
        self.assertIn("MIPS/TXTSETUP.SIF is listed, and it is built from the [[driver]] tables", self.lint(d))

    def test_lint_fails_on_a_driver_table_that_is_wrong(self):
        for old, new, want in (
            ('class = "keyboard"', 'class = "toaster"', "driver ioc3kbd: class 'toaster' is not one of audio, display, keyboard, net, scsi, serial"),
            ('["text"]', '["applet"]', "driver ioc3kbd: route 'applet' is not built yet"),
            ('class = "keyboard"', 'class = "serial"', "driver ioc3kbd: class serial has no text-mode entry here (only display, keyboard, net, scsi)"),
            ('pointer_key = "ioc3ptr"\n', "", "driver ioc3kbd: a text-mode keyboard driver needs pointer_key"),
            ('group = "Pointer Port"\n', "", "driver ioc3kbd: group is missing"),
            ('name = "ioc3kbd"', 'name = "ioc3kbd_long"', "driver ioc3kbd_long: the name is the service and file name, so 1 to 8 lower-case letters, digits or _"),
            ('sys = "build:ioc3kbd.sys"', 'sys = "ioc3kbd.sys"', "driver ioc3kbd: sys is a binary, so build:NAME"),
            ('["text"]', '["unattended"]', "driver ioc3kbd: the unattended route makes the service with an INF, so files lists it"),
        ):
            self.assertIn(want, self.lint(self.src(self.DRIVER.replace(old, new))), want)

    def test_lint_fails_on_an_inf_that_lacks_the_service(self):
        d = self.src(self.DRIVER.replace('["text"]', '["text", "unattended"]\nfiles = ["drv:ioc3kbd/oemsetup.inf"]'))
        (self.drv / "ioc3kbd" / "oemsetup.inf").write_text("[Files]\nioc3kbd.sys\n")
        self.assertEqual(self.lint(d), ["driver ioc3kbd: drv:ioc3kbd/oemsetup.inf does not name the service ioc3kbd"])
        (self.drv / "ioc3kbd" / "oemsetup.inf").write_text("[Svc]\nAddService = ioc3kbd\n")
        self.assertEqual(self.lint(d), ["driver ioc3kbd: drv:ioc3kbd/oemsetup.inf does not name the file ioc3kbd.sys"])

    def test_lint_fails_on_a_missing_driver_file_and_a_twice_listed_driver(self):
        d = self.src(self.DRIVER.replace('["text"]', '["text", "unattended"]\nfiles = ["drv:ioc3kbd/gone.inf"]') + self.DRIVER)
        bad = self.lint(d)
        self.assertIn("driver ioc3kbd: drv:ioc3kbd/gone.inf is not a file under drivers/", bad)
        self.assertIn("driver ioc3kbd is listed twice", bad)

    def test_lint_takes_a_built_file_in_the_files_list_as_it_is_not_there_yet(self):
        d = self.src(self.DRIVER.replace('["text"]', '["text", "unattended"]\nfiles = ["drv:ioc3kbd/oemsetup.inf", "build:ioc3kbd.sys"]'))
        (self.drv / "ioc3kbd" / "oemsetup.inf").write_text("[Svc]\nAddService = ioc3kbd\nioc3kbd.sys\n")
        self.assertEqual(self.lint(d), [])

    def test_build_dir_finds_a_name_and_an_explicit_path_wins(self):
        bd = self.t / "bd"
        for sub in ("drivers", "hals", "tests"):
            (bd / sub).mkdir(parents=True)
        (bd / "drivers" / "a.sys").write_bytes(b"1")
        (bd / "hals" / "ip35.dll").write_bytes(b"2")
        self.assertEqual(mkoem.resolve_builds({"a.sys", "ip35.dll", "nope.sys", "given"}, {"given": "/x"}, bd),
                         {"a.sys": str(bd / "drivers/a.sys"), "ip35.dll": str(bd / "hals/ip35.dll"), "given": "/x"})
        (bd / "tests" / "a.sys").write_bytes(b"3")
        with self.assertRaises(SystemExit):
            mkoem.resolve_builds({"a.sys"}, {}, bd)

    def test_a_driver_binary_found_in_the_build_dir_builds(self):
        bd = self.t / "bd"
        (bd / "drivers").mkdir(parents=True)
        (bd / "drivers" / "ioc3kbd.sys").write_bytes(b"from the build dir")
        builds = {k: v for k, v in self.builds().items() if k != "ioc3kbd.sys"}
        mkoem.build(self.src(), self.t / "o", builds, self.cd, bd, self.drv)
        self.assertEqual((self.t / "o/cd/MIPS/IOC3KBD.SYS").read_bytes(), b"from the build dir")

    def test_the_origin_200s_keyboard_reaches_the_built_manifest_as_a_driver_and_no_stand_in(self):
        out = self.t / "o"
        mkoem.build(REPO / "ip27/setup-mp", out, fake_builds(self.t, "ip27/setup-mp"), self.cd)
        built = mkoem.tomllib.loads((out / "manifest.toml").read_text())
        self.assertNotIn("legacy_standins", built)
        self.assertEqual([d["name"] for d in built["driver"]], ["ioc3kbd"])


class Legacy(unittest.TestCase):
    def test_no_manifest_lays_a_driver_over_a_microsoft_file(self):
        found = {str(p.parent.relative_to(REPO)) for p in REPO.glob("ip*/setup*/manifest.toml") if "legacy_standins" in p.read_text()}
        self.assertEqual(found, set())

    def test_the_builder_has_no_stand_in_list_of_its_own(self):
        text = (HERE / "mkoem").read_text()
        self.assertNotIn("STAND_INS", text)
        self.assertNotIn('f.get("replaces")', text)


class Ip35Keyboard(unittest.TestCase):
    """The Origin 300 names its keyboard and pointer for the driver table, not for Microsoft's i8042prt."""

    def test_the_tree_reports_the_identifiers_the_driver_table_maps(self):
        tree = (REPO / "devarc/src/ip35.rs").read_text()
        for d in ("ip35/setup", "ip35/setup-server"):
            m = mkoem.load(REPO / d)[1]
            self.assertNotIn("legacy_standins", m, d)
            self.assertEqual([x["name"] for x in m["driver"]], ["usbohci"], d)
            for ident in (m["driver"][0]["identifier"], m["driver"][0]["pointer_identifier"]):
                self.assertIn(f'"{ident}"', tree, d)
        for retail in ("PCAT_ENHANCED", "PS2 MOUSE"):
            self.assertNotIn(retail, tree)

    def test_an_inf_moves_the_service_to_keyboard_port(self):
        for d in ("ip35/setup", "ip35/setup-server"):
            m = mkoem.load(REPO / d)[1]
            self.assertEqual(m["driver"][0]["group"], "Keyboard Port", d)
            self.assertIn("KBDPORT.INF", (REPO / d / "cmdlines.txt").read_text().upper(), d)
            inf = (REPO / d / "inf/kbdport.inf").read_text()
            self.assertIn('Services\\usbohci","Group",0,"Keyboard Port"', inf, d)
            self.assertIn({"dest": "$OEM$/KBDPORT.INF", "source": "inf/kbdport.inf"}, m["file"], d)

    def test_no_i8042prt_file_is_ours(self):
        for d in ("ip35/setup", "ip35/setup-server"):
            m = mkoem.load(REPO / d)[1]
            self.assertFalse([f for f in m.get("file", []) if "I8042PRT" in f["dest"].upper() or "i8042prt" in "".join(f.get("installed", []))], d)


class Build(Tree):
    def test_each_family_assembles_what_prepare_laid_over_the_cd(self):
        for src, tm in LAYOUTS.items():
            out = self.t / src.replace("/", "-")
            mkoem.build(REPO / src, out, fake_builds(self.t, src))
            got = sorted(str(p.relative_to(out / "cd")) for p in (out / "cd").rglob("*") if p.is_file())
            want = sorted(["MIPS/WINNT.SIF", "$OEM$/TEXTMODE/TXTSETUP.OEM", "$OEM$/TEXTMODE/" + TAGS[src.split("/")[0]]] + ["$OEM$/TEXTMODE/" + n for n in tm]
                          + EXTRA.get(src, []))
            self.assertEqual(got, want, src)
            self.assertEqual(sorted(p.name for p in (out / "textmode").iterdir()), sorted(["TXTSETUP.OEM", TAGS[src.split("/")[0]]] + tm), src)

    def test_a_missing_build_file_stops_the_build(self):
        with self.assertRaises(SystemExit):
            mkoem.build(REPO / "ip35/setup", self.t / "o", {})

    def test_manifest_has_each_hash(self):
        mkoem.build(REPO / "ip27/setup-mp", self.t / "o", fake_builds(self.t, "ip27/setup-mp"))
        text = (self.t / "o" / "manifest.toml").read_text()
        self.assertIn(mkoem.sha(self.t / "b-hal"), text)
        self.assertIn('dest = "MIPS/IOC3KBD.SYS"', text)


class Bench(Tree):
    """`--bench` adds the INF that sets the Run value for D:\\BENCH.BAT, and the cmdlines.txt line that runs it, to any family's tree."""
    RUN = '"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\BENCH.INF"'

    def built(self, src):
        out = self.t / src.replace("/", "-")
        mkoem.build(REPO / src, out, fake_builds(self.t, src), bench=True)
        return out

    def test_every_family_lints_clean_as_a_bench_tree(self):
        for src in LAYOUTS:
            self.assertEqual(mkoem.lint(REPO / src, bench=True), [], src)

    def test_a_family_with_a_cmdlines_gets_one_more_line_in_its_own_line_endings(self):
        out = self.built("ip35/setup")
        own = (REPO / "ip35/setup/cmdlines.txt").read_bytes()
        got = (out / "cd/$OEM$/CMDLINES.TXT").read_bytes()
        self.assertTrue(own.endswith(b"\r\n") and got == own + self.RUN.encode() + b"\r\n")
        self.assertEqual((out / "ls/CMDLINES.TXT").read_bytes(), got)

    def test_a_family_with_none_gets_a_cmdlines_that_runs_only_the_bench_inf(self):
        d = self.copy("ip27/setup-mp")
        self.edit(d, "manifest.toml", '[[file]]\ndest = "$OEM$/CMDLINES.TXT"\nsource = "cmdlines.txt"\n\n', "")
        (d / "cmdlines.txt").unlink()
        out = self.t / "none"
        mkoem.build(d, out, fake_builds(self.t, "ip27/setup-mp"), bench=True)
        self.assertEqual((out / "cd/$OEM$/CMDLINES.TXT").read_text(), "[Commands]\n" + self.RUN + "\n")

    def test_the_inf_is_in_both_trees_with_the_run_value_for_the_batch_file(self):
        out = self.built("ip27/setup-mp")
        inf = (out / "ls/BENCH.INF").read_bytes()
        self.assertEqual((out / "cd/$OEM$/BENCH.INF").read_bytes(), inf)
        self.assertEqual(inf, (HERE / "bench/bench.inf").read_bytes())
        text = inf.decode()
        self.assertIn('HKLM,"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run","Bench",0,', text)
        # the guard: a disk whose check left no batch file must not show a missing-file box at logon
        self.assertIn("if exist D:\\BENCH.BAT call D:\\BENCH.BAT", text)

    def test_the_facts_batch_goes_to_the_system_root_and_the_inf_starts_it_from_there(self):
        out = self.built("ip32/setup")
        bat = (HERE / "bench/facts.bat").read_bytes()
        self.assertEqual((out / "cd/$OEM$/$$/FACTS.BAT").read_bytes(), bat)
        self.assertEqual((out / "ls/$$/FACTS.BAT").read_bytes(), bat)
        inf = (out / "ls/BENCH.INF").read_text()
        # %SystemRoot% is expanded by cmd, so the value holds on a disk whose letters shift; the guard keeps a missing file quiet
        self.assertIn('"Facts",0,"cmd /c if exist %SystemRoot%\\FACTS.BAT call %SystemRoot%\\FACTS.BAT"', inf)
        m = tomllib.loads((out / "manifest.toml").read_text())
        facts = next(f for f in m["file"] if f["dest"] == "$OEM$/$$/FACTS.BAT")
        self.assertEqual((facts["sha256"], facts["installed"]), (mkoem.sha(HERE / "bench/facts.bat"), ["D:/WINNT/FACTS.BAT"]))

    def test_a_tree_without_bench_has_no_facts_batch(self):
        out = self.t / "plain"
        mkoem.build(REPO / "ip32/setup", out, fake_builds(self.t, "ip32/setup"))
        self.assertFalse((out / "cd/$OEM$/$$/FACTS.BAT").exists())

    def test_the_built_manifest_hashes_both_new_files_and_the_derived_cmdlines(self):
        out = self.built("ip35/setup")
        m = tomllib.loads((out / "manifest.toml").read_text())
        by = {f["dest"]: f["sha256"] for f in m["file"]}
        self.assertEqual(by["$OEM$/BENCH.INF"], mkoem.sha(out / "cd/$OEM$/BENCH.INF"))
        self.assertEqual(by["$OEM$/CMDLINES.TXT"], mkoem.sha(out / "cd/$OEM$/CMDLINES.TXT"))
        self.assertNotEqual(by["$OEM$/CMDLINES.TXT"], mkoem.sha(REPO / "ip35/setup/cmdlines.txt"))
        self.assertFalse((out / "cmdlines.bench.txt").exists())

    def test_crash_dump_adds_an_inf_that_sets_both_values_and_the_line_that_runs_it(self):
        out = self.t / "dump"
        mkoem.build(REPO / "ip35/setup", out, fake_builds(self.t, "ip35/setup"), bench=True, crashdump=True)
        got = (out / "cd/$OEM$/CMDLINES.TXT").read_bytes()
        own = (REPO / "ip35/setup/cmdlines.txt").read_bytes()
        self.assertEqual(got, own + self.RUN.encode() + b"\r\n" + b'"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\DUMPON.INF"\r\n')
        inf = (out / "ls/DUMPON.INF").read_text()
        for name in ("CrashDumpEnabled", "AutoReboot"):
            self.assertIn(f'HKLM,"SYSTEM\\CurrentControlSet\\Control\\CrashControl","{name}",0x00010001,1', inf)
        self.assertEqual(mkoem.lint(REPO / "ip35/setup", bench=True, crashdump=True), [])
        self.assertIn('dest = "$OEM$/DUMPON.INF"', (out / "manifest.toml").read_text())

    def test_sysbench_adds_the_run_value_for_the_batch_file_in_the_system_directory_and_the_line_that_runs_it(self):
        out = self.t / "sys"
        mkoem.build(REPO / "ip35/setup-fuel", out, fake_builds(self.t, "ip35/setup-fuel"), bench=True, sysbench=True)
        got = (out / "cd/$OEM$/CMDLINES.TXT").read_text()
        self.assertEqual(got.splitlines()[-2:], [self.RUN, '"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\SYSBENCH.INF"'])
        inf = (out / "ls/SYSBENCH.INF").read_text()
        # %SystemRoot% is expanded by cmd, not Setup, so the value does not depend on the system volume's drive letter; the guard keeps a missing file quiet
        self.assertIn('"BenchSys",0,"cmd /c if exist %SystemRoot%\\SYSBENCH.BAT call %SystemRoot%\\SYSBENCH.BAT"', inf)
        self.assertNotIn("D:", inf.split("[SysBench.AddReg]")[1])
        self.assertEqual(mkoem.lint(REPO / "ip35/setup-fuel", bench=True, sysbench=True), [])
        self.assertIn('dest = "$OEM$/SYSBENCH.INF"', (out / "manifest.toml").read_text())
        self.assertFalse((self.built("ip35/setup-fuel") / "cd/$OEM$/SYSBENCH.INF").exists())

    def test_a_bench_tree_without_crash_dump_has_no_crash_inf(self):
        self.assertFalse((self.built("ip35/setup") / "cd/$OEM$/DUMPON.INF").exists())

    def test_without_bench_the_tree_is_unchanged(self):
        out = self.t / "plain"
        mkoem.build(REPO / "ip35/setup", out, fake_builds(self.t, "ip35/setup"))
        self.assertFalse((out / "cd/$OEM$/BENCH.INF").exists())
        self.assertEqual((out / "cd/$OEM$/CMDLINES.TXT").read_bytes(), (REPO / "ip35/setup/cmdlines.txt").read_bytes())

    def test_a_cmdlines_that_already_runs_a_bench_inf_or_has_other_sections_is_refused(self):
        d = self.copy("ip35/setup")
        (d / "cmdlines.txt").write_bytes(b"[Commands]\r\n\".\\BENCH.INF\"\r\n")
        with self.assertRaises(SystemExit) as e:
            mkoem.lint(d, bench=True)
        self.assertIn("already runs", str(e.exception))
        (d / "cmdlines.txt").write_bytes(b"[Commands]\r\n[Other]\r\n")
        with self.assertRaises(SystemExit) as e:
            mkoem.lint(d, bench=True)
        self.assertIn("one [Commands] section", str(e.exception))

    def test_a_tree_that_lists_a_bench_inf_of_its_own_is_a_duplicate(self):
        d = self.copy("ip35/setup")
        (d / "x.inf").write_bytes(b"x")
        with open(d / "manifest.toml", "a") as f:
            f.write('\n[[file]]\ndest = "$OEM$/BENCH.INF"\nsource = "x.inf"\n')
        self.assertIn("$OEM$/BENCH.INF is listed twice", mkoem.lint(d, bench=True))

    def test_the_command_line_takes_the_flag(self):
        self.assertEqual(mkoem.main(["mkoem", "lint", str(REPO / "ip22/setup"), "--bench"]), 0)


class Ip35Disk(Tree):
    def test_ql12160_comes_from_the_cds_txtsetup_sif_and_not_the_oem_disk(self):
        sets = [p.parent for p in REPO.glob("ip35/setup*/manifest.toml") if "ql12160" in p.read_text()]
        self.assertIn(REPO / "ip35/setup-fuel", sets)
        for src in sets:
            out = self.t / src.name
            mkoem.build(src, out, fake_builds(self.t, src.relative_to(REPO)))
            sif = mktxtsetup.make(SYNTH_SIF.encode("latin-1"), (out / "manifest.toml").read_text())
            for line in (b"ql12160 = *QL12160", b"ql12160 = ql12160.sys,4", b"ql12160.sys = 1,,,,,,_x,4,1"):
                self.assertIn(line + b"\r\n", sif, src)
            self.assertTrue((out / "cd/MIPS/QL12160.SYS").is_file(), src)
            self.assertFalse((out / "textmode/QL12160.SYS").exists(), src)
            self.assertNotIn("ql12160", (out / "textmode/TXTSETUP.OEM").read_text().lower(), src)

    def test_the_family_cd_takes_ql12160_from_its_driver_table_and_not_the_oem_disk(self):
        src = REPO / "ip35/family"
        text = (src / "manifest.toml").read_text()
        m = mkoem.load(src)[1]
        files = [f for d in m["driver"] for f in mkoem.expand(d)] + m["file"]
        dests = {f["dest"] for f in files}
        self.assertIn("MIPS/QL12160.SYS", dests)
        self.assertNotIn("$OEM$/TEXTMODE/QL12160.SYS", dests)
        self.assertNotIn("ql12160", (src / "txtsetup.oem").read_text().lower())
        # checkinstall's hash assertion for the installed miniport comes from this
        self.assertIn(["D:/WINNT/system32/drivers/ql12160.sys"], [f.get("installed") for f in files])
        sif = mktxtsetup.make(SYNTH_SIF.encode("latin-1"), text)
        for line in (b"ql12160 = *QL12160", b"ql12160 = ql12160.sys,4", b"ql12160.sys = 1,,,,,,_x,4,1"):
            self.assertIn(line + b"\r\n", sif)

    def test_the_ip35_cd_loads_the_ps2_keyboards_before_usb(self):
        # text mode loads all three in this order and NT reads only the first one's port, which a USB card with no keyboard would take
        sif = mktxtsetup.make(SYNTH_SIF.encode("latin-1"), (REPO / "ip35/family/manifest.toml").read_text())
        at = [sif.index(f"{n} = {n}.sys".encode()) for n in ("ioc3kbd", "ioc4kbd", "usbohci")]
        self.assertEqual(at, sorted(at))


@unittest.skipUnless(XORRISO, "needs xorriso")
class Overlay(Tree):
    """The overlay CD is the user's CD plus the manifest's files and nothing else."""

    def setUp(self):
        super().setUp()
        cd = self.t / "cd"
        (cd / "MIPS").mkdir(parents=True)
        for n in ("SETUPLDR", "I8042PRT.SYS", "JAZZG364.SYS", "KBDUS.DLL"):
            (cd / "MIPS" / n).write_bytes(b"ms-" + n.encode())
        (cd / "MIPS" / "TXTSETUP.SIF").write_bytes(SYNTH_SIF.encode("latin-1"))
        self.iso = self.t / "nt.iso"
        self.xorriso("-outdev", self.iso, "-map", cd, "/", "-commit")
        mkoem.build(REPO / "ip27/setup-mp", self.t / "o", fake_builds(self.t, "ip27/setup-mp"))
        # mkiso.sh extends the CD's TXTSETUP.SIF for the manifest's drivers; the overlay holds the result
        (self.t / "o" / "cd" / "MIPS" / "TXTSETUP.SIF").write_bytes(sifedit.extended(SYNTH_SIF.encode("latin-1"), mkoem.load(REPO / "ip27/setup-mp")[1]["driver"]))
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

    def test_a_manifest_that_replaces_a_microsoft_file_fails(self):
        stage = self.t / "o" / "cd"
        (stage / "MIPS" / "KBDUS.DLL").write_bytes(b"ours")
        self.overlay(stage)
        m = self.t / "o" / "manifest.toml"
        m.write_text(m.read_text() + '\n[[file]]\ndest = "MIPS/KBDUS.DLL"\nsource = "x.bin"\nsha256 = "%s"\n' % hashlib.sha256(b"ours").hexdigest())
        self.assertEqual(self.verify(), ["MIPS/KBDUS.DLL is on the CD; Microsoft's files are not replaced"])

    def test_a_legacy_list_in_the_manifest_fails(self):
        m = self.t / "o" / "manifest.toml"
        m.write_text('legacy_standins = ["MIPS/I8042PRT.SYS"]\n' + m.read_text())
        self.assertEqual(self.verify(), ["legacy_standins is gone; Microsoft's files are not replaced"])

    def test_a_changed_keyboard_driver_of_microsofts_fails(self):
        stage = self.t / "o" / "cd"
        (stage / "MIPS" / "I8042PRT.SYS").write_bytes(b"other")
        self.overlay(stage)
        self.assertEqual(self.verify(), ["MIPS/I8042PRT.SYS is a Microsoft file and differs from the CD's"])


class PowerdownAfterShutdown(unittest.TestCase):
    """The Indy, Indigo2 and Indigo2 Express trees set Winlogon's PowerdownAfterShutdown, or Shut down stops at Winlogon's own box and never reaches the HAL's power-off."""

    def test_these_trees_ship_and_run_an_inf_that_sets_it_and_expect_it_installed(self):
        for d in ("ip22/setup", "ip22/setup-indigo2", "ip22/setup-indigo2-express"):
            m = mkoem.load(REPO / d)[1]
            self.assertIn({"dest": "$OEM$/POWEROFF.INF", "source": "inf/poweroff.inf"}, m["file"], d)
            self.assertIn("128 .\\POWEROFF.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            inf = (REPO / d / "inf/poweroff.inf").read_text()
            self.assertIn('Winlogon","PowerdownAfterShutdown",0,"1"', inf, d)
            want = tomllib.loads((REPO / d / "installed.toml").read_text())["value"]
            self.assertIn({"hive": "software", "key": "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon", "name": "PowerdownAfterShutdown", "expect": "1"}, want, d)


class WelcomeOff(unittest.TestCase):
    """The trees of the Setup checks that wait for the facts turn the Welcome box off: Explorer starts the Run values (bench, facts) only after it closes."""

    def test_these_trees_ship_and_run_an_inf_that_sets_tips_show_to_zero(self):
        for d in ("ip30/setup", "ip30/setup-octane2", "ip27/setup-impact", "ip27/setup-rad4", "ip27/setup-rad4km", "ip27/setup-rad4-server", "ip27/setup-rad4km-server", "ip27/setup-rad4km-mp", "ip27/setup-rad4km-mp-server", "ip32/setup-16", "ip32/setup-32", "ip22/setup", "ip22/setup-indigo2", "ip22/setup-indigo2-express", "ip27/setup", "ip27/setup-vga", "ip27/setup-vga-mp", "ip27/setup-mp", "ip27/setup-mp-server", "ip27/setup-vga-server", "ip27/setup-server"):
            m = mkoem.load(REPO / d)[1]
            self.assertIn({"dest": "$OEM$/WELCOME.INF", "source": "inf/welcome.inf"}, m["file"], d)
            self.assertIn("128 .\\WELCOME.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            self.assertIn('Explorer\\Tips","Show",0x00010001,0', (REPO / d / "inf/welcome.inf").read_text(), d)

    def test_every_ip30_tree_that_logs_on_by_itself_does_the_same(self):
        trees = [d for d in sorted((REPO / "ip30").glob("setup*")) if any(f["dest"] == "$OEM$/AUTOLOGN.INF" for f in mkoem.load(d)[1]["file"])]
        self.assertGreater(len(trees), 4)
        for d in trees:
            self.assertIn({"dest": "$OEM$/WELCOME.INF", "source": "inf/welcome.inf"}, mkoem.load(d)[1]["file"], d.name)
            self.assertIn("128 .\\WELCOME.INF", (d / "cmdlines.txt").read_text(), d.name)
            self.assertIn('Explorer\\Tips","Show",0x00010001,0', (d / "inf/welcome.inf").read_text(), d.name)

    def test_every_ip35_tree_that_logs_on_by_itself_does_the_same(self):
        trees = [d for d in sorted((REPO / "ip35").glob("setup*")) if any(f["dest"] == "$OEM$/AUTOLOGN.INF" for f in mkoem.load(d)[1]["file"])]
        self.assertGreater(len(trees), 10)
        for d in trees:
            self.assertIn({"dest": "$OEM$/WELCOME.INF", "source": "inf/welcome.inf"}, mkoem.load(d)[1]["file"], d.name)
            self.assertIn("128 .\\WELCOME.INF", (d / "cmdlines.txt").read_text(), d.name)
            self.assertIn('Explorer\\Tips","Show",0x00010001,0', (d / "inf/welcome.inf").read_text(), d.name)

    def test_every_ip35_server_tree_does_too_since_its_desktop_check_waits_for_the_facts_after_a_hand_logon(self):
        for n in ("setup-server", "setup-origin350-server", "setup-tezro-server", "setup-onyx350-server"):
            d = REPO / "ip35" / n
            self.assertIn({"dest": "$OEM$/WELCOME.INF", "source": "inf/welcome.inf"}, mkoem.load(d)[1]["file"], n)
            self.assertIn("128 .\\WELCOME.INF", (d / "cmdlines.txt").read_text(), n)
            self.assertIn('Explorer\\Tips","Show",0x00010001,0', (d / "inf/welcome.inf").read_text(), n)


class NoControlPanelBuildAtLogon(unittest.TestCase):
    """userinit starts `control /Build` beside Explorer at every logon unless Winlogon's controlbuild is empty; the pair can lose NT's image-mapping race (D-0040)."""

    def test_the_multiprocessor_families_ship_and_run_an_inf_that_empties_controlbuild(self):
        for d in ("ip27/family", "ip30/family", "ip35/family"):
            self.assertIn({"dest": "$OEM$/WELCOME.INF", "source": "inf/welcome.inf"}, mkoem.load(REPO / d)[1]["file"], d)
            self.assertIn("128 .\\WELCOME.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            self.assertIn('CurrentVersion\\Winlogon","controlbuild",0,""', (REPO / d / "inf/welcome.inf").read_text(), d)


class IcdRegistered(unittest.TestCase):
    """The IMPACT trees install the OpenGL ICD and register it under the display driver's name, as the O2's tree does for crime."""

    def test_the_impact_trees_ship_the_icd_and_an_inf_that_registers_it(self):
        for d in ("ip30/setup", "ip27/setup-impact"):
            m = mkoem.load(REPO / d)[1]
            files = {f["dest"]: f for f in m["file"]}
            self.assertEqual(files["$OEM$/$$/SYSTEM32/MGRASGL.DLL"]["source"], "build:mgrasgl.dll", d)
            self.assertEqual(files["$OEM$/$$/SYSTEM32/MGRASGL.DLL"]["installed"], ["D:/WINNT/system32/mgrasgl.dll"], d)
            self.assertEqual(files["$OEM$/OPENGL.INF"]["source"], "inf/opengl.inf", d)
            self.assertIn("128 .\\OPENGL.INF", (REPO / d / "cmdlines.txt").read_text(), d)
            self.assertIn('OpenGLDrivers","mgras",0,"mgrasgl"', (REPO / d / "inf/opengl.inf").read_text(), d)
            self.assertIn('name = "mgras"\nexpect = "mgrasgl"', (REPO / d / "installed.toml").read_text(), d)

    def test_the_octane2_tree_ships_the_vpro_icd_and_an_inf_that_registers_it(self):
        d = "ip30/setup-octane2"
        files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
        self.assertEqual(files["$OEM$/$$/SYSTEM32/ODSYGL.DLL"]["source"], "build:odsygl.dll")
        self.assertEqual(files["$OEM$/$$/SYSTEM32/ODSYGL.DLL"]["installed"], ["D:/WINNT/system32/odsygl.dll"])
        self.assertEqual(files["$OEM$/OPENGL.INF"]["source"], "inf/opengl.inf")
        self.assertIn("128 .\\OPENGL.INF", (REPO / d / "cmdlines.txt").read_text())
        self.assertIn('OpenGLDrivers","odsy",0,"odsygl"', (REPO / d / "inf/opengl.inf").read_text())
        self.assertIn('name = "odsy"\nexpect = "odsygl"', (REPO / d / "installed.toml").read_text())

    def test_the_onyx2_tree_ships_the_kona_icd_and_an_inf_that_registers_it(self):
        d = "ip27/setup-onyx2"
        files = {f["dest"]: f for f in mkoem.load(REPO / d)[1]["file"]}
        self.assertEqual(files["$OEM$/$$/SYSTEM32/KONAGL.DLL"]["source"], "build:konagl.dll")
        self.assertEqual(files["$OEM$/$$/SYSTEM32/KONAGL.DLL"]["installed"], ["D:/WINNT/system32/konagl.dll"])
        self.assertEqual(files["$OEM$/OPENGL.INF"]["source"], "inf/opengl.inf")
        self.assertIn("128 .\\OPENGL.INF", (REPO / d / "cmdlines.txt").read_text())
        self.assertIn('OpenGLDrivers","kona",0,"konagl"', (REPO / d / "inf/opengl.inf").read_text())
        self.assertIn('name = "kona"\nexpect = "konagl"', (REPO / d / "installed.toml").read_text())


class CdFixture:
    """A small CD of Microsoft's names, the CD built over it, and mkiso.sh run on it."""

    def make_cd(self):
        cd = self.t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        for n in ("SETUPLDR", "I8042PRT.SYS", "KBDUS.DLL"):
            (cd / n).write_bytes(b"ms-" + n.encode())
        (cd / "TXTSETUP.SIF").write_bytes(SYNTH_SIF.encode("latin-1"))
        self.iso = self.t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", self.iso, "-map", self.t / "cd", "/", "-commit"], check=True, capture_output=True)
        self.cd = mkoem.Cd.from_iso(self.iso)
        self.out = self.t / "o"
        self.env = {**os.environ, "NT_CD": str(self.iso)}

    def mkiso(self, *extra, stage=None):
        self.new = self.t / "new.iso"
        return subprocess.run(["sh", HERE / "mkiso.sh", self.new, stage or self.out / "cd", self.out / "manifest.toml", *extra], env=self.env, capture_output=True, text=True)


@unittest.skipUnless(XORRISO, "needs xorriso")
class MkIso(CdFixture, Tree):
    """mkiso.sh builds the CD and checks it against Microsoft's on every build."""

    def setUp(self):
        super().setUp()
        self.make_cd()
        mkoem.build(REPO / "ip27/setup-mp", self.out, fake_builds(self.t, "ip27/setup-mp"), self.cd)

    def test_iso_index_and_read_give_the_files_bytes(self):
        self.assertEqual(mkoem.iso_read(self.iso, "MIPS/KBDUS.DLL"), b"ms-KBDUS.DLL")
        self.assertIn("MIPS/TXTSETUP.SIF", mkoem.iso_index(self.iso))

    def test_a_clean_build_verifies_and_leaves_no_scratch(self):
        r = self.mkiso()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("mkoem: verify: ok", r.stdout)
        self.assertEqual(list(self.t.glob(".mkiso.*")), [])

    def test_a_hand_extended_sif_the_manifest_does_not_list_is_refused(self):
        d = self.copy("ip27/setup")
        text = (d / "manifest.toml").read_text()
        (d / "manifest.toml").write_text("".join(b for b in re.split(r"(?m)^(?=\[\[)", text) if not b.startswith("[[driver]]")))
        mkoem.build(d, self.t / "nodrv", fake_builds(self.t, "ip27/setup"), self.cd)
        self.out = self.t / "nodrv"
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "MIPS" / "TXTSETUP.SIF").write_bytes(sifedit.extend(SYNTH_SIF, {"Map.Keyboard": ["ours = SGI-X"]}).encode("latin-1"))
        r = self.mkiso(stage=stage)
        self.assertEqual(r.returncode, 1)
        self.assertIn("MIPS/TXTSETUP.SIF is not the CD's file plus exactly the manifest's driver lines", r.stderr)
        self.assertFalse(self.new.exists())

    def test_a_changed_microsoft_file_in_the_stage_removes_the_cd(self):
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "MIPS" / "KBDUS.DLL").write_bytes(b"ours")
        r = self.mkiso(stage=stage)
        self.assertEqual(r.returncode, 1)
        self.assertIn("MIPS/KBDUS.DLL is a Microsoft file and differs from the CD's", r.stderr)
        self.assertFalse(self.new.exists())

    def test_a_sif_that_changes_a_line_fails_the_check(self):
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "MIPS" / "TXTSETUP.SIF").write_bytes(SYNTH_SIF.replace("g364     = *G364", "g364     = *G365").encode("latin-1"))
        subprocess.run(["xorriso", "-indev", self.iso, "-outdev", self.t / "bad.iso", "-map", stage, "/", "-commit"], check=True, capture_output=True)
        bad = mkoem.verify(self.out / "manifest.toml", self.iso, self.t / "bad.iso")
        self.assertIn("MIPS/TXTSETUP.SIF differs from the CD's by more than inserted lines", bad)

    def test_an_extra_tree_needs_its_prefix_tolerated(self):
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "$OEM$" / "PROBE.TXT").write_bytes(b"p")
        self.assertIn("$OEM$/PROBE.TXT was added and is not in the manifest", self.mkiso(stage=stage).stderr)
        self.assertEqual(self.mkiso("$OEM$/", stage=stage).returncode, 0)

    def test_a_tolerated_tree_may_replace_a_manifest_file_but_not_a_microsoft_one(self):
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "$OEM$" / "TEXTMODE" / "TXTSETUP.OEM").write_bytes(b"[Disks]\r\n")
        (stage / "MIPS" / "KBDUS.DLL").write_bytes(b"ours")
        self.assertIn("$OEM$/TEXTMODE/TXTSETUP.OEM on the overlay differs from the manifest's hash", self.mkiso(stage=stage).stderr)
        r = self.mkiso("$OEM$/", "MIPS/", stage=stage)
        self.assertEqual(r.returncode, 1)
        self.assertEqual([l for l in r.stderr.splitlines() if "problems" not in l], ["mkoem: MIPS/KBDUS.DLL is a Microsoft file and differs from the CD's"])

    def test_no_manifest_keeps_the_plain_overlay(self):
        new = self.t / "plain.iso"
        r = subprocess.run(["sh", HERE / "mkiso.sh", new, self.out / "cd"], env=self.env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mkoem.iso_read(new, "MIPS/TXTSETUP.SIF"), SYNTH_SIF.encode("latin-1"))


@unittest.skipUnless(XORRISO, "needs xorriso")
class DriverCd(CdFixture, Drivers):
    """The CD built from a driver manifest: TXTSETUP.SIF extended, every other Microsoft file as it was."""

    def setUp(self):
        super().setUp()
        self.make_cd()
        mkoem.build(self.src(), self.out, self.builds(), self.cd, drivers_dir=self.drv)

    def test_the_cd_has_our_driver_and_the_extended_sif_and_verifies(self):
        r = self.mkiso()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("mkoem: verify: ok", r.stdout)
        got, was = mkoem.iso_files(self.new), mkoem.iso_files(self.iso)
        self.assertEqual(sorted(p for p in got if p not in was), ["$OEM$/AUTOLOGN.INF", "$OEM$/CMDLINES.TXT", "$OEM$/KBDPORT.INF", "$OEM$/TEXTMODE/SINDOWS.DLL", "$OEM$/TEXTMODE/SINDOWS.TAG", "$OEM$/TEXTMODE/TXTSETUP.OEM",
                                                                   "$OEM$/WELCOME.INF", "MIPS/IOC3KBD.SYS", "MIPS/WINNT.SIF"])
        self.assertEqual(sorted(p for p in was if got[p] != was[p]), ["MIPS/TXTSETUP.SIF"])
        new = mkoem.iso_read(self.new, "MIPS/TXTSETUP.SIF")
        self.assertTrue(sifedit.added_only(mkoem.iso_read(self.iso, "MIPS/TXTSETUP.SIF"), new))
        self.assertIn(b"ioc3kbd = ioc3kbd.sys,4\r\n", new)
        self.assertEqual(list(self.t.glob(".mkiso.*")), [])

    def test_a_stock_keyboard_map_builds_a_cd_that_verifies_with_microsofts_driver_untouched(self):
        d = self.src(self.STOCK)
        mkoem.build(d, self.out, self.builds(), self.cd, drivers_dir=self.drv)
        r = self.mkiso()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        got, was = mkoem.iso_files(self.new), mkoem.iso_files(self.iso)
        self.assertEqual(sorted(p for p in was if got[p] != was[p]), ["MIPS/TXTSETUP.SIF"])
        self.assertFalse(any("IOC2" in p for p in got))
        new = mkoem.iso_read(self.new, "MIPS/TXTSETUP.SIF")
        self.assertIn(b"ioc2kbd = SGI-IOC2-KEYB\r\n", new)
        self.assertIn(b'ioc2ptr = "Mouse Port Mouse",files.i8042,i8042prt\r\n', new)
        self.assertEqual(mkoem.iso_read(self.new, "MIPS/I8042PRT.SYS"), b"ms-I8042PRT.SYS")

    def test_a_stock_map_whose_sif_lacks_the_lines_fails_verify(self):
        mkoem.build(self.src(self.STOCK), self.t / "s", self.builds(), self.cd, drivers_dir=self.drv)
        subprocess.run(["xorriso", "-indev", self.iso, "-outdev", self.t / "plain.iso", "-map", self.t / "s" / "cd", "/", "-commit"], check=True, capture_output=True)
        self.assertEqual(mkoem.verify(self.t / "s" / "manifest.toml", self.iso, self.t / "plain.iso"),
                         ["MIPS/TXTSETUP.SIF is not the CD's file plus exactly the manifest's driver lines"])

    def test_a_sif_without_the_drivers_lines_fails_the_check(self):
        subprocess.run(["xorriso", "-indev", self.iso, "-outdev", self.t / "plain.iso", "-map", self.out / "cd", "/", "-commit"], check=True, capture_output=True)
        bad = mkoem.verify(self.out / "manifest.toml", self.iso, self.t / "plain.iso")
        self.assertEqual(bad, ["MIPS/TXTSETUP.SIF is not the CD's file plus exactly the manifest's driver lines"])

    def test_an_extra_inserted_line_fails_the_check(self):
        sif = sifedit.extended(mkoem.iso_read(self.iso, "MIPS/TXTSETUP.SIF"), mkoem.load(self.src())[1]["driver"])
        stage = self.t / "stage"
        shutil.copytree(self.out / "cd", stage)
        (stage / "MIPS" / "TXTSETUP.SIF").write_bytes(sif.replace(b"[Keyboard]\r\n", b"[Keyboard]\r\nsmuggled = 1\r\n", 1))
        self.assertIn(b"smuggled", (stage / "MIPS" / "TXTSETUP.SIF").read_bytes())
        subprocess.run(["xorriso", "-indev", self.iso, "-outdev", self.t / "extra.iso", "-map", stage, "/", "-commit"], check=True, capture_output=True)
        self.assertEqual(mkoem.verify(self.out / "manifest.toml", self.iso, self.t / "extra.iso"), ["MIPS/TXTSETUP.SIF is not the CD's file plus exactly the manifest's driver lines"])

    @unittest.skipUnless(shutil.which("mcopy"), "needs mtools")
    def test_prepare_takes_build_names_from_the_build_dir_and_extends_the_sif(self):
        d = self.src()
        (d / "manifest.toml").write_text((d / "manifest.toml").read_text().replace("build:hal", "build:ip35.dll"))
        bd = self.t / "bd"
        (bd / "drivers").mkdir(parents=True)
        (bd / "hals").mkdir()
        (bd / "drivers" / "ioc3kbd.sys").write_bytes(b"ours")
        (bd / "hals" / "ip35.dll").write_bytes(b"hal")
        env = {**self.env, "MTOOLS_SKIP_CHECK": "1", "SETUP": str(d), "BUILD": str(bd)}
        r = subprocess.run(["bash", HERE / "prepare", self.t / "m"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn(b"ioc3kbd = ioc3kbd.sys,4", mkoem.iso_read(self.t / "m" / "setup.iso", "MIPS/TXTSETUP.SIF"))
        self.assertEqual(mkoem.iso_read(self.t / "m" / "setup.iso", "MIPS/I8042PRT.SYS"), b"ms-I8042PRT.SYS")
        # the local source holds what the CD does, so text mode finds the driver and the extended file there
        ls = subprocess.run(["mdir", "-b", "-i", f"{self.t / 'm' / 'disk.raw'}@@{12320 * 512}", "::$WIN_NT$.~LS/MIPS"], env=env, capture_output=True, text=True)
        self.assertIn("IOC3KBD.SYS", ls.stdout.upper())

    def test_prepare_refuses_a_driver_named_like_a_microsoft_file(self):
        d = self.src(self.DRIVER.replace('name = "ioc3kbd"', 'name = "i8042prt"'))
        env = {**self.env, "SETUP": str(d), "HAL": str(self.t / "b-hal"), "BUILD": str(self.t)}
        r = subprocess.run(["bash", HERE / "prepare", self.t / "m"], env=env, capture_output=True, text=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("MIPS/I8042PRT.SYS is a file on the CD", r.stderr)
        self.assertFalse((self.t / "m" / "setup.iso").exists())



@unittest.skipUnless(XORRISO and shutil.which("mcopy"), "needs xorriso and mtools")
class Prepare(Tree):
    """prepare lays the manifest's files over the CD, checks the overlay and stages the local source."""

    def drivers_dir(self, b):
        """A build directory whose drivers/ holds the adapter driver the Origin 200 trees take from the build."""
        (self.t / "drivers").mkdir(exist_ok=True)
        for n in ("ioc3net.sys", "ioc3kbd.sys", "ioc3ser.sys"):
            shutil.copy(b[n], self.t / "drivers" / n)
        return str(self.t)

    def test_overlay_cd_and_local_source(self):
        cd = self.t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        (cd / "KBDUS.DLL").write_bytes(b"kbd")
        (cd / "I8042PRT.SYS").write_bytes(b"ms")
        (cd / "TXTSETUP.SIF").write_bytes(SYNTH_SIF.encode("latin-1"))
        iso = self.t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", iso, "-map", self.t / "cd", "/", "-commit"], check=True, capture_output=True)
        b = fake_builds(self.t, "ip27/setup-mp")
        env = {**os.environ, "MTOOLS_SKIP_CHECK": "1", "NT_CD": str(iso), "HAL": b["hal"], "BUILD": self.drivers_dir(b), "SETUP": str(REPO / "ip27/setup-mp")}
        r = subprocess.run(["bash", HERE / "prepare", self.t / "m"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(sorted(p for p in mkoem.iso_files(self.t / "m" / "setup.iso") if "/" in p and "KBDUS" not in p),
                         ["$OEM$/CMDLINES.TXT", "$OEM$/IOC3SER/IOC3SER.SYS", "$OEM$/IOC3SER/OEMSETUP.INF", "$OEM$/KBDPORT.INF", "$OEM$/NET/IOC3NET/IOC3NET.SYS", "$OEM$/NET/IOC3NET/OEMSETUP.INF", "$OEM$/TEXTMODE/ORIGINT.DLL", "$OEM$/TEXTMODE/ORIGINT.TAG",
                          "$OEM$/TEXTMODE/TXTSETUP.OEM", "$OEM$/WELCOME.INF", "MIPS/I8042PRT.SYS", "MIPS/IOC3KBD.SYS", "MIPS/TXTSETUP.SIF", "MIPS/WINNT.SIF"])
        ls = subprocess.run(["mdir", "-b", "-i", f"{self.t / 'm' / 'disk.raw'}@@{12320 * 512}", "::$WIN_NT$.~LS/$OEM$/TEXTMODE"], env=env, capture_output=True, text=True)
        self.assertIn("ORIGINT.DLL", ls.stdout.upper())

    def test_bench_puts_the_inf_and_its_command_in_the_cd_and_the_local_source(self):
        cd = self.t / "cd" / "MIPS"
        cd.mkdir(parents=True)
        (cd / "KBDUS.DLL").write_bytes(b"kbd")
        (cd / "I8042PRT.SYS").write_bytes(b"ms")
        (cd / "TXTSETUP.SIF").write_bytes(SYNTH_SIF.encode("latin-1"))
        iso = self.t / "nt.iso"
        subprocess.run(["xorriso", "-outdev", iso, "-map", self.t / "cd", "/", "-commit"], check=True, capture_output=True)
        b = fake_builds(self.t, "ip27/setup-mp")
        env = {**os.environ, "MTOOLS_SKIP_CHECK": "1", "NT_CD": str(iso), "HAL": b["hal"], "BUILD": self.drivers_dir(b), "SETUP": str(REPO / "ip27/setup-mp"), "BENCH": "1"}
        r = subprocess.run(["bash", HERE / "prepare", self.t / "m"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        on_cd = mkoem.iso_files(self.t / "m" / "setup.iso")
        self.assertIn("$OEM$/BENCH.INF", on_cd)
        self.assertIn("$OEM$/CMDLINES.TXT", on_cd)
        ls = subprocess.run(["mdir", "-b", "-i", f"{self.t / 'm' / 'disk.raw'}@@{12320 * 512}", "::$WIN_NT$.~LS/$OEM$"], env=env, capture_output=True, text=True)
        self.assertIn("BENCH.INF", ls.stdout.upper())
        self.assertIn("CMDLINES.TXT", ls.stdout.upper())


class Assertions(Tree):
    """What the built manifest asks checkinstall for, beyond files and services."""

    def built(self, src, **kw):
        out = self.t / "o"
        mkoem.build(REPO / src, out, fake_builds(self.t, src), **kw)
        return tomllib.loads((out / "manifest.toml").read_text())

    def test_a_bench_tree_asserts_its_run_value(self):
        key = "\\Microsoft\\Windows\\CurrentVersion\\Run"
        want = {"hive": "software", "key": key, "name": "Bench", "expect": "cmd /c if exist D:\\BENCH.BAT call D:\\BENCH.BAT"}
        self.assertIn(want, self.built("ip32/setup", bench=True)["value"])
        self.assertNotIn("Bench", [v["name"] for v in self.built("ip32/setup")["value"]])

    def test_an_answered_display_asserts_its_device0_drivers(self):
        for src, service, dll in (("ip32/setup", "crime", "crime"), ("ip27/setup-rad4", "rad4", "rad4disp")):
            self.assertIn({"hive": "system", "key": f"\\ControlSet001\\Services\\{service}\\Device0", "name": "InstalledDisplayDrivers", "expect": [dll]},
                          self.built(src)["value"], src)

    def test_an_installed_adapter_asserts_its_bus_type(self):
        for src, service, bus in (("ip32/setup", "macenet", 0), ("ip27/setup", "ioc3net", 5), ("ip22/setup", "seeq8003", 0), ("ip35/setup-origin350-up", "bcm570x", 5)):
            self.assertEqual(self.built(src)["adapter"], [{"service": service, "bustype": bus}], src)


    def test_every_committed_answer_set_gives_its_assertions(self):
        for src in sorted(p.parent for p in REPO.glob("ip*/setup*/manifest.toml")):
            man = mkoem.load(src)[1]
            files = man.get("file", []) + [f for d in man.get("driver", []) for f in mkoem.expand(d)]
            answers = mkoem.parse_ini((src / "winnt.sif").read_text())
            tables = [t for t, _ in mkoem.expected(src, files, mkoem.DRIVERS, False)]
            self.assertEqual("adapter" in tables, "installadapters" in answers.get("network", {}), src)


class Scsi(Tree):
    DRIVER = ('\n[[driver]]\nname = "ql12160"\nclass = "scsi"\nsys = "build:ql12160.sys"\nroutes = ["text"]\ntype = 1\nstart = 0\ngroup = "SCSI miniport"\n'
              'identifier = "QL12160"\ndescription = "SGI ISP12160 SCSI Controller"\n')

    def test_a_scsi_driver_goes_on_the_cd_and_into_txtsetup_sif(self):
        d = self.copy("ip35/setup")
        with (d / "manifest.toml").open("a") as f:
            f.write(self.DRIVER)
        self.assertEqual(mkoem.lint(d), [])
        builds = {**fake_builds(self.t, "ip35/setup"), "ql12160.sys": str(self.t / "b-ql12160.sys")}
        (self.t / "b-ql12160.sys").write_bytes(b"ql")
        out = self.t / "o"
        mkoem.build(d, out, builds)
        self.assertEqual((out / "cd/MIPS/QL12160.SYS").read_bytes(), b"ql")
        sif = sifedit.extended(SYNTH_SIF.encode("latin-1"), sifedit.text_tables(tomllib.loads((out / "manifest.toml").read_text())))
        for line in (b"ql12160 = *QL12160", b"ql12160 = ql12160.sys,4", b'ql12160 = "SGI ISP12160 SCSI Controller"'):
            self.assertIn(line, sif)


if __name__ == "__main__":
    unittest.main()
