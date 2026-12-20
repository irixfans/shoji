"""Run: python3 -m unittest test_gp_table_readers (from this directory).

The little-endian image stores SGI's global-pointer table in the CPU's order (tools/pack/freelink.py), so `rd64` would read it reversed:
on the little-endian build no source may take $gp as a value or pass an address built from it to `rd*`. `cfg(target_endian = "big")` items are skipped."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src"
BIG = '#[cfg(target_endian = "big")]'
GP_VALUE = re.compile(r'"move \{[a-z0-9_]*\}, \$gp"')
HELPER_ON_GP = re.compile(r"\brd(?:8|16|32|64)\s*\([^;]*\bgp(?:v)?\b")


def little_endian_lines(path):
    """(number, line) of `path`'s lines that the little-endian build compiles: the items after a big-endian cfg line are dropped."""
    lines = path.read_text().splitlines()
    out, i = [], 0
    while i < len(lines):
        if lines[i].strip() == BIG:
            i += 1
            depth = 0
            while i < len(lines):
                depth += lines[i].count("{") - lines[i].count("}")
                i += 1
                if depth <= 0 and lines[i - 1].rstrip().endswith((";", "}")):
                    break
            continue
        out.append((i + 1, lines[i]))
        i += 1
    return out


def offenders(pattern):
    return [f"{p.name}:{n}: {line.strip()}" for p in sorted(SRC.glob("*.rs"))
            for n, line in little_endian_lines(p) if not line.lstrip().startswith("//") and pattern.search(line)]


class GpTableReaders(unittest.TestCase):
    def test_no_source_takes_the_global_pointer_as_a_value(self):
        self.assertEqual(offenders(GP_VALUE), [])

    def test_no_source_reads_an_address_built_from_the_global_pointer_through_a_helper(self):
        self.assertEqual(offenders(HELPER_ON_GP), [])

    def test_the_skip_drops_a_big_endian_item_and_keeps_the_rest(self):
        import tempfile
        src = f'{BIG}\nfn gp() -> u64 {{\n    asm!("move {{}}, $gp");\n}}\nlet a = 1;\n{BIG}\nlet b = rd64(gp());\nlet c = 2;\n'
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "x.rs"
            f.write_text(src)
            self.assertEqual([l for _, l in little_endian_lines(f)], ["let a = 1;", "let c = 2;"])


if __name__ == "__main__":
    unittest.main()
