"""Run: python3 -m unittest test_names (from this directory).

Every PROM function is declared once, in names.rs, under its subsystems.tsv name: modules call `names::<name>` and keep no
`fn_<offset>` extern blocks of their own, so two modules cannot disagree about a signature."""
import re
import unittest
from pathlib import Path

PROM = Path(__file__).resolve().parent.parent
SRC = PROM / "src"
DECL = re.compile(r'#\[link_name = "(fn_[0-9a-f]+)"\]\s*(?:///[^\n]*\n\s*)*pub fn (\w+)\(')


def tsv_names():
    out = {}
    for line in (PROM / "subsystems.tsv").read_text().splitlines():
        if line and not line.startswith("#"):
            f = line.split("\t")
            out["fn_" + f[0][2:].zfill(5)] = f[2]
    return out


class NamesTest(unittest.TestCase):
    def test_no_module_declares_its_own_function_externs(self):
        for p in sorted(SRC.glob("*.rs")):
            if p.name == "names.rs":
                continue
            text = p.read_text()
            self.assertIsNone(re.search(r'extern\s+"C"\s*\{', text), p.name)
            self.assertNotIn("#[link_name", text, p.name)

    def test_each_symbol_and_name_is_declared_once(self):
        decls = DECL.findall((SRC / "names.rs").read_text())
        syms = [s for s, _ in decls]
        names = [n for _, n in decls]
        self.assertGreater(len(decls), 800)
        self.assertEqual(len(syms), len(set(syms)))
        self.assertEqual(len(names), len(set(names)))

    def test_names_are_the_subsystems_names(self):
        tsv = tsv_names()
        for sym, name in DECL.findall((SRC / "names.rs").read_text()):
            self.assertIn(sym, tsv)
            self.assertTrue(name == tsv[sym] or name.startswith(tsv[sym]) or name.rstrip("_") == tsv[sym], (sym, name, tsv[sym]))


if __name__ == "__main__":
    unittest.main()
