"""Tests for the elite bytecode. The comparison with Unicorn runs when ELITE_RUN names the host runner that vm/host.sh
builds and `unicorn` imports (the toolchain image has both); ELITE_IP27_MONITOR names the base I/O monitor's ELF for the
roundtrip over its real functions."""
import os
import random
import struct
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bytecode as bc  # noqa: E402
import mips  # noqa: E402

RUN = os.environ.get("ELITE_RUN")
MONITOR = os.environ.get("ELITE_IP27_MONITOR")
try:
    import unicorn
except ImportError:
    unicorn = None

CODE, DATA, STACK = 0x81000000, 0x82000000, 0x83000000   # kseg0, where Unicorn needs no TLB
NATIVE, SUB = CODE + 0x100000, CODE + 0x2000      # a native function and a second bytecode function, both within `jal` reach
S0, S1, FP, SP, RA = 16, 17, 30, 29, 31


def va(a):
    return 0xFFFFFFFF00000000 | a
POOL = [2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 18, 19, 20, 21, 22, 23, 24, 25]   # registers a random op may write
UNALIGNED = {"lwl", "lwr", "swl", "swr", "ldl", "ldr", "sdl", "sdr"}


def ins(mn, rs=0, rt=0, rd=0, sa=0, imm=0):
    return mips.encode(mips.Ins(mn, rs, rt, rd, sa, imm))


SUB_WORDS = [ins("daddu", 5, 6, 3), ins("jr", RA), ins("daddiu", 4, 2, 0, 0, 7)]


def load64(reg, v):
    """Words that set `reg` to the 64-bit value `v` without a temporary."""
    out = [ins("lui", 0, reg, 0, 0, v >> 48), ins("ori", reg, reg, 0, 0, v >> 32 & 0xFFFF)]
    for sh in (16, 0):
        out += [ins("dsll", 0, reg, reg, 16), ins("ori", reg, reg, 0, 0, v >> sh & 0xFFFF)]
    return out


def canon(*regs):
    """`sll r,r,0` for each register: MIPS64 leaves a 32-bit add, multiply or divide of a value that is not a sign-extended
    word unpredictable, and Unicorn and the interpreter pick different results for it."""
    return [ins("sll", 0, r, r, 0) for r in regs if r]


