"""The integer subset of MIPS III/IV that the bytecode carries: word to instruction and back.

An instruction is `Ins(mn, rs, rt, rd, sa, imm)`: `imm` is the sign- or zero-extended 16-bit field as the mnemonic
reads it (branch offsets in words), and a `j`/`jal` word keeps its 26-bit target in `imm`. `decode` returns None for a
word outside the subset (coprocessor, cache, sync, traps, ll/sc, link-and-branch, likely branches).
"""
from collections import namedtuple

Ins = namedtuple("Ins", "mn rs rt rd sa imm")

SPECIAL = {
    0: "sll", 2: "srl", 3: "sra", 4: "sllv", 6: "srlv", 7: "srav", 8: "jr", 9: "jalr", 10: "movz", 11: "movn",
    16: "mfhi", 17: "mthi", 18: "mflo", 19: "mtlo", 20: "dsllv", 22: "dsrlv", 23: "dsrav", 24: "mult", 25: "multu",
    26: "div", 27: "divu", 28: "dmult", 29: "dmultu", 30: "ddiv", 31: "ddivu", 32: "add", 33: "addu", 34: "sub",
    35: "subu", 36: "and", 37: "or", 38: "xor", 39: "nor", 42: "slt", 43: "sltu", 44: "dadd", 45: "daddu",
    46: "dsub", 47: "dsubu", 56: "dsll", 58: "dsrl", 59: "dsra", 60: "dsll32", 62: "dsrl32", 63: "dsra32",
}
PRIMARY = {
    2: "j", 3: "jal", 4: "beq", 5: "bne", 6: "blez", 7: "bgtz", 8: "addi", 9: "addiu", 10: "slti", 11: "sltiu",
    12: "andi", 13: "ori", 14: "xori", 15: "lui", 24: "daddi", 25: "daddiu", 26: "ldl", 27: "ldr", 32: "lb",
    33: "lh", 34: "lwl", 35: "lw", 36: "lbu", 37: "lhu", 38: "lwr", 39: "lwu", 40: "sb", 41: "sh", 42: "swl",
    43: "sw", 44: "sdl", 45: "sdr", 46: "swr", 55: "ld", 63: "sd",
}
REGIMM = {0: "bltz", 1: "bgez"}

R3 = "add addu sub subu and or xor nor slt sltu dadd daddu dsub dsubu movz movn".split()
SHV = "sllv srlv srav dsllv dsrlv dsrav".split()             # rd, rt, rs
SH = "sll srl sra dsll dsrl dsra dsll32 dsrl32 dsra32".split()   # rd, rt, sa
MD = "mult multu div divu dmult dmultu ddiv ddivu".split()   # rs, rt
MF = ["mfhi", "mflo"]                                         # rd
MT = ["mthi", "mtlo"]                                         # rs
IMMS = "addi addiu daddi daddiu slti sltiu".split()           # rt, rs, signed
IMMU = "andi ori xori".split()                                # rt, rs, unsigned
MEMSIZE = {"lb": 1, "lbu": 1, "sb": 1, "lh": 2, "lhu": 2, "sh": 2, "lw": 4, "lwu": 4, "sw": 4, "lwl": 4, "lwr": 4,
           "swl": 4, "swr": 4, "ld": 8, "sd": 8, "ldl": 8, "ldr": 8, "sdl": 8, "sdr": 8}
BR2 = ["beq", "bne"]
BR1 = ["blez", "bgtz", "bltz", "bgez"]
BRANCHES = BR2 + BR1
JUMPS = ["j", "jal"]
CTRL = BRANCHES + JUMPS + ["jr", "jalr"]

OF = {"sllv": 4, "srlv": 6, "srav": 7, "dsllv": 20, "dsrlv": 22, "dsrav": 23}
FUNCT = {v: k for k, v in SPECIAL.items()}
OPC = {v: k for k, v in PRIMARY.items()}
RIMM = {v: k for k, v in REGIMM.items()}


def sx16(v):
    return v - 0x10000 if v & 0x8000 else v


def decode(w):
    """The instruction for word `w`, or None when it is outside the subset or has stray bits set."""
    i = _decode(w)
    return i if i is not None and encode(i) == w else None


def _decode(w):
    op, rs, rt, rd, sa, imm = w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31, w & 0xFFFF
    if op == 0:
        mn = SPECIAL.get(w & 63)
        if mn is None:
            return None
        return Ins(mn, rs, rt, rd, sa, 0)
    if op == 1:
        mn = REGIMM.get(rt)
        return None if mn is None else Ins(mn, rs, 0, 0, 0, sx16(imm))
    mn = PRIMARY.get(op)
    if mn is None:
        return None
    if mn in JUMPS:
        return Ins(mn, 0, 0, 0, 0, w & 0x3FFFFFF)
    if mn in IMMU or mn == "lui":
        return Ins(mn, rs, rt, 0, 0, imm)
    return Ins(mn, rs, rt, 0, 0, sx16(imm))


def encode(i):
    mn = i.mn
    if mn in FUNCT:
        return (i.rs << 21) | (i.rt << 16) | (i.rd << 11) | (i.sa << 6) | FUNCT[mn]
    if mn in RIMM:
        return (1 << 26) | (i.rs << 21) | (RIMM[mn] << 16) | (i.imm & 0xFFFF)
    if mn in JUMPS:
        return (OPC[mn] << 26) | i.imm
    return (OPC[mn] << 26) | (i.rs << 21) | (i.rt << 16) | (i.imm & 0xFFFF)
