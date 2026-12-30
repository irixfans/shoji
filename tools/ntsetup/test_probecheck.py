import importlib.machinery
import importlib.util
import pathlib
import struct
import subprocess
import unittest
from unittest import mock
import zlib

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("probecheck", str(HERE / "probecheck"))
probecheck = importlib.util.module_from_spec(importlib.util.spec_from_loader("probecheck", loader))
loader.exec_module(probecheck)


def run(files, hive=None, keys=None):
    """The verdicts for a disk holding FILES, a dict of (drive, path) to bytes; KEYS is {key: [subkeys]} for the SYSTEM hive."""
    read = lambda d, p: files.get((d, p))
    listing = lambda d: [p for (dd, p) in files if dd == d]
    return {q: (v, ev) for q, v, ev in probecheck.verdicts(read, listing, lambda name, key: (hive or {}).get(key, {}), lambda name, key: (keys or {}).get(key, []))}


class Verdicts(unittest.TestCase):
    def test_empty_disk_answers_no_to_every_copy(self):
        v = run({})
        self.assertTrue(v)
        self.assertEqual({a for a, _ in v.values()} - {"no"}, {"yes"})  # only "the local source is gone" holds
        self.assertEqual([q for q, (a, _) in v.items() if a == "yes"], ["the local source $WIN_NT$.~LS is gone from D:"])

    def test_copy_from_local_source_names_its_tree(self):
        v = run({("D", "/WINNT/PROBE/SOURCE.TXT"): b"from the ls tree\r\n", ("D", "/PRBC.TXT"): b"x"})
        self.assertEqual(v["$OEM$\\$$ copies a file to %SystemRoot% in a new directory"][0], "yes")
        self.assertEqual(v["a file in both trees comes from the local source, not the CD"][0], "yes")

    def test_copy_from_cd_tree_is_not_the_local_source(self):
        v = run({("D", "/WINNT/PROBE/SOURCE.TXT"): b"from the cd tree\r\n"})
        self.assertEqual(v["a file in both trees comes from the local source, not the CD"][0], "no")

    def test_leftover_local_source_is_found(self):
        v = run({("D", "/$WIN_NT$.~LS/MIPS/X"): b"x"})
        self.assertEqual(v["the local source $WIN_NT$.~LS is gone from D:"][0], "no")

    def test_cmdlines_running_directory_is_quoted(self):
        v = run({("D", "/PRBCMD1.TXT"): b"D:\\$WIN_NT$.~LS\\$OEM$\r\n"})
        self.assertEqual(v["cmdlines.txt runs"], ("yes", "D:/PRBCMD1.TXT says the running directory is 'D:\\$WIN_NT$.~LS\\$OEM$'"))

    def test_registry_marks_need_the_exact_value(self):
        v = run({}, {"\\SgiProbe": {"inf": "ran"}})
        self.assertEqual(v["rundll32 setupapi,InstallHinfSection from cmdlines.txt runs an INF"][0], "yes")
        self.assertEqual(v["regedit /s from cmdlines.txt imports a file"][0], "no")

    def test_autologon_values_are_read_from_winlogon(self):
        key = "\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon"
        v = run({}, {key: {"AutoAdminLogon": "1", "DefaultUserName": "Administrator", "DefaultPassword": ""}})
        self.assertEqual(v["Winlogon is set to log Administrator on by itself"][0], "yes")
        self.assertEqual(run({}, {key: {"AutoAdminLogon": "0", "DefaultUserName": "Administrator"}})["Winlogon is set to log Administrator on by itself"][0], "no")

    def test_net_folder_found_on_either_volume(self):
        v = run({("C", "/NETSTUFF/PRBNET.TXT"): b"x"})
        self.assertEqual(v["$OEM$\\Net is copied somewhere that survives Setup"], ("yes", "PRBNET.TXT at C:/NETSTUFF/PRBNET.TXT"))


class OemVerdicts(unittest.TestCase):
    SVC = "\\ControlSet001\\Services"

    def test_a_service_is_found_by_its_key_and_quotes_its_values(self):
        v = run({}, {self.SVC + "\\prbq": {"Group": "Base", "Start": "dword:00000003"}}, {self.SVC: ["Prbq", "Serial"]})
        self.assertEqual(v["service prbq is in the SYSTEM hive"], ("yes", "Group=Base, Start=dword:00000003"))
        self.assertEqual(v["service Serial is in the SYSTEM hive"], ("yes", "no such key"))
        self.assertEqual(v["service ioc3kbd is in the SYSTEM hive"][0], "no")

    def test_a_driver_file_is_found_on_either_volume_whatever_its_case(self):
        v = run({("D", "/WINNT/system32/drivers/IOC3KBD.SYS"): b"x"})
        self.assertEqual(v["ioc3kbd.sys is on the disk"], ("yes", "D:/WINNT/system32/drivers/IOC3KBD.SYS"))
        self.assertEqual(v["prbq.sys is on the disk"], ("no", "on neither volume"))


