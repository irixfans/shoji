import importlib.machinery
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("probecheck", str(HERE / "probecheck"))
probecheck = importlib.util.module_from_spec(importlib.util.spec_from_loader("probecheck", loader))
loader.exec_module(probecheck)


def run(files, hive=None):
    """The verdicts for a disk holding FILES, a dict of (drive, path) to bytes."""
    read = lambda d, p: files.get((d, p))
    listing = lambda d: [p for (dd, p) in files if dd == d]
    return {q: (v, ev) for q, v, ev in probecheck.verdicts(read, listing, lambda name, key: (hive or {}).get(key, {}))}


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


class Values(unittest.TestCase):
    def test_strings_and_dwords_are_read_from_lsval(self):
        out = '"inf"="ran"\n"Show"=dword:00000000\n"blob"=hex(7):41,00\n"empty"=""\n'
        self.assertEqual(probecheck.parse_lsval(out), {"inf": "ran", "Show": "dword:00000000", "empty": ""})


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


if __name__ == "__main__":
    unittest.main()
