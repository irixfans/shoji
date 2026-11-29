"""Seeded random scenarios for package ay: the functions slice 6 does not run (0x455c to 0x5634).

0x45cc (a branch to itself) and 0x57ec (a nop that runs into the next routine) never return, so only the byte comparison covers them."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import KSEG1
from scenarios import NODE_RAM

BUF = FZ + 0x400
LOCAL = 0x9200000001000000
GPRS = (1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27)


def rregs(nums):
    return lambda r, a: {n: r.getrandbits(64) for n in nums}


# 0x455c to 0x45b4: one routine per FP register 20 to 31 that moves a1 into it.
for i, off in enumerate((0x455C, 0x4564, 0x456C, 0x4574, 0x457C, 0x4584, 0x458C, 0x4594, 0x459C, 0x45A4, 0x45AC, 0x45B4)):
    fuzz("ay.fn_%05x.put_f%d" % (off, 20 + i), off, 1, lambda r: (r.getrandbits(64), r.getrandbits(64)), {}, ret_bits=0, noise=False, fout=(20 + i,),
         note="a1 into FP register %d" % (20 + i))

# 0x45e0: bit 15 of Config set and clear.
fuzz("ay.fn_045e0.config_bit15_clear", 0x45E0, 8, lambda r: (), {}, cp0=lambda r, a: {(16, 0): [r.getrandbits(32) & ~0x8000 | (r.choice((0, 0x8000)))]},
     ret_bits=64, noise=False, note="Config bit 15 set and clear")

fuzz("ay.fn_046d4.save_callee_regs", 0x46D4, 2, lambda r: (BUF,), {}, regs=rregs(range(16, 24)), ret_bits=0, noise=False, out=[(BUF, 80)], note="s0 to s8 saved")
fuzz("ay.fn_04700.load_callee_regs", 0x4700, 2, lambda r: (BUF,), {}, init=lambda r, a: [(BUF, rand_bytes(r, 80))], ret_bits=0, noise=False, note="s0 to s8 loaded")
fuzz("ay.fn_0472c.save_other_regs", 0x472C, 2, lambda r: (BUF,), {}, regs=rregs(GPRS), ret_bits=0, noise=False, out=[(BUF, 256)], note="the other registers saved")

# 0x47a8: Random's low bits and the two device words.
fuzz("ay.fn_047a8.hub_random", 0x47A8, 6, lambda r: (), {}, noise=False, ret_bits=64,
     dev=lambda r, a: {0x9200000001200020: r.getrandbits(64), 0x9200000001030100: r.getrandbits(64)},
     cp0=lambda r, a: {(1, 0): [r.getrandbits(32)]}, note="random device words and Random values")

# 0x4800 and 0x4848: the node block's address, with and without the second doubleword.
fuzz("ay.fn_04800.node_block_addr", 0x4800, 6, lambda r: (r.choice((0, 2)), r.choice((0, 1, 5))), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(NODE_RAM + (n << 32) + 0x2000 + o, rand_bytes(r, 8)) for n in (0, 2) for o in (8, 40)], note="each node, flag clear and set")
fuzz("ay.fn_04848.local_block_addr", 0x4848, 6, lambda r: (), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(NODE_RAM + (n << 32) + 0x2000 + o, rand_bytes(r, 8)) for n in (0, 2) for o in (8, 40)],
     dev=lambda r, a: {0x9200000001600000: (r.choice((0, 2)) << 8) | r.getrandbits(8) | (r.getrandbits(40) << 16), LOCAL + 0x20: r.choice((0, 1, 7))},
     note="each node, the flag word zero or not")

# 0x4cb0, 0x4ed0, 0x4fa4: the reset-path steps, callees stubbed, $f0 kept in a register.
F0 = lambda r, a: {"f0": r.getrandbits(64)}
fuzz("ay.fn_04cb0.reset_step_a", 0x4CB0, 4, lambda r: (), {0x5914: (0, "z"), 0x3470: (0, "z"), 0x34EC: (0, "z"), 0x3B10: (3, "s"), 0x4004: (2, "s"), 0x58438: (2, "s")},
     noise=False, ret_bits=0, regs=F0, fout=(0,), dev=lambda r, a: {0x9000000010000090: r.choice((0, 1, 5)), LOCAL + 0x20: r.getrandbits(3)},
     note="the machine word zero and not, each register slot")
fuzz("ay.fn_04ed0.reset_step_b", 0x4ED0, 3, lambda r: (), {0x59A0: (0, "z"), 0x5AC1C: (0, "a"), 0x4004: (2, "s"), 0x58438: (2, "s")},
     noise=False, ret_bits=0, regs=F0, fout=(0,), note="a node window from the stubbed 0x5ac1c")
fuzz("ay.fn_04fa4.reset_step_c", 0x4FA4, 3, lambda r: (), {0x5914: (0, "z"), 0x3470: (0, "z"), 0x34EC: (0, "z"), 0x356C: (0, "z"), 0x5A98: (1, "s"), 0x5AC1C: (0, "a"),
                                                             0x4004: (2, "s"), 0x58438: (2, "s")},
     noise=False, ret_bits=0, regs=F0, fout=(0,), note="the five calls, then a node window from the stubbed 0x5ac1c")

# 0x50c8, 0x512c, 0x513c, 0x54d8: the registers parked in FP registers.
PARKED = (1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25)
fuzz("ay.fn_050c8.park_regs", 0x50C8, 2, lambda r: (), {}, regs=rregs(PARKED), noise=False, ret_bits=0, fout=tuple(range(6, 26)) + (27, 28, 29), note="the general registers into FP 6 to 29")
fuzz("ay.fn_0513c.unpark_regs", 0x513C, 2, lambda r: (), {}, regs=lambda r, a: {"f%d" % n: r.getrandbits(64) for n in range(6, 30)}, noise=False, ret_bits=64,
     note="FP 6 to 29 into the general registers")
fuzz("ay.fn_0512c.enable_fp", 0x512C, 2, lambda r: (), {}, regs=lambda r, a: {"f%d" % n: r.getrandbits(64) for n in range(6, 30)}, noise=False, ret_bits=64,
     cp0=lambda r, a: {(12, 0): [r.getrandbits(32) & 0xFFFF]}, note="Status with bits 29 and 26 set, then the restore it runs into")
fuzz("ay.fn_054d8.dump_parked_regs", 0x54D8, 3, lambda r: (BUF,), {}, noise=False, ret_bits=0, out=[(BUF, 320)],
     regs=lambda r, a: {**{"f%d" % n: r.getrandbits(64) for n in range(6, 32)}, **{n: r.getrandbits(64) for n in (7, 23, 26, 27, 30)}},
     cp0=lambda r, a: {(c, 0): [r.getrandbits(32)] for c in (12, 13, 14, 8, 30, 27, 17)}, note="every CP0 register the dump reads")

# 0x5598: calls t0 (an a4 here) with gp from t1.
fuzz("ay.fn_05598.call_with_gp", 0x5598, 2, lambda r: (), {0x3470: (2, "s")}, noise=False, ret_bits=64,
     regs=lambda r, a: {8: KSEG1 + 0x3470, 9: r.getrandbits(64)}, note="a call through t0")

# 0x5634: the words stored, with the span empty, a part of a step and several steps.
fuzz("ay.fn_05634.fill_words", 0x5634, 8, lambda r: (BUF, BUF + r.choice((0, 1, 8, 32, 33, 100, 256)), r.getrandbits(64)), {}, noise=False, ret_bits=64,
     out=[(BUF, 0x200)], note="end at, below and above p, in and between steps")
