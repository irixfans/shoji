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


M64 = (1 << 64) - 1
SPB, BLOCK0, BLOCK1 = 0xA000_1000, 0xA000_2000, 0xA000_2040
READY, START = 0x40, 0x100


def sx32(v):
    v &= 0xFFFF_FFFF
    return (v | ~0xFFFF_FFFF) & M64 if v & 0x8000_0000 else v


class Parked:
    """Runs the park loop's real text on a tiny MIPS interpreter against a word memory, one instruction a step.

    Only what the loop uses: branches have a delay slot, `ld` of the Bedrock's registers answers from `io`."""

    def __init__(self, text, position=1):
        lines = [m.group(1) for m in re.finditer(r'^\s*"\s*([^"]*?)\s*",\s*$', text, re.M)]
        start = lines.index("secondary_wait:")
        body, skip = [], False
        for ln in lines[start:lines.index("jr $9", start) + 1]:
            if ln.startswith(".if"):  # only the build-time park delay
                skip = True
            elif ln.startswith(".endif"):
                skip = False
            elif not skip:
                body.append(ln)
        self.code, self.labels = [], []
        for ln in body:
            m = re.match(r"^(\w+):\s*(.*)$", ln)
            while m:
                self.labels.append((m.group(1), len(self.code)))
                ln = m.group(2)
                m = re.match(r"^(\w+):\s*(.*)$", ln)
            if ln:
                self.code.append(ln)
        self.mem, self.pc, self.jumped = {}, 0, None
        self.slice = position
        self.r = {f"${n}": 0 for n in range(32)} | {"$zero": 0}
        self.r["$2"], self.r["$8"] = position, 0x2000_0000
        # the memory configuration answers, and processors 0 and 1 are fitted
        self.io = {0x0178_0008: 0x31 << 56, 0x0180_0040: 1 << 56, 0x0180_0048: 1 << 56}

    def target(self, name, here):
        if name[:-1].isdigit() and name[-1] in "bf":
            hits = [i for n, i in self.labels if n == name[:-1]]
            return max(i for i in hits if i <= here) if name[-1] == "b" else min(i for i in hits if i > here)
        return dict(self.labels)[name]

    def physical(self, a):
        """A KSEG1 reference below 128 KiB has bits 16:15 exclusive-ORed with the processor's slice."""
        flip = self.slice << 15 if 0xFFFF_FFFF_A000_0000 <= a < 0xFFFF_FFFF_A002_0000 else 0
        return (a & 0x1FFF_FFFF) ^ flip

    def word(self, a):
        return self.mem.get(self.physical(a), 0)

    def step(self):
        ln = self.code[self.pc]
        op, _, args = ln.partition(" ")
        a = [x.strip() for x in args.split(",")]
        r, here = self.r, self.pc
        mem = re.match(r"(-?\w+)\((\$\d+)\)", a[-1]) if a[-1].endswith(")") else None
        ea = (r[mem.group(2)] + int(mem.group(1), 0)) & M64 if mem else 0
        branch = None
        if op == "jr":
            self.jumped = r[a[0]] & 0xFFFF_FFFF
            return
        if op in ("beq", "bne"):
            if (r[a[0]] == r[a[1]]) == (op == "beq"):
                branch = a[2]
        elif op in ("beqz", "bnez"):
            if (r[a[0]] == 0) == (op == "beqz"):
                branch = a[1]
        elif op == "b":
            branch = a[0]
        elif op == "lui":
            r[a[0]] = sx32(int(a[1], 0) << 16)
        elif op == "ori":
            r[a[0]] = r[a[1]] | int(a[2], 0)
        elif op == "andi":
            r[a[0]] = r[a[1]] & int(a[2], 0)
        elif op == "or":
            r[a[0]] = r[a[1]] | r[a[2]]
        elif op == "and":
            r[a[0]] = r[a[1]] & r[a[2]]
        elif op == "addu":
            r[a[0]] = sx32(r[a[1]] + r[a[2]])
        elif op == "addiu":
            r[a[0]] = sx32(r[a[1]] + int(a[2], 0))
        elif op == "sltiu":
            r[a[0]] = int(r[a[1]] < int(a[2], 0) & M64)
        elif op == "li":
            r[a[0]] = int(a[1], 0) & M64
        elif op == "move":
            r[a[0]] = r[a[1]]
        elif op == "sll":
            r[a[0]] = sx32(r[a[1]] << int(a[2], 0))
        elif op == "srl":
            r[a[0]] = (r[a[1]] & 0xFFFF_FFFF) >> int(a[2], 0)
        elif op == "dsll32":
            r[a[0]] = (r[a[1]] << (32 + int(a[2], 0))) & M64
        elif op == "dsrl32":
            r[a[0]] = r[a[1]] >> (32 + int(a[2], 0))
        elif op == "ld":
            r[a[0]] = self.io[ea & 0xFFFF_FFFF]
        elif op == "lw":
            r[a[0]] = sx32(self.word(ea))
        elif op == "sw":
            self.mem[self.physical(ea)] = r[a[0]] & 0xFFFF_FFFF
        elif op not in ("nop", "mtc0"):
            raise AssertionError(f"the interpreter has no {ln!r}")
        r["$0"] = 0
        self.pc += 1
        if branch is not None:
            self.step()  # the delay slot
            self.pc = self.target(branch, here)

    def run(self, steps=3000):
        for _ in range(steps):
            if self.jumped is not None:
                break
            self.step()

    def block(self, addr, status, nxt=0):
        self.mem[addr & 0x1FFF_FFFF] = 0x5342_5253
        self.mem[(addr + 12) & 0x1FFF_FFFF] = nxt
        self.mem[(addr + 28) & 0x1FFF_FFFF] = status

    def status(self, addr):
        return self.mem.get((addr + 28) & 0x1FFF_FFFF, 0)


