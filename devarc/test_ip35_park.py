"""Host test for the Origin 300 family stage's parked processors: `python3 -m unittest test_ip35_park` in this directory.

A parked processor reads the other positions' presence registers with 64-bit loads, which raise Reserved Instruction
without Status.KX, so the park loop must not write a Status that clears it."""
import pathlib
import re
import unittest

SRC = pathlib.Path(__file__).resolve().parent / "src" / "ip35.rs"
KX = 0x80
WIDE = {"ld", "sd", "dsll", "dsll32", "dsrl", "dsrl32", "dsra", "daddu", "daddiu"}


def park_asm(text):
    lines = [m.group(1) for m in re.finditer(r'^\s*"\s*([^"]*?)\s*",\s*$', text, re.M)]
    start = lines.index("secondary_wait:")
    return lines[start:lines.index("jr $9", start)]


def status_at_wide_instructions(lines, sr, r8):
    """Status each 64-bit instruction runs under, following `lui`, `ori` and `mtc0 reg, $12` in order."""
    regs = {"$8": r8, "$9": 0}
    seen = []
    for ln in lines:
        ln = re.sub(r"^\d+:\s*", "", ln)
        op, _, args = ln.partition(" ")
        a = [x.strip() for x in args.split(",")]
        if op == "lui":
            regs[a[0]] = int(a[1], 0) << 16
        elif op == "ori":
            regs[a[0]] = regs.get(a[1], 0) | int(a[2], 0)
        elif op == "mtc0" and a[1] == "$12":
            sr = regs[a[0]]
        elif op in WIDE:
            seen.append((ln, sr))
    return seen


class Park(unittest.TestCase):
    def test_every_64_bit_instruction_of_a_parked_processor_runs_with_kx_set(self):
        text = SRC.read_text()
        chain = int(re.search(r'feature = "chain"\)\]\nconst STATUS_HI: u32 = (0x[0-9a-f]+)', text).group(1), 16)
        # the stage's first Status write (KX, BEV and CU1) happens before the branch to the park loop
        wide = status_at_wide_instructions(park_asm(text), 0x2040_0080, chain << 16)
        self.assertTrue(wide)
        for ln, sr in wide:
            self.assertTrue(sr & KX, f"{ln!r} runs with Status {sr:#x}, KX clear")


if __name__ == "__main__":
    unittest.main()
