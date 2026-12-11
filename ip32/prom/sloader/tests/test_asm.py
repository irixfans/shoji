"""PROM 4.8's reset-time assembly against what SGI's loader did, recorded under Unicorn.

    SHOJI_SLOADER_BUILD=DIR python3 -m unittest test_asm

DIR holds sloader.bin and sloader.elf from toolchain/build.sh, of the 4.18 or the 4.8 build
(the ARCS routine addresses say which). The 4.18 build skips: tools/promdiff `--machine ip32` runs
the same scenarios against SGI's 4.18 segment itself (the ip32prom step). Needs unicorn
(sgi-retools' toolchain container has it) and a binutils `nm` for big-endian
MIPS on PATH, or NM naming one. Skips without them.
"""
import os
import pathlib
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent / "tools"))

try:
    import asm_scenarios as A
except ImportError as e:      # unicorn missing
    A = None
    WHY = str(e)

# The first ARCS routine's address tells the releases apart.
FIXTURES = {0xBFC01590: ("4.8", HERE / "asm-fixtures-4.8.json")}


def symbol(elf, name):
    nm = os.environ.get("NM", "mips64-linux-gnuabi64-nm")
    out = subprocess.run([nm, str(elf)], capture_output=True, text=True, check=True).stdout
    return int(next(l.split()[0] for l in out.splitlines() if l.endswith(" " + name)), 16) & 0xFFFFFFFF


@unittest.skipIf(A is None, "needs unicorn")
class Scenarios(unittest.TestCase):
    def setUp(self):
        build = os.environ.get("SHOJI_SLOADER_BUILD")
        if not build:
            self.skipTest("needs SHOJI_SLOADER_BUILD (a build of the first-stage loader)")
        build = pathlib.Path(build)
        binary = (build / "sloader.bin").read_bytes()
        self.flash = binary + bytes([0xFF]) * (0x80000 - len(binary))
        elf = build / "sloader.elf"
        slot = symbol(elf, "arcs_slot_2")
        if slot not in FIXTURES:
            self.skipTest("the 4.18 loader is checked by tools/promdiff --machine ip32")
        self.rev, self.fixtures = FIXTURES[slot]
        self.main = symbol(elf, "loader_main") | 0xFFFFFFFF00000000

    def test_every_scenario_matches_the_recorded_stock_answer(self):
        import json
        want = json.loads(self.fixtures.read_text())
        for name, sc in A.scenarios(self.main, self.rev).items():
            with self.subTest(name):
                got = A.summarise(A.run_one(self.flash, sc))
                got.pop("_full")
                got = json.loads(json.dumps(got))
                got.pop("end")
                self.assertEqual(got, want[name])


if __name__ == "__main__":
    unittest.main()
