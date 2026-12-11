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


def xk_probe_asm(text):
    lines = [m.group(1) for m in re.finditer(r'^\s*"\s*([^"]*?)\s*",\s*$', text, re.M)]
    start = lines.index("probe_read_xk:")
    return lines[start:lines.index("probe_xk_fail:", start)]


class XkphysProbe(unittest.TestCase):
    """The load that checks RAM past 512 MiB goes through a 64-bit address, so it needs KX, and a bus error in it must come back."""

    def test_its_64_bit_instructions_run_with_kx_set_and_status_is_put_back_on_both_ways_out(self):
        text = SRC.read_text()
        body = xk_probe_asm(text)
        wide = status_at_wide_instructions(body, 0x2000_0000, 0x2000_0000)
        self.assertTrue(wide)
        for ln, sr in wide:
            self.assertTrue(sr & KX, f"{ln!r} runs with Status {sr:#x}, KX clear")
        after = [ln for ln in body[body.index("probe_xk_lw:"):] if ln.startswith("mtc0")]
        self.assertEqual(after, ["mtc0 $8, $12"], "the normal way out restores Status")
        tail = text[text.index('"probe_xk_fail:"'):]
        self.assertIn('"  mtc0 $8, $12"', tail[:200], "the fault way out restores it too")

    def test_the_exception_handler_resumes_a_fault_at_the_load_in_the_probes_fail_path(self):
        text = SRC.read_text()
        handler = text[text.index('"  mfc0 $26, $14"'):text.index('".globl probe_read"')]
        self.assertIn("%hi(probe_xk_lw)", handler)
        self.assertIn("%lo(probe_xk_fail)", handler)


class IrixInEveryImage(unittest.TestCase):
    HERE = pathlib.Path(__file__).resolve().parent

    def test_no_guard_refuses_the_way_back_to_irix_with_the_fuel_or_pic_boards(self):
        main = (self.HERE / "src" / "main.rs").read_text()
        guards = [m for m in re.findall(r'#\[cfg\(all\(feature = "irix".*?\n[^\n]*compile_error![^\n]*', main, re.S)]
        for g in guards:
            self.assertNotIn("fuel", g)
            self.assertNotIn("pic", g)

    def test_the_ip35_chain_build_always_includes_irix_and_its_closure_check(self):
        build = (self.HERE / "build.sh").read_text()
        i = build.index('if [ "$board" = ip35chain ]; then')
        block = build[i:build.index("\nfi\n", i)]
        self.assertIn("feat=ip35,chain,irix", block)
        self.assertNotIn("case", block)
        self.assertIn("DEVARC_MAP", block)


if __name__ == "__main__":
    unittest.main()