class ParkOnStaleBlocks(unittest.TestCase):
    """A restart that leaves the SPB and restart blocks of the dead boot in RAM must not release or lose the parked processor."""

    def setUp(self):
        self.p = Parked(SRC.read_text())
        self.p.mem[SPB & 0x1FFF_FFFF] = 0x5343_5241
        self.p.mem[(SPB + 12) & 0x1FFF_FFFF] = BLOCK0
        self.p.mem[(BLOCK1 + 40) & 0x1FFF_FFFF] = 0xDEAD
        self.p.mem[(BLOCK1 + 44) & 0x1FFF_FFFF] = 0x8010_0000
        self.p.block(BLOCK0, 3, BLOCK1)

    def test_a_block_that_still_says_started_does_not_release_the_processor(self):
        self.p.block(BLOCK1, READY | START | 0x2)
        self.p.run()
        self.assertIsNone(self.p.jumped, "it jumped to the dead kernel's entry")
        self.assertTrue(self.p.status(BLOCK1) & READY)
        self.assertFalse(self.p.status(BLOCK1) & START)

    def test_a_block_the_new_stage_rebuilds_is_marked_ready_again(self):
        self.p.block(BLOCK1, 0)
        self.p.run()
        self.assertTrue(self.p.status(BLOCK1) & READY)
        self.p.block(BLOCK1, 0)  # the stage's data clear and chain
        self.p.run()
        self.assertTrue(self.p.status(BLOCK1) & READY, "the processor waits on a block that no longer says ready")

    def test_the_hal_starting_a_ready_block_releases_the_processor_at_its_entry(self):
        self.p.block(BLOCK1, 0)
        self.p.run()
        self.p.mem[(BLOCK1 + 28) & 0x1FFF_FFFF] |= START
        self.p.run()
        self.assertEqual((self.p.jumped, self.p.r["$4"]), (0x8010_0000, 0xDEAD))


class ParkOnSecondInterface(unittest.TestCase):
    def test_the_origin_300s_second_processor_finds_the_boot_processors_blocks(self):
        p = Parked(SRC.read_text(), position=2)
        p.io |= {0x0180_0048: 0, 0x01A0_0040: 1 << 56}
        p.mem[SPB & 0x1FFF_FFFF] = 0x5343_5241
        p.mem[(SPB + 12) & 0x1FFF_FFFF] = BLOCK0
        p.block(BLOCK0, 3, BLOCK1)
        p.block(BLOCK1, 0)
        p.run()
        self.assertTrue(p.status(BLOCK1) & READY)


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
