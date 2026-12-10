import importlib.machinery
import importlib.util
import os
import pathlib
import tempfile
import unittest

from test_sifedit import SIF, sifedit

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("mktxtsetup", str(HERE / "mktxtsetup"))
mktxtsetup = importlib.util.module_from_spec(importlib.util.spec_from_loader("mktxtsetup", loader))
loader.exec_module(mktxtsetup)

MANIFEST = '''[[driver]]
name = "ioc3kbd"
class = "keyboard"
routes = ["text"]
identifier = "SGI-IOC3-KEYB"
pointer_identifier = "SGI-IOC3M"
pointer_key = "ioc3ptr"
description = "SGI IOC3 keyboard"
pointer_description = "SGI IOC3 pointer"
'''


class Cli(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR"))
        self.addCleanup(self.tmp.cleanup)
        self.t = pathlib.Path(self.tmp.name)
        (self.t / "in.sif").write_bytes(SIF.encode("latin-1"))
        (self.t / "m.toml").write_text(MANIFEST)

    def run_cli(self):
        return mktxtsetup.main(["mktxtsetup", str(self.t / "in.sif"), str(self.t / "m.toml"), str(self.t / "out.sif")])

    def test_writes_the_original_plus_added_lines(self):
        self.assertEqual(self.run_cli(), 0)
        out = (self.t / "out.sif").read_bytes()
        self.assertTrue(sifedit.added_only(SIF.encode("latin-1"), out))
        self.assertIn(b"pcmcia = pcmcia.sys,4\r\nioc3kbd = ioc3kbd.sys,4\r\n", out)
        self.assertTrue(out.endswith(b"\r\n\x1a"))

    def test_a_stock_keyboard_map_adds_maps_and_retail_entry_copies_only(self):
        (self.t / "m.toml").write_text('[[driver]]\nname = "ioc2kbd"\nclass = "keyboard"\nroutes = ["text"]\nstock = "i8042prt"\nidentifier = "SGI-IOC2-KEYB"\n'
                                       'pointer_identifier = "SGI-IOC2M"\npointer_key = "ioc2ptr"\n')
        self.assertEqual(self.run_cli(), 0)
        out = (self.t / "out.sif").read_bytes()
        self.assertTrue(sifedit.added_only(SIF.encode("latin-1"), out))
        self.assertIn(b"STANDARD = PCAT_ENHANCED\r\nioc2kbd = SGI-IOC2-KEYB\r\n", out)
        self.assertIn(b'ioc2ptr = "Mouse Port Mouse",files.i8042,i8042prt\r\n', out)
        self.assertNotIn(b"ioc2kbd.sys", out)

    def test_a_stock_map_with_no_retail_entry_fails_and_writes_nothing(self):
        (self.t / "m.toml").write_text('[[driver]]\nname = "ioc2kbd"\nclass = "keyboard"\nroutes = ["text"]\nstock = "kbdhid"\nidentifier = "SGI-IOC2-KEYB"\n'
                                       'pointer_identifier = "SGI-IOC2M"\npointer_key = "ioc2ptr"\n')
        self.assertEqual(self.run_cli(), 1)
        self.assertFalse((self.t / "out.sif").exists())

    def test_a_manifest_with_no_driver_copies_the_file(self):
        (self.t / "m.toml").write_text("")
        self.assertEqual(self.run_cli(), 0)
        self.assertEqual((self.t / "out.sif").read_bytes(), SIF.encode("latin-1"))

    def test_a_collision_fails_and_writes_nothing(self):
        (self.t / "m.toml").write_text(MANIFEST.replace("SGI-IOC3-KEYB", "pcat_enhanced"))
        self.assertEqual(self.run_cli(), 1)
        self.assertFalse((self.t / "out.sif").exists())

    def test_bytes_outside_ascii_come_through(self):
        (self.t / "in.sif").write_bytes(SIF.encode("latin-1").replace(b"pcmcia", b"pc\xe9mcia"))
        self.assertEqual(self.run_cli(), 0)
        self.assertIn(b"pc\xe9mcia = pc\xe9mcia.sys,4", (self.t / "out.sif").read_bytes())


if __name__ == "__main__":
    unittest.main()
