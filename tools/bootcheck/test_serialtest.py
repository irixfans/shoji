import importlib.machinery
import importlib.util
import pathlib
import re
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("serialtest", str(HERE / "serialtest"))
st = importlib.util.module_from_spec(importlib.util.spec_from_loader("serialtest", loader))
loader.exec_module(st)

REG = (b'REGEDIT4\r\n\r\n[HKEY_LOCAL_MACHINE\\HARDWARE\\DEVICEMAP\\SERIALCOMM]\r\n'
       b'"\\\\Device\\\\Serial0"="COM%d"\r\n')


def lowest_match(lookup, reg):
    """What the loop leaves in P: its findstr pattern (`.` and `$` mean the same in both) run as a Python regex on the exported text."""
    loop = lookup[2]
    names = re.search(r"in \(([^)]*)\)", loop).group(1).split()
    pat = re.search(r'/c:"([^"]*)"', loop).group(1)
    p = "COM1"
    for n in names:
        if re.search(pat.replace("%%c", n), reg.decode().replace("\r\n", "\n"), re.I | re.M):
            p = n
    return p


class SerialCommLookupTest(unittest.TestCase):
    def lines(self, port="SERIALCOMM"):
        return st.batch(port).decode().split("\r\n")[:-1]

    def test_the_default_batch_keeps_com1_and_has_no_lookup(self):
        text = st.batch().decode()
        self.assertEqual(text, st.batch("com1").decode())
        self.assertNotIn("regedit", text)
        self.assertNotIn("%P%", text)

    def test_the_lookup_batch_defaults_to_com1_before_it_asks_the_registry(self):
        lines = self.lines()
        self.assertEqual(lines[:2], ["@echo off", "set P=COM1"])
        self.assertIn("regedit /e", lines[2])
        self.assertIn(r"HKEY_LOCAL_MACHINE\HARDWARE\DEVICEMAP\SERIALCOMM", lines[2])
        self.assertTrue(lines[2].startswith("start /wait "))

    def test_every_port_use_after_the_lookup_follows_P_and_none_names_com1(self):
        for l in self.lines()[4:]:
            if not l.startswith(("ping", "echo done")):
                self.assertIn("%P%", l)
            self.assertNotRegex(l, r"(?i)\bcom\d")

    def test_the_lookup_batch_is_the_default_one_with_P_for_com1(self):
        want = st.batch().decode().replace("com1", "%P%").split("\r\n")
        self.assertEqual(self.lines()[4:], want[1:-1])

    def test_the_lookup_picks_the_lowest_listed_port(self):
        look = st.lookup()
        self.assertEqual(lowest_match(look, REG % 1), "COM1")
        self.assertEqual(lowest_match(look, REG % 3), "COM3")
        self.assertEqual(lowest_match(look, REG % 3 + b'"\\\\Device\\\\Serial1"="COM2"\r\n'), "COM2")

    def test_com10_is_not_taken_for_com1_and_an_empty_key_leaves_com1(self):
        look = st.lookup()
        self.assertEqual(lowest_match(look, REG % 10), "COM1")
        self.assertEqual(lowest_match(look, b"REGEDIT4\r\n\r\n"), "COM1")

    def test_the_batch_command_writes_the_lookup_batch(self):
        with tempfile.TemporaryDirectory() as d:
            old = st.sys.argv
            st.sys.argv = ["serialtest", "batch", d]
            try:
                self.assertEqual(st.main(), 0)
            finally:
                st.sys.argv = old
            self.assertEqual((pathlib.Path(d) / "SERIAL.BAT").read_bytes(), st.batch("SERIALCOMM"))


if __name__ == "__main__":
    unittest.main()
