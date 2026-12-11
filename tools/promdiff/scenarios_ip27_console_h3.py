"""Scenarios for the instruction disassembler 0x16c74: one instruction word per case, every opcode group and operand form.

Every callee is stubbed; the delay-slot recursion runs as the function itself on a second word (a nop unless a case says otherwise).
The register and symbol helpers answer from fixed lists, so the order of their calls is compared."""
import random

from fuzz import ENTRY_SP, FZ
from harness import M64, Scenario, Stub
from scenarios import GP, NODE_WIN, add, frame_printf, in_frame

ADDR = FZ + 0x100
SYM = FZ + 0x40


def R(op, rs, rt, rd, sa, f):
    return op << 26 | rs << 21 | rt << 16 | rd << 11 | sa << 6 | f


def I(op, rs, rt, imm):
    return op << 26 | rs << 21 | rt << 16 | (imm & 0xFFFF)


def case(label, word, opt=0, cont=0, sym0=SYM, tgt=SYM, delay=0, ctx=0, noise=False):
    sx = lambda w: (w - (1 << 32) if w >> 31 else w) & M64
    rng = random.Random(label)
    names = [0x1000 + 0x40 * k + rng.randrange(8) * 8 for k in range(16)]
    fps = [0x2000 + 0x40 * k for k in range(16)]
    stubs = {
        0x16B98: Stub(lambda m, a: sx(word) if a[0] == ADDR else sx(delay), 1, "fn_16b98"),
        0x16BA0: Stub([sym0, tgt, SYM, 0, SYM], 3, "fn_16ba0", in_frame),
        0x16AA4: Stub(names, 4, "fn_16aa4", in_frame),
        0x16A6C: Stub(fps, 1, "fn_16a6c"),
        0x16A34: Stub([0x3000 + 0x40 * k for k in range(16)], 1, "fn_16a34"),
        0x57844: Stub(0, 8, "fn_57844", frame_printf),
        0x5AE70: Stub([ctx, 0], 1, "fn_5ae70", in_frame),
        0x32D00: Stub(0, 1, "fn_32d00"),
        0x16B3C: Stub(0, 1, "fn_16b3c"),
    }
    seed = random.Random(label).getrandbits(64)
    init = [(ENTRY_SP - 0x400 + 8 * k, ((seed * (k + 3)) & M64).to_bytes(8, "big")) for k in range(128)] if noise else []
    add(Scenario("ip27con_h3.fn_16c74.disassemble_instruction_" + label, 0x16C74, args=(ADDR, opt, cont), ram=[(FZ, FZ + 0x10000)] + NODE_WIN,
                 init=init, regs={"gp": GP}, stubs=stubs, budget=300000,
                 note="one instruction word: " + label))


# Special: every operand form
SP = [(0, "nop"), (R(0, 0, 0, 0, 1, 0), "ssnop"), (R(0, 0, 1, 0, 2, 0), "sll_zero"), (R(0, 0, 3, 2, 4, 0), "sll"), (R(0, 0, 3, 2, 4, 2), "srl"),
      (R(0, 5, 6, 7, 0, 4), "sllv"), (R(0, 5, 6, 7, 0, 7), "srav"), (R(0, 5, 6, 7, 0, 5), "reserved5"), (R(0, 9, 0, 0, 0, 8), "jr"),
      (R(0, 9, 0, 31, 0, 9), "jalr"), (R(0, 5, 6, 7, 0, 10), "movz"), (R(0, 0, 0, 0, 3, 12), "syscall"), (R(0, 0, 0, 0, 0, 15), "sync"),
      (R(0, 3, 4, 0, 0, 13), "break_zero"), (R(0, 3, 4, 5, 6, 13), "break_code"), (R(0, 0, 0, 5, 0, 16), "mfhi"), (R(0, 5, 0, 0, 0, 17), "mthi"),
      (R(0, 0, 0, 6, 0, 18), "mflo"), (R(0, 7, 0, 0, 0, 19), "mtlo"), (R(0, 5, 6, 7, 0, 22), "dsrlv"), (R(0, 5, 6, 0, 0, 24), "mult"),
      (R(0, 5, 6, 0, 0, 30), "ddiv"), (R(0, 5, 6, 7, 0, 32), "add"), (R(0, 5, 6, 7, 0, 33), "addu"), (R(0, 5, 0, 6, 0, 33), "addu_move"),
      (R(0, 5, 0, 0, 0, 33), "addu_move_rd0"), (R(0, 0, 0, 6, 0, 33), "addu_move_rs0"), (R(0, 0, 0, 0, 0, 33), "addu_zeros"),
      (R(0, 5, 0, 6, 0, 37), "or_move"), (R(0, 0, 0, 0, 0, 37), "or_zeros"), (R(0, 5, 6, 7, 0, 37), "or"), (R(0, 5, 0, 6, 0, 45), "daddu_move"),
      (R(0, 5, 6, 7, 0, 45), "daddu"), (R(0, 1, 2, 0, 0, 48), "tge"), (R(0, 1, 2, 0, 0, 52), "teq"), (R(0, 1, 2, 0, 0, 53), "reserved53"),
      (R(0, 2, 3, 4, 5, 56), "dsll"), (R(0, 0, 3, 4, 31, 58), "dsrl"), (R(0, 1, 3, 4, 7, 60), "dsll32"), (R(0, 0, 3, 4, 1, 63), "dsra32"),
      (R(0, 0, 2, 3, 0, 1), "movf"), (R(0, 1, 2, 3, 0, 1) | 1 << 16 | 2 << 18, "movt")]
