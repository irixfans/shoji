"""MIPS instruction decoding shared by recomps: fields, mnemonics, and which instructions are branches, loads and stores."""
import collections
import struct

M = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF


def sx(v, bits):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


class Insn:
    __slots__ = ("addr", "w", "op", "rs", "rt", "rd", "sa", "fn", "imm", "name", "kind")

    def __init__(self, addr, w):
        self.addr, self.w = addr, w
        self.op, self.rs, self.rt, self.rd = w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        self.sa, self.fn, self.imm = (w >> 6) & 31, w & 63, sx(w, 16)
        self.name, self.kind = decode(self)

    @property
    def uimm(self):
        return self.w & 0xFFFF

    def target(self):
        """The `j`/`jal` target: the top bits come from the delay slot's address, the rest from the instruction."""
        return ((self.addr + 4) & ~0x0FFFFFFF & self.mask()) | ((self.w & 0x3FFFFFF) << 2)

    def btarget(self):
        return (self.addr + 4 + (self.imm << 2)) & self.mask()

    def mask(self):
        return M64 if self.addr >> 32 else M


SPECIAL = {0: "sll", 2: "srl", 3: "sra", 4: "sllv", 6: "srlv", 7: "srav", 8: "jr", 9: "jalr", 10: "movz", 11: "movn", 12: "syscall",
           13: "break", 15: "sync", 16: "mfhi", 17: "mthi", 18: "mflo", 19: "mtlo", 20: "dsllv", 22: "dsrlv", 23: "dsrav", 24: "mult",
           25: "multu", 26: "div", 27: "divu", 28: "dmult", 29: "dmultu", 30: "ddiv", 31: "ddivu", 32: "add", 33: "addu", 34: "sub",
           35: "subu", 36: "and", 37: "or", 38: "xor", 39: "nor", 42: "slt", 43: "sltu", 44: "dadd", 45: "daddu", 46: "dsub", 47: "dsubu",
           48: "tge", 49: "tgeu", 50: "tlt", 51: "tltu", 52: "teq", 54: "tne", 56: "dsll", 58: "dsrl", 59: "dsra", 60: "dsll32",
           62: "dsrl32", 63: "dsra32"}
REGIMM = {0: "bltz", 1: "bgez", 2: "bltzl", 3: "bgezl", 16: "bltzal", 17: "bgezal", 18: "bltzall", 19: "bgezall"}
OPS = {2: "j", 3: "jal", 4: "beq", 5: "bne", 6: "blez", 7: "bgtz", 8: "addi", 9: "addiu", 10: "slti", 11: "sltiu", 12: "andi", 13: "ori",
       14: "xori", 15: "lui", 20: "beql", 21: "bnel", 22: "blezl", 23: "bgtzl", 24: "daddi", 25: "daddiu", 26: "ldl", 27: "ldr",
       32: "lb", 33: "lh", 34: "lwl", 35: "lw", 36: "lbu", 37: "lhu", 38: "lwr", 39: "lwu", 40: "sb", 41: "sh", 42: "swl", 43: "sw",
       44: "sdl", 45: "sdr", 46: "swr", 47: "cache", 48: "ll", 49: "lwc1", 50: "lwc2", 51: "pref", 52: "lld", 53: "ldc1", 55: "ld",
       56: "sc", 57: "swc1", 60: "scd", 61: "sdc1", 63: "sd"}
BRANCH = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl",
          "bltzal", "bgezal", "bltzall", "bgezall", "bc1f", "bc1t", "bc1fl", "bc1tl"}
LIKELY = {"beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl", "bltzall", "bgezall", "bc1fl", "bc1tl"}
LINK = {"bltzal", "bgezal", "bltzall", "bgezall"}
LOAD = {"lb", "lbu", "lh", "lhu", "lw", "lwu", "ld", "lwl", "lwr", "ldl", "ldr"}
STORE = {"sb", "sh", "sw", "sd", "swl", "swr", "sdl", "sdr"}


def decode(i):
    """(mnemonic, kind). kind: alu, branch, jump, load, store, cp0, fp, sys, bad."""
    if i.op == 0:
        n = SPECIAL.get(i.fn)
    elif i.op == 1:
        n = REGIMM.get(i.rt)
    elif i.op == 16:
        n = {0: "mfc0", 1: "dmfc0", 4: "mtc0", 5: "dmtc0"}.get(i.rs) if i.rs < 16 else {1: "tlbr", 2: "tlbwi", 6: "tlbwr", 8: "tlbp", 24: "eret"}.get(i.fn)
    elif i.op == 17 and i.rs == 8:
        n = ("bc1f", "bc1t", "bc1fl", "bc1tl")[i.rt & 3]
    elif i.op in (17, 18, 19):
        n = "cop%d" % (i.op - 16)
    else:
        n = OPS.get(i.op)
    if n is None:
        return "bad", "bad"
    if n in BRANCH:
        k = "branch"
    elif n in ("j", "jal", "jr", "jalr"):
        k = "jump"
    elif n in LOAD:
        k = "load"
    elif n in STORE:
        k = "store"
    elif n in ("mfc0", "mtc0", "dmfc0", "dmtc0", "cache", "sync", "tlbr", "tlbwi", "tlbwr", "tlbp", "eret", "syscall", "break"):
        k = "cp0"
    elif n.startswith("cop") or n in ("lwc1", "swc1", "ldc1", "sdc1", "lwc2"):
        k = "fp"
    elif n in ("ll", "lld", "sc", "scd", "ldl", "ldr", "sdl", "sdr", "dmult", "dmultu", "ddiv", "ddivu", "tge", "tgeu",
               "tlt", "tltu", "teq", "tne", "pref"):
        k = "unsup"
    else:
        k = "alu"
    return n, k


