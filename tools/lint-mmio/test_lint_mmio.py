import importlib.machinery
import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("lint_mmio", str(HERE / "lint-mmio"))
spec = importlib.util.spec_from_loader("lint_mmio", loader)
lint = importlib.util.module_from_spec(spec)
loader.exec_module(lint)


class StripTest(unittest.TestCase):
    def test_comments_strings_and_tests_are_dropped(self):
        src = (
            '// 0x1f000000 in a comment\n'
            'let s = "0x1f000000 read_volatile";\n'
            '#[cfg(test)]\nmod tests {\n    fn t() { 0x1f000000; }\n}\n'
            'let x = 0x1f000000;\n'
        )
        out = lint.strip(src)
        self.assertEqual(out.count("0x1f000000"), 1)
        self.assertNotIn("read_volatile", out)
        self.assertEqual(out.count("\n"), src.count("\n"))


class ScanTest(unittest.TestCase):
    def test_flags_each_kind(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            (root / "hal/src").mkdir(parents=True)
            (root / "hal/src/a.rs").write_text(
                "fn f() { core::ptr::read_volatile(p); asm!(\"nop\"); let a = 0x1f00_0000; let b = 0x10; }\n"
            )
            old = lint.ROOT
            lint.ROOT = root
            try:
                hits = lint.scan("hal", [(0x1400_0000, 0x2000_0000)])
            finally:
                lint.ROOT = old
        self.assertEqual(hits, {("hal/src/a.rs", "volatile"): 1, ("hal/src/a.rs", "asm"): 1, ("hal/src/a.rs", "address"): 1})


if __name__ == "__main__":
    unittest.main()
