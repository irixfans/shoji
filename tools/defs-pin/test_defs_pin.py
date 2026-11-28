import importlib.machinery
import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("defs_pin", str(HERE / "defs-pin"))
spec = importlib.util.spec_from_loader("defs_pin", loader)
defs_pin = importlib.util.module_from_spec(spec)
loader.exec_module(defs_pin)


class PinTests(unittest.TestCase):
    def crate(self, body):
        d = pathlib.Path(tempfile.mkdtemp())
        (d / "src").mkdir()
        (d / "src" / "x.rs").write_text(body)
        return d

    def test_a_copy_that_matches_its_digest_passes_and_an_edited_one_fails(self):
        import hashlib
        d = self.crate("pub const A: u32 = 1;\n")
        (d / "PIN").write_text(f"repo r\ncommit c\nsha256 {hashlib.sha256(b'pub const A: u32 = 1;' + bytes([10])).hexdigest()} x.rs\n")
        self.assertEqual(defs_pin.check([d]), 0)
        (d / "src" / "x.rs").write_text("pub const A: u32 = 2;\n")
        self.assertEqual(defs_pin.check([d]), 1)

    def test_the_committed_pins_hold(self):
        self.assertEqual(defs_pin.check(sorted(p.parent for p in defs_pin.ROOT.glob("crates/*/PIN"))), 0)


if __name__ == "__main__":
    unittest.main()
