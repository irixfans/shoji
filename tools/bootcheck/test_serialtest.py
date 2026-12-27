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


class RatesAndPeerTest(unittest.TestCase):
    def test_a_named_driver_has_its_received_count_sent_after_the_transfers(self):
        lines = st.batch("SERIALCOMM", (9600, 38400), "sccser").decode().split("\r\n")[:-1]
        self.assertIn(r"Services\sccser", lines[-3])
        self.assertEqual(lines[-2:], [r"findstr Received d:\serdrv.reg>%P%", "echo done"])
        self.assertNotIn(b"serdrv", st.batch("SERIALCOMM", (9600, 38400)))

    def test_the_rates_a_port_cannot_make_are_left_out_of_every_step_and_names_follow_the_rates(self):
        text = st.batch("SERIALCOMM", (9600, 38400)).decode()
        self.assertNotIn("115200", text)
        self.assertIn("mode %P%:38400,n,8,1", text)
        self.assertIn(r"fc /b d:\rx38400.bin d:\pat.bin>%P%", text)
        self.assertIn(r"echo rxreadyb>%P%&copy %P% d:\rx38400.bin", text)
        self.assertEqual(st.batch("SERIALCOMM"), st.batch("SERIALCOMM", (9600, 115200)))

    def test_the_batch_command_takes_a_rate_list(self):
        with tempfile.TemporaryDirectory() as d:
            old = st.sys.argv
            st.sys.argv = ["serialtest", "batch", d, "9600,38400"]
            try:
                self.assertEqual(st.main(), 0)
            finally:
                st.sys.argv = old
            self.assertEqual((pathlib.Path(d) / "SERIAL.BAT").read_bytes(), st.batch("SERIALCOMM", (9600, 38400)))

    def test_the_batch_script_names_its_screens_by_the_extension_the_emulator_saves(self):
        check = pathlib.Path(tempfile.mkdtemp()) / "c.toml"
        check.write_text('[[screen]]\nshot = "desktop"\ncrop = [0, 1, 2, 3]\nsha256 = "ab"\n')
        self.assertIn("shot /o/cmd.png", st.batchscript("/o", str(check), "png"))
        self.assertIn("shot /o/done.ppm", st.batchscript("/o", str(check)))

    def test_the_command_window_script_skips_the_welcome_box_a_disk_does_not_show(self):
        d = pathlib.Path(tempfile.mkdtemp())
        check = d / "c.toml"
        check.write_text('[[screen]]\nshot = "desktop"\ncrop = [0, 1, 2, 3]\nsha256 = "ab"\n'
                         '[[proof]]\nname = "run"\ncrop = [4, 5, 6, 7]\nsha256 = "cd"\n')
        steps = st.script("/o", str(check), str(check)).split("|")
        self.assertEqual(steps[0], "gate 0+1+2+3+ab 900")
        self.assertEqual(steps[1], "label run")
        welcome = d / "w.toml"
        welcome.write_text(check.read_text() + '[[proof]]\nname = "welcome"\ncrop = [8, 9, 10, 11]\nsha256 = "ef"\n')
        self.assertEqual(st.script("/o", str(check), str(welcome)).split("|")[1], "gate 8+9+10+11+ef 600")

    def test_the_peer_talks_on_the_socket_it_is_named_for_and_logs_to_a_file_of_that_name(self):
        import socket
        import threading
        with tempfile.TemporaryDirectory() as d:
            pat = st.pattern()
            (pathlib.Path(d) / "PATZ_64K.BIN").write_bytes(pat + b"\x1a" + b"x" * (65536 - len(pat) - 1))
            srv = socket.socket(socket.AF_UNIX)
            srv.bind(str(pathlib.Path(d) / "a.sock"))
            srv.listen(1)
            t = threading.Thread(target=st.peer, args=(d, 4), kwargs={"delay": 0.2, "name": "a"})
            t.start()
            c, _ = srv.accept()
            c.sendall(b"rxreadya\r\n")
            c.settimeout(5)
            got = b""
            while len(got) < len(pat):
                got += c.recv(65536)
            c.close()
            t.join(10)
            srv.close()
            self.assertTrue(got.startswith(pat[:62]))
            self.assertEqual((pathlib.Path(d) / "a.rx").read_bytes(), b"rxreadya\r\n")
            self.assertFalse((pathlib.Path(d) / "b.rx").exists())

    def test_the_peer_connects_by_the_path_it_was_given_not_the_one_a_symlink_resolves_to(self):
        import socket
        import threading
        with tempfile.TemporaryDirectory() as d:
            # the real directory is deeper than a socket path may be, as a deep scratch tree makes it; the emulator binds through the short link
            real = pathlib.Path(d) / ("deep" * 30)
            real.mkdir()
            link = pathlib.Path(d) / "s"
            link.symlink_to(real)
            pat = st.pattern()
            (real / "PATZ_64K.BIN").write_bytes(pat + b"\x1a" + b"x" * (65536 - len(pat) - 1))
            srv = socket.socket(socket.AF_UNIX)
            srv.bind(str(link / "b.sock"))
            srv.listen(1)
            srv.settimeout(5)
            t = threading.Thread(target=st.peer, args=(str(link), 3), kwargs={"delay": 0.2})
            t.start()
            try:
                c, _ = srv.accept()
                c.close()
            finally:
                t.join(10)
                srv.close()


if __name__ == "__main__":
    unittest.main()