class Behaviour(unittest.TestCase):
    SVC = "\\ControlSet001\\Services"

    def run_(self, hive=None, keys=None, files=None, events=()):
        read = lambda d, p: (files or {}).get((d, p))
        out = probecheck.behaviour_verdicts(read, lambda n, k: (hive or {}).get(k, {}), lambda n, k: (keys or {}).get(k, []), list(events))
        return {q: (v, ev) for q, v, ev in out}

    @staticmethod
    def record(source, event_id, *strings, computer="PROBE"):
        z = lambda t: t.encode("utf-16-le") + b"\0\0"
        head = z(source) + z(computer)
        body = b"".join(z(t) for t in strings)
        size = 56 + len(head) + len(body) + 4
        fixed = struct.pack("<I4sIIIIHHHHIIIIII", size, b"LfLe", 1, 0, 0, 0xC0060000 | event_id, 1, len(strings), 0, 0, 0,
                            56 + len(head), 0, 0, 0, 0)
        return fixed + head + body + struct.pack("<I", size)

    def test_event_records_give_source_id_and_strings(self):
        data = b"\0" * 48 + self.record("Serial", 11, "", "COM2") + self.record("EventLog", 6005)
        self.assertEqual(probecheck.event_records(data), [("Serial", 11, ["", "COM2"]), ("EventLog", 6005, [])])

    def test_adapter_service_is_the_numbered_one(self):
        v = self.run_(keys={self.SVC: ["ioc3net", "ioc3net1", "Serial"]},
                      hive={self.SVC + "\\ioc3net1\\Parameters": {"BusType": "dword:00000005"}})
        self.assertEqual(v["Setup names the adapter's service"], ("yes", "ioc3net1; BusType=dword:00000005"))

    def test_network_keys_answered_is_the_adapters_address(self):
        key = self.SVC + "\\ioc3net1\\Parameters\\Tcpip"
        keys = {self.SVC: ["ioc3net1"]}
        v = self.run_(keys=keys, hive={key: {"IPAddress": ["198.51.100.2"], "EnableDHCP": "dword:00000000"}})
        self.assertEqual(v["the answer file's [Network] keys bound TCP/IP to the adapter"][0], "yes")
        v = self.run_(keys=keys, hive={key: {"IPAddress": ["0.0.0.0"], "EnableDHCP": "dword:00000001"}})
        self.assertEqual(v["the answer file's [Network] keys bound TCP/IP to the adapter"][0], "no")

    def test_device0_from_the_sif_needs_the_marker(self):
        q = "a TXTSETUP.SIF [Config] section writes the display's Device0"
        v = self.run_(keys={self.SVC: ["cirrus"]}, hive={self.SVC + "\\cirrus": {"Start": "dword:00000001"}})
        self.assertEqual(v[q], ("no", "service cirrus exists, Start dword:00000001, Device0 values none"))
        self.assertEqual(self.run_()[q], ("no", "service cirrus is absent, Start None, Device0 values none"))
        v = self.run_(keys={self.SVC: ["cirrus"]}, hive={self.SVC + "\\cirrus\\Device0": {"SgiProbe": "dword:00000001"}})
        self.assertEqual(v[q][0], "yes")

    def test_resource_query_status_is_quoted(self):
        hive = {self.SVC + "\\ioc3net1\\Parameters": {"ProbeResourceStatus": "dword:c00000bb", "ProbeResourceLength": "dword:00000000"}}
        v = self.run_(keys={self.SVC: ["ioc3net1"]}, hive=hive)
        self.assertEqual(v["NdisMQueryAdapterResources gives the PCI adapter a resource list"], ("no", "status dword:c00000bb, length dword:00000000"))
        self.assertEqual(self.run_()["NdisMQueryAdapterResources gives the PCI adapter a resource list"], ("no", "not recorded"))

    def test_serial_events_separate_the_claimed_port_from_the_debuggers(self):
        v = self.run_(events=[("Serial", 1, ["", "COM1"]), ("Serial", 11, ["", "COM2"])])
        self.assertEqual(v["stock Serial skips a port already claimed"], ("yes", "event 11 for COM2"))
        self.assertEqual(v["stock Serial skips the debugger's port"], ("yes", "event 1 for COM1"))
        self.assertEqual(self.run_()["stock Serial skips a port already claimed"][0], "no")

    def test_the_display_applet_install_is_read_from_the_service_and_the_file(self):
        q = "the Display applet installs our INF"
        hive = {self.SVC + "\\bochsvga\\Device0": {"InstalledDisplayDrivers": ["framebuf"]}}
        files = {("D", "/WINNT/system32/drivers/bochsvga.sys"): b"x"}
        self.assertEqual(self.run_(hive=hive, files=files)[q][0], "yes")
        self.assertEqual(self.run_(hive=hive)[q][0], "no")