def gen_function(r, trapping=False):
    """A random function as a list of words. It sets every register from constants, runs a body of random ops (forward
    branches, a counted loop, calls of a native function and of SUB), then stores v0 and registers 1 to 28 to the top of the
    data. S0 holds the data base and S1 the loop counter, and no random op writes them; memory ops stay in the first 2 KiB."""
    R = lambda: r.choice(POOL)  # noqa: E731
    src = lambda: r.choice(POOL + [0, 4, S0])  # noqa: E731
    pre = [ins("or", RA, 0, FP), ins("lui", 0, S0, 0, 0, DATA >> 16)]
    for reg in POOL + [4, 5, 6, 7]:
        pre += load64(reg, r.randrange(64) if trapping else r.getrandbits(64))
    nops = 10 if trapping else 45
    items = []
    for _ in range(nops):
        k = r.random()
        if trapping:
            mn = r.choice(["add", "sub", "dadd", "dsub", "and", "or", "xor", "slt", "sltu"])
            if k < .6:
                items.append([ins(mn, src(), src(), R())])
            elif k < .8:
                items.append([ins(r.choice(["addi", "daddi"]), src(), R(), 0, 0, r.randrange(-50, 50))])
            else:
                items.append([ins(r.choice(["dsrl", "dsra"]), 0, src(), R(), r.randrange(32))])
            continue
        if k < .18:
            mn, a, b = r.choice(["addu", "subu", "and", "or", "xor", "nor", "slt", "sltu", "daddu", "dsubu", "movz", "movn"]), src(), src()
            items.append((canon(a, b) if mn in ("addu", "subu") else []) + [ins(mn, a, b, R())])
        elif k < .28:
            mn, b = r.choice(mips.SH), src()
            items.append((canon(b) if mn in ("srl", "sra") else []) + [ins(mn, 0, b, R(), r.randrange(32))])
        elif k < .32:
            mn, a, b = r.choice(mips.SHV), src(), src()
            items.append((canon(b) if mn in ("srlv", "srav") else []) + [ins(mn, a, b, R())])
        elif k < .42:
            imm = r.choice([r.randrange(-8, 8), r.randrange(-300, 300), r.randrange(-32768, 32768)])
            mn, a = r.choice(["addiu", "daddiu", "slti", "sltiu"]), src()
            items.append((canon(a) if mn == "addiu" else []) + [ins(mn, a, R(), 0, 0, imm)])
        elif k < .46:
            items.append([ins(r.choice(mips.IMMU), src(), R(), 0, 0, r.choice([r.randrange(16), r.randrange(65536)]))])
        elif k < .49:
            items.append([ins("lui", 0, R(), 0, 0, r.randrange(65536))])
        elif k < .64:
            mn = r.choice(list(mips.MEMSIZE))
            size = mips.MEMSIZE[mn]
            off = r.randrange(2000) if mn in UNALIGNED else r.randrange(2000 // size) * size
            items.append([ins(mn, S0, R() if mn[0] == "l" else src(), 0, 0, off)])
        elif k < .70:
            mn, a, b = r.choice(mips.MD[:2] + mips.MD[4:6]), src(), src()
            items.append((canon(a, b) if mn in ("mult", "multu") else []) + [ins(mn, a, b, 0), ins(r.choice(["mfhi", "mflo"]), 0, 0, R())])
        elif k < .74:
            d = r.choice([13, 14])
            mn, a = r.choice(["div", "divu", "ddiv", "ddivu"]), src()
            items.append([ins("ori", 0, d, 0, 0, r.randrange(1, 90))] + (canon(a) if mn in ("div", "divu") else []) + [ins(mn, a, d, 0),
                          ins(r.choice(["mfhi", "mflo"]), 0, 0, R())])
        elif k < .76:
            items.append([ins(r.choice(["mthi", "mtlo"]), src(), 0, 0)])
        elif k < .86:
            slot = r.choice([0, ins("daddiu", src(), R(), 0, 0, r.randrange(-5, 5))])
            items.append(("branch", r.choice(mips.BRANCHES), src(), src(), slot, r.randrange(1, 4)))
        elif k < .90:
            items.append([ins("jal", imm=(NATIVE >> 2) & 0x3FFFFFF), r.choice([0, ins("or", 4, 6, 0)])])
        elif k < .92:
            items.append([ins("jal", imm=(SUB >> 2) & 0x3FFFFFF), r.choice([0, ins("or", 5, 7, 0)])])
        elif k < .94:
            t = R()
            items.append([ins("lui", 0, t, 0, 0, NATIVE >> 16), ins("jalr", t, 0, RA), r.choice([0, ins("or", 4, 6, 0)])])
        else:
            items.append([ins("or", src(), 0, R())])
    start, at = [], 0
    for it in items:
        start.append(at)
        at += 2 if isinstance(it, tuple) else len(it)
    body = []
    for n, it in enumerate(items):
        if isinstance(it, tuple):
            _, mn, a, b, slot, skip = it
            target = start[n + 1 + skip] if n + 1 + skip < len(items) else at
            body += [ins(mn, a, b if mn in mips.BR2 else 0, 0, 0, target - (start[n] + 1)), slot]
        else:
            body += it
    out = pre + ([] if trapping else [ins("ori", 0, S1, 0, 0, r.randrange(2, 5))])
    loop_at = len(out)
    out += body
    if not trapping:
        out += [ins("addiu", S1, S1, 0, 0, -1), ins("bgtz", S1, 0, 0, 0, loop_at - (len(out) + 2)), 0]
    out += [ins("mfhi", 0, 0, 24), ins("mflo", 0, 0, 25)]
    out += [ins("sd", S0, reg, 0, 0, 2048 + 8 * reg) for reg in range(1, 29)]
    tail = r.choice([ins("jr", RA), ins("j", imm=(SUB >> 2) & 0x3FFFFFF), ins("j", imm=(NATIVE >> 2) & 0x3FFFFFF)])
    out += [ins("or", FP, 0, RA), tail, 0]
    return out


def run_unicorn(words, data):
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN
    from unicorn import mips_const as mc
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(CODE & 0x1FFFFFFF, 0x200000)
    for base in (DATA, STACK):
        mu.mem_map(base & 0x1FFFFFFF, 0x10000)
    pack = lambda ws: b"".join(struct.pack(">I", x) for x in ws)  # noqa: E731
    mu.mem_write(CODE & 0x1FFFFFFF, pack(words))
    mu.mem_write(SUB & 0x1FFFFFFF, pack(SUB_WORDS))
    mu.mem_write(NATIVE & 0x1FFFFFFF, pack([ins("daddu", 4, 5, 2), ins("jr", RA), 0]))
    mu.mem_write(DATA & 0x1FFFFFFF, data)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    stop = CODE + 0x1F0000
    mu.reg_write(mc.UC_MIPS_REG_0 + RA, va(stop))
    mu.reg_write(mc.UC_MIPS_REG_0 + SP, va(STACK + 0x1000))
    mu.emu_start(va(CODE), va(stop), count=200000)
    return mu.reg_read(mc.UC_MIPS_REG_0 + 2), bytes(mu.mem_read(DATA & 0x1FFFFFFF, len(data)))


def run_bytecode(words, data):
    img, skipped, idx = bc.encode_functions([(CODE, words), (SUB, SUB_WORDS)])
    assert not skipped, skipped
    calls = b"".join(struct.pack(">I", x) for x in bc.call_table(img, CODE))
    text = "\n".join([
        "code " + img.blob.hex(), "shapes " + bc.shape_bytes(img.table).hex(), "calls " + calls.hex(), "native %x" % va(CODE & 0xF0000000),
        "entry 0", "args 0 0 0 0 0 0 0 0", "sp %x" % va(STACK + 0x1000), "mem %x %s" % (va(DATA), data.hex()), "fn %x" % va(NATIVE)])
    out = subprocess.run([RUN], input=text, capture_output=True, text=True, check=True).stdout.splitlines()
    return int(out[0].split()[1], 16), bytes.fromhex(out[1].split()[2])


class MipsTests(unittest.TestCase):
    def test_roundtrip_every_mnemonic(self):
        r = random.Random(1)
        seen = set()
        for _ in range(200000):
            word = r.getrandbits(32)
            i = mips.decode(word)
            if i is not None:
                self.assertEqual(mips.encode(i), word)
                seen.add(i.mn)
        self.assertEqual(seen - set(bc.MNEMONICS), set())
        self.assertGreater(len(seen), 60)

    def test_unsupported_words(self):
        for word in (0x40086000, 0xBC080000, 0x0000000C, 0x50400003, 0x0000000F):   # mfc0, cache, syscall, beql, sync
            self.assertIsNone(mips.decode(word))

    def test_mnemonic_numbers(self):
        # the interpreter's constants (vm/src/lib.rs) are these numbers
        src = (Path(__file__).resolve().parent / "vm/src/lib.rs").read_text()
        import re
        consts = {m.group(1).lower(): int(m.group(2)) for m in re.finditer(r"^const ([A-Z0-9]+): u8 = (\d+);", src, re.M)}
        for k, mn in enumerate(bc.MNEMONICS):
            self.assertEqual(consts.get(mn), k, mn)


class BytecodeTests(unittest.TestCase):
    def canon(self, words):
        """The words with their non-slot nops dropped and branch offsets counted in what is left."""
        ds = [mips.decode(x) for x in words]
        keep = [i for i, x in enumerate(words) if x != 0 or (i and ds[i - 1] is not None and ds[i - 1].mn in mips.CTRL)]
        pos = {i: j for j, i in enumerate(keep)}
        nxt = [len(keep)] * (len(words) + 1)
        for i in range(len(words) - 1, -1, -1):
            nxt[i] = pos.get(i, nxt[i + 1])
        out = []
        for j, i in enumerate(keep):
            d = ds[i]
            out.append((d.mn, d.rs, d.rt, nxt[i + 1 + d.imm] - j) if d is not None and d.mn in mips.BRANCHES else words[i])
        return out

    def test_functions_roundtrip(self):
        r = random.Random(2)
        funcs = [(CODE + 0x1000 * k, gen_function(r, trapping=k % 4 == 0)) for k in range(40)]
        img, skipped, idx = bc.encode_functions(funcs)
        self.assertEqual(skipped, [])
        self.assertLessEqual(len(img.table), 255)
        got = bc.decode_image(img)
        self.assertEqual(len(got), len(funcs))
        for (addr, words), (a2, w2) in zip(got, funcs):
            self.assertEqual(addr, a2)
            self.assertEqual(self.canon(words), self.canon(w2))

    def test_skips_what_it_cannot_carry(self):
        base = CODE
        cases = {"word": [0x40086000, ins("jr", RA), 0],
                 "jr": [ins("jr", 9), 0],
                 "slot": [ins("beq", 0, 0, 0, 0, 1), ins("beq", 0, 0, 0, 0, 0), 0, ins("jr", RA), 0],
                 "branch out": [ins("beq", 0, 0, 0, 0, 40), 0, ins("jr", RA), 0],
                 "empty": [0, 0]}
        for why, words in cases.items():
            img, skipped, idx = bc.encode_functions([(base, words)])
            self.assertEqual([s[1] for s in skipped], [why])

    def test_leaf_is_smaller_than_native(self):
        words = [ins("daddiu", SP, SP, 0, 0, -32), ins("sd", SP, RA, 0, 0, 24), ins("or", 4, 16, 0), ins("ld", SP, RA, 0, 0, 24),
                 ins("jr", RA), ins("daddiu", SP, SP, 0, 0, 32)]
        img, _, _ = bc.encode_functions([(CODE, words)])
        self.assertLess(len(img.blob), 4 * len(words) * 0.75)

    @unittest.skipUnless(MONITOR, "ELITE_IP27_MONITOR names the base I/O monitor's ELF")
    def test_real_functions_roundtrip(self):
        import survey
        data = Path(MONITOR).read_bytes()
        funcs = survey.ip27_functions(data)
        cold = survey.cold_ip27(funcs)
        self.assertEqual((len(cold), sum(len(f[1]) * 4 for f in cold)), (1087, 254080))
        img, skipped, idx = bc.encode_functions(cold)
        got = bc.decode_image(img)
        for (addr, words), k in zip(got, idx):
            self.assertEqual(self.canon(words), self.canon(cold[k][1]), hex(addr))


class SurveyTests(unittest.TestCase):
    def test_stub_set_names_only_what_native_code_reaches(self):
        import survey
        base = 0x11C00000
        callee_a, callee_b, callee_c = base + 0x100, base + 0x200, base + 0x300
        body = [ins("daddiu", SP, SP, 0, 0, -16), ins("daddiu", SP, SP, 0, 0, 16), ins("jr", RA), 0]
        jal = lambda t: ins("jal", imm=t >> 2 & 0x3FFFFFF)  # noqa: E731
        funcs = [(base, [jal(callee_a), 0, ins("jr", RA), 0]),                 # native caller of a
                 (callee_a, [jal(callee_b), 0, ins("jr", RA), 0] + body),       # converted caller of b
                 (callee_b, body + body),
                 (callee_c, body + body)]                                      # only a pointer in the data names it
        image = bytearray(0x400) + struct.pack(">I", callee_c)
        need = survey.stub_set(funcs, [1, 2, 3], bytes(image), base, 0x400)
        self.assertEqual(need, {1, 3})

    def test_net_counts_the_second_order_at_ratio_r(self):
        import survey
        row = {"C": 1000, "B": 900}
        self.assertEqual(survey.net(row, 100, 120, 0.5), (1000 - 900 - 100, 1500 - 900 - 220))

    def test_pick_bytes_reaches_the_target(self):
        import survey
        funcs = [(k * 64, [0] * 16) for k in range(100)]
        got = survey.pick_bytes(funcs, 1000, 1)
        self.assertGreaterEqual(sum(len(w) * 4 for _, w in got), 1000)
        self.assertLess(sum(len(w) * 4 for _, w in got), 1000 + 64)


@unittest.skipUnless(RUN and unicorn, "ELITE_RUN names the host runner and unicorn must import")
class SurveyTests(unittest.TestCase):
    def test_stub_set_names_only_what_native_code_reaches(self):
        import survey
        base = 0x11C00000
        callee_a, callee_b, callee_c = base + 0x100, base + 0x200, base + 0x300
        body = [ins("daddiu", SP, SP, 0, 0, -16), ins("daddiu", SP, SP, 0, 0, 16), ins("jr", RA), 0]
        jal = lambda t: ins("jal", imm=t >> 2 & 0x3FFFFFF)  # noqa: E731
        funcs = [(base, [jal(callee_a), 0, ins("jr", RA), 0]),                 # native caller of a
                 (callee_a, [jal(callee_b), 0, ins("jr", RA), 0] + body),       # converted caller of b
                 (callee_b, body + body),
                 (callee_c, body + body)]                                      # only a pointer in the data names it
        image = bytearray(0x400) + struct.pack(">I", callee_c)
        need = survey.stub_set(funcs, [1, 2, 3], bytes(image), base, 0x400)
        self.assertEqual(need, {1, 3})

    def test_net_counts_the_second_order_at_ratio_r(self):
        import survey
        row = {"C": 1000, "B": 900}
        self.assertEqual(survey.net(row, 100, 120, 0.5), (1000 - 900 - 100, 1500 - 900 - 220))

    def test_pick_bytes_reaches_the_target(self):
        import survey
        funcs = [(k * 64, [0] * 16) for k in range(100)]
        got = survey.pick_bytes(funcs, 1000, 1)
        self.assertGreaterEqual(sum(len(w) * 4 for _, w in got), 1000)
        self.assertLess(sum(len(w) * 4 for _, w in got), 1000 + 64)


@unittest.skipUnless(RUN and unicorn, "ELITE_RUN names the host runner and unicorn must import")
class DifferentialTests(unittest.TestCase):
    def check(self, seed, trapping):
        r = random.Random(seed)
        words = gen_function(r, trapping)
        data = bytes(r.getrandbits(8) for _ in range(0x1000))
        want, got = run_unicorn(words, data), run_bytecode(words, data)
        self.assertEqual(got[0], want[0], "v0, seed %d" % seed)
        self.assertEqual(got[1], want[1], "memory, seed %d" % seed)

    def test_programs_cover_the_instruction_set(self):
        seen = {mips.decode(x).mn for seed in range(150) for t in (False, True) for x in gen_function(random.Random(seed), t) if mips.decode(x)}
        self.assertEqual(set(bc.MNEMONICS) - seen, set())

    def test_random_programs(self):
        for seed in range(150):
            self.check(seed, False)

    def test_trapping_adds(self):
        for seed in range(1000, 1060):
            self.check(seed, True)


if __name__ == "__main__":
    unittest.main()