for w, lab in SP:
    case("special_" + lab, w)
case("special_ssnop_opt", R(0, 0, 0, 0, 1, 0), opt=1)
case("special_sllv_opt", R(0, 5, 6, 7, 0, 4), opt=5)
case("special_sllv_cont", R(0, 5, 6, 7, 0, 4), cont=1)
case("special_jalr_delay", R(0, 9, 0, 31, 0, 9), delay=R(0, 5, 6, 7, 0, 32))

for rt in (0, 1, 2, 3, 5, 16, 17, 18, 19, 8, 9, 10, 11, 12, 14, 13):
    case("regimm_%d" % rt, I(1, 3, rt, 0x1234 if rt & 1 else -8))
case("regimm_nosym", I(1, 3, 1, 0x10), tgt=0)

for op, nm in ((2, "j"), (3, "jal")):
    case(nm, op << 26 | 0x123456)
    case(nm + "_nosym", op << 26 | 0x3FFFFFF, tgt=0)
case("j_delay", 2 << 26 | 0x40, delay=I(8, 4, 5, 1))
for op in (4, 5, 6, 7, 20, 21, 22, 23):
    case("branch_%d" % op, I(op, 4, 5, 0x20))
    case("branch_%d_back" % op, I(op, 4, 5, -3), tgt=0)
case("branch_b", I(4, 0, 0, 0x8000))
case("branch_beq_rs0", I(4, 0, 5, 7))
case("branch_beq_rt0", I(4, 4, 0, 7))
case("branch_blez_opt", I(6, 4, 0, 7), opt=1)

for op in (8, 9, 10, 11, 12, 13, 14, 15, 24, 25, 28, 29, 30, 31, 59):
    case("imm_%d" % op, I(op, 4, 5, 0x8123))
    case("imm_%d_rs0" % op, I(op, 0, 5, 0x8123))
case("imm_addiu_opt", I(9, 4, 5, 0x10), opt=1)
case("imm_lui_cont", I(15, 4, 5, 0x10), cont=1)

for rs in (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 16, 24, 25, 31):
    case("cop0_%d" % rs, I(16, rs, 5, 0x6800 | 0x18 if rs in (16, 24) else 0x6800))
case("cop0_bc_rt1", I(16, 8, 3, 4))
for rs in (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15):
    case("cop2_%d" % rs, I(18, rs, 5, 0x6800 | 0x25))
case("cop2_bc_rt2", I(18, 8, 2, 4))

for rs in (0, 1, 2, 3, 4, 5, 6, 7, 9, 15, 22, 31):
    case("cop1_%d" % rs, I(17, rs, 5, 0x6800 | 0x25))
case("cop1_bc_cc0", I(17, 8, 1, 4))
case("cop1_bc_cc2", I(17, 8, 2 | 4, 4))
for rs in (16, 17, 20, 21):
    for f in (0, 3, 4, 6, 12, 13, 17, 18, 19, 21, 22, 32, 36, 37, 35, 8, 62, 63):
        case("cop1_fmt%d_f%d" % (rs, f), R(17, rs, 5, 6, 7, f))
case("cop1_movf_cc6", R(17, 16, 24, 6, 7, 17))
case("cop1_movt", R(17, 16, 1 | 3 << 2, 6, 7, 17))
case("cop1_cmp_cc", R(17, 17, 5, 6, 2 << 0, 50) | 5 << 8)
case("cop1_cmp_cc0", R(17, 17, 5, 6, 0, 49))
case("cop1_cmp_cc_hi", R(17, 17, 5, 6, 0, 57) | 7 << 8)

for f in (0, 1, 2, 7, 8, 9, 10, 15, 16, 32, 33, 34, 40, 42, 48, 56, 58, 59, 60, 63):
    case("cop1x_%d" % f, R(19, 3, 4, 5, 6, f))

for op in (32, 33, 34, 35, 36, 40, 43, 55, 63, 26, 52, 60, 49, 53, 57, 61, 50, 54, 58, 62, 51):
    case("mem_%d" % op, I(op, 29, 5, -0x10 if op & 1 else 0x20))
case("mem_opt", I(35, 29, 5, 0x20), opt=1)
for idx in range(8):
    for which in (0, 1, 2, 3):
        if idx in (0, 5) or which == 0:
            case("cache_%d_%d" % (idx, which), I(47, 29, which | idx << 2, 0x40))
case("cache_idx3_noise", I(47, 29, 3 << 2, 0x40), noise=True)

case("context_fail", R(0, 5, 6, 7, 0, 32), ctx=1)
case("no_symbol", R(0, 5, 6, 7, 0, 32), sym0=0)