class CompareCds(unittest.TestCase):
    SRC = {"/MIPS/I8042PRT.SYS": (36272, "aa"), "/MIPS/TXTSETUP.SIF": (100, "bb"), "/MIPS/HAL.DLL": (5, "cc")}

    def test_an_overlay_that_adds_and_extends_only_is_reported_as_such(self):
        built = dict(self.SRC, **{"/MIPS/TXTSETUP.SIF": (120, "b2"), "/MIPS/IOC3KBD.SYS": (9, "dd")})
        v = {q: (ok, ev) for q, ok, ev in probecheck.compare_cds(self.SRC, built)}
        same = v["every Microsoft file is on the built CD with the same size and sha256"]
        self.assertFalse(same[0])
        self.assertIn("/MIPS/TXTSETUP.SIF", same[1])
        self.assertTrue(v["the built CD adds files Microsoft's does not have"][0])
        self.assertTrue(v["MIPS/I8042PRT.SYS on the built CD is Microsoft's own"][0])

    def test_a_stand_in_at_the_keyboard_name_is_caught(self):
        built = dict(self.SRC, **{"/MIPS/I8042PRT.SYS": (19968, "ee")})
        v = {q: ok for q, ok, _ in probecheck.compare_cds(self.SRC, built)}
        self.assertFalse(v["MIPS/I8042PRT.SYS on the built CD is Microsoft's own"])
        self.assertFalse(v["every Microsoft file is on the built CD with the same size and sha256"])

    def test_a_missing_file_is_caught(self):
        built = {k: v for k, v in self.SRC.items() if k != "/MIPS/HAL.DLL"}
        v = {q: (ok, ev) for q, ok, ev in probecheck.compare_cds(self.SRC, built)}
        self.assertFalse(v["every Microsoft file is on the built CD with the same size and sha256"][0])


class IsoHashes(unittest.TestCase):
    def test_a_read_only_extraction_is_removed_again(self):
        import os, stat, tempfile
        made = []
        real = subprocess.run

        def fake(args, **kw):
            if args[0] == "xorriso":
                root = pathlib.Path(args[-1])
                (root / "MIPS").mkdir(parents=True)
                (root / "MIPS" / "A.SYS").write_bytes(b"x")
                os.chmod(root / "MIPS", stat.S_IRUSR | stat.S_IXUSR)
                made.append(root)
                return None
            return real(args, **kw)

        with tempfile.TemporaryDirectory() as scratch:
            with mock.patch.object(probecheck.subprocess, "run", fake):
                got = probecheck.iso_hashes("x.iso", scratch)
            self.assertEqual(got["/MIPS/A.SYS"][0], 1)
            self.assertFalse(made[0].exists())
            self.assertEqual(list(pathlib.Path(scratch).iterdir()), [])


class Values(unittest.TestCase):
    def test_strings_and_dwords_are_read_from_lsval(self):
        out = '"inf"="ran"\n"Show"=dword:00000000\n"blob"=hex(3):41,00\n"empty"=""\n'
        self.assertEqual(probecheck.parse_lsval(out), {"inf": "ran", "Show": "dword:00000000", "empty": ""})

    def test_multi_strings_and_escaped_backslashes_are_read(self):
        # hivexsh's forms, as read from a Setup disk
        out = '"Bench"="if exist D:\\\\BENCH.BAT"\n"InstalledDisplayDrivers"=hex(7):63,00,72,00,69,00,00,00,00,00\n'
        self.assertEqual(probecheck.parse_lsval(out), {"Bench": "if exist D:\\BENCH.BAT", "InstalledDisplayDrivers": ["cri"]})


class Snapshot(unittest.TestCase):
    def test_files_holding_answer_file_text_are_found(self):
        files = {("D", "/WINNT/SYSTEM32/$WINNT$.INF"): b"[UserData]\r\nComputerName = PROBE\r\n",
                 ("D", "/WINNT/SYSTEM32"): b"ComputerName",  # a directory entry: mcopy of it prints junk
                 ("D", "/WINNT/SYSTEM32/OTHER.TXT"): b"nothing here",
                 ("D", "/WINNT/SYSTEM32/BIG.DLL"): b"ComputerName",
                 ("C", "/BOOT.INI"): b"computername in lower case"}
        read = lambda d, p: files.get((d, p))
        listing = lambda d: [p for (dd, p) in files if dd == d]
        self.assertEqual(probecheck.holders(read, listing, [b"ComputerName"]), ["C:/BOOT.INI", "D:/WINNT/SYSTEM32/$WINNT$.INF"])


def cab(payload, name=b"X.INF"):
    """A one-file MSZIP cabinet holding PAYLOAD, the way the CD's .IN_ files are laid out."""
    comp = zlib.compressobj(9, zlib.DEFLATED, -15)
    blk = b"CK" + comp.compress(payload) + comp.flush()
    files = struct.pack("<IIHHHH", len(payload), 0, 0, 0, 0, 0) + name + b"\0"
    files_off = 36 + 8
    data_off = files_off + len(files)
    header = b"MSCF" + struct.pack("<IIIIIBBHHHHH", 0, 0, 0, files_off, 0, 3, 1, 1, 1, 0, 0, 0)
    folder = struct.pack("<IHH", data_off, 1, 1)
    return header + folder + files + struct.pack("<IHH", 0, len(blk), len(payload)) + blk


class CdVerdicts(unittest.TestCase):
    SIF = b"[Map.Keyboard]\r\nSTANDARD = PCAT_ENHANCED\r\n[Keyboard]\r\nSTANDARD = \"x\",files.i8042,i8042prt\r\n[files.i8042]\r\ni8042prt.sys,4\r\n[KeysToAdd]\r\n  ControlSet, \"Services\\a\", Values.a\r\n[Values.a]\r\n  Group\r\n[Strings]\r\n[Strings]\r\n\x1a"

    def cd(self, files):
        return {q: (v, ev) for q, v, ev in probecheck.cd_verdicts(files.get, lambda prefix: [p for p in files if p.startswith(prefix)])}

    def test_sections_and_a_quoted_line(self):
        v = self.cd({"/MIPS/TXTSETUP.SIF": self.SIF})
        self.assertEqual(v["TXTSETUP.SIF has a [Map.Keyboard] section"], ("yes", "1 entries, e.g. 'STANDARD = PCAT_ENHANCED'"))
        self.assertEqual(v["TXTSETUP.SIF has a [Map.Mouse] section"], ("no", "absent"))
        self.assertEqual(v["TXTSETUP.SIF has a [Keyboard.Load] section (a driver list for the loader's keyboard)"][0], "no")

    def test_values_sections_that_name_only_are_told_from_ones_with_data(self):
        self.assertEqual(self.cd({"/MIPS/TXTSETUP.SIF": self.SIF})["a [Values.*] section carries data (and not only value names)"][0], "no")
        with_data = self.SIF.replace(b"  Group\r\n", b"  Group, REG_SZ, \"Base\"\r\n")
        self.assertEqual(self.cd({"/MIPS/TXTSETUP.SIF": with_data})["a [Values.*] section carries data (and not only value names)"][0], "yes")

    def test_repeated_headers_and_the_ctrl_z_are_noticed(self):
        v = self.cd({"/MIPS/TXTSETUP.SIF": self.SIF})
        self.assertEqual(v["TXTSETUP.SIF repeats a section header"], ("yes", "[strings]"))
        self.assertEqual(v["TXTSETUP.SIF ends with Ctrl-Z"][0], "yes")

    def test_inf_forms_are_told_apart(self):
        net = b"[Identification]\r\n    OptionType = NetAdapter\r\n"
        disp = b'[Version]\r\nSignature="$CHICAGO$"\r\nClass=Display\r\n[X]\r\nAddService = a,b,c\r\n'
        v = self.cd({"/DRVLIB/NETCARD/X86/A/OEMSETUP.INF": net, "/DRVLIB/VIDEO/X86/B/B.INF": disp})
        self.assertIn("script form, OptionType = NETADAPTER", v["DRVLIB\\NETCARD has INFs"][1])
        self.assertIn("setupapi form, Signature = $CHICAGO$, Class = display, AddService", v["DRVLIB\\VIDEO has INFs"][1])

    def test_a_cabinet_is_unpacked(self):
        text = b"[Identification]\r\nOptionType = NetAdapter\r\n[PlatformsSupported]\r\n\"Jazz-Internal Bus\"\r\n"
        self.assertEqual(probecheck.cab_member(cab(text)), text)
        v = self.cd({"/MIPS/OEMNADE1.IN_": cab(text)})
        self.assertEqual(v["the MIPS CD's adapter INF lists the Jazz internal bus"][0], "yes")
        self.assertEqual(probecheck.cab_member(b"not a cab"), None)


if __name__ == "__main__":
    unittest.main()
