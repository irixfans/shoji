"""A small MIPS assembler for tests: `assemble(["addiu sp, sp, -16", "loop:", "bne a0, zero, loop", "nop"], base)` -> words.

Operands are register names or numbers, immediates, `off(base)` and labels (branches) or absolute addresses (j, jal)."""
import re

REGS = ["zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "s0", "s1", "s2", "s3", "s4", "s5",
        "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "s8", "ra"]
N64 = {"a4": 8, "a5": 9, "a6": 10, "a7": 11, "t0": 12, "t1": 13, "t2": 14, "t3": 15}

R3 = {"addu": 33, "subu": 35, "and": 36, "or": 37, "xor": 38, "nor": 39, "slt": 42, "sltu": 43, "add": 32, "sub": 34, "daddu": 45, "dsubu": 47,
      "dadd": 44, "dsub": 46}
SHIFT = {"sll": 0, "srl": 2, "sra": 3, "dsll": 56, "dsrl": 58, "dsra": 59, "dsll32": 60, "dsrl32": 62, "dsra32": 63}
SHIFTV = {"sllv": 4, "srlv": 6, "srav": 7, "dsllv": 20, "dsrlv": 22, "dsrav": 23}
IMM = {"addiu": 9, "slti": 10, "sltiu": 11, "andi": 12, "ori": 13, "xori": 14, "addi": 8, "daddiu": 25, "daddi": 24}
MEM = {"lb": 32, "lh": 33, "lwl": 34, "lw": 35, "lbu": 36, "lhu": 37, "lwr": 38, "lwu": 39, "sb": 40, "sh": 41, "swl": 42, "sw": 43, "sdl": 44,
       "sdr": 45, "swr": 46, "ld": 55, "sd": 63, "ldl": 26, "ldr": 27, "lwc1": 49, "swc1": 57, "ldc1": 53, "sdc1": 61, "ll": 48, "sc": 56,
       "lld": 52, "scd": 60}
MULDIV = {"mult": 24, "multu": 25, "div": 26, "divu": 27, "dmult": 28, "dmultu": 29, "ddiv": 30, "ddivu": 31}
BR2 = {"beq": 4, "bne": 5, "beql": 20, "bnel": 21}
BR1 = {"blez": 6, "bgtz": 7, "blezl": 22, "bgtzl": 23}
REGIMM = {"bltz": 0, "bgez": 1, "bltzl": 2, "bgezl": 3, "bltzal": 16, "bgezal": 17}


def reg(s):
    s = s.strip().lstrip("$")
    if s.isdigit():
        return int(s)
    if s in REGS:
        return REGS.index(s)
    if s in N64:
        return N64[s]
    if s == "fp":
        return 30
    raise ValueError("register " + s)


def num(s):
    return int(s.strip(), 0)


def encode(line, pc, labels):
    m = re.match(r"([\w.][\w.]*)\s*(.*)", line)
    op, args = m.group(1), [a.strip() for a in m.group(2).split(",")] if m.group(2) else []
    if op == "nop":
        return 0
    if op == ".word":
        return labels[args[0]] if args[0] in labels else num(args[0])
    if op in R3:
        return reg(args[1]) << 21 | reg(args[2]) << 16 | reg(args[0]) << 11 | R3[op]
    if op in SHIFT:
        return reg(args[1]) << 16 | reg(args[0]) << 11 | (num(args[2]) & 31) << 6 | SHIFT[op]
    if op in SHIFTV:
        return reg(args[2]) << 21 | reg(args[1]) << 16 | reg(args[0]) << 11 | SHIFTV[op]
    if op in IMM:
        return IMM[op] << 26 | reg(args[1]) << 21 | reg(args[0]) << 16 | num(args[2]) & 0xFFFF
    if op == "lui":
        return 15 << 26 | reg(args[0]) << 16 | num(args[1]) & 0xFFFF
    if op in MEM:
        mm = re.match(r"(-?\w+)\((\w+)\)", args[1])
        r = args[0]
        rt = int(r.lstrip("$")[1:]) if re.fullmatch(r"\$?f\d+", r) else reg(r)
        return MEM[op] << 26 | reg(mm.group(2)) << 21 | rt << 16 | num(mm.group(1)) & 0xFFFF
    if op in MULDIV:
        return reg(args[0]) << 21 | reg(args[1]) << 16 | MULDIV[op]
    if op in ("mfhi", "mflo"):
        return reg(args[0]) << 11 | (16 if op == "mfhi" else 18)
    if op in ("mthi", "mtlo"):
        return reg(args[0]) << 21 | (17 if op == "mthi" else 19)
    if op in ("movz", "movn"):
        return reg(args[1]) << 21 | reg(args[2]) << 16 | reg(args[0]) << 11 | (10 if op == "movz" else 11)
    if op in BR2:
        return BR2[op] << 26 | reg(args[0]) << 21 | reg(args[1]) << 16 | ((labels[args[2]] - pc - 4) >> 2) & 0xFFFF
    if op in BR1:
        return BR1[op] << 26 | reg(args[0]) << 21 | ((labels[args[1]] - pc - 4) >> 2) & 0xFFFF
    if op in REGIMM:
        return 1 << 26 | reg(args[0]) << 21 | REGIMM[op] << 16 | ((labels[args[1]] - pc - 4) >> 2) & 0xFFFF
    if op == "b":
        return 4 << 26 | ((labels[args[0]] - pc - 4) >> 2) & 0xFFFF
    if op in ("j", "jal"):
        t = labels[args[0]] if args[0] in labels else num(args[0])
        return (2 if op == "j" else 3) << 26 | (t >> 2) & 0x3FFFFFF
    if op == "jr":
        return reg(args[0]) << 21 | 8
    if op == "jalr":
        return reg(args[-1]) << 21 | (reg(args[0]) if len(args) > 1 else 31) << 11 | 9
    if op in ("syscall", "break", "sync"):
        return {"syscall": 12, "break": 13, "sync": 15}[op] | (num(args[0]) << 6 if args else 0)
    if op in ("mfc0", "mtc0", "dmfc0", "dmtc0"):
        sel = num(args[2]) if len(args) > 2 else 0
        return 16 << 26 | {"mfc0": 0, "dmfc0": 1, "mtc0": 4, "dmtc0": 5}[op] << 21 | reg(args[0]) << 16 | num(args[1]) << 11 | sel
    if op == "cache":
        mm = re.match(r"(-?\w+)\((\w+)\)", args[1])
        return 47 << 26 | reg(mm.group(2)) << 21 | num(args[0]) << 16 | num(mm.group(1)) & 0xFFFF
    if op in ("tlbr", "tlbwi", "tlbwr", "tlbp", "eret"):
        return 16 << 26 | 1 << 25 | {"tlbr": 1, "tlbwi": 2, "tlbwr": 6, "tlbp": 8, "eret": 24}[op]
    raise ValueError("cannot assemble: " + line)


def assemble(lines, base=0x81000000):
    """Words of the program placed at `base`. A line `name:` defines a label."""
    labels, body, pc = {}, [], base
    for ln in lines:
        ln = ln.strip()
        if not ln:
            continue
        if ln.endswith(":"):
            labels[ln[:-1]] = pc
            continue
        body.append((pc, ln))
        pc += 4
    return [encode(ln, p, labels) & 0xFFFFFFFF for p, ln in body]


def fetcher(words, base=0x81000000):
    def fetch(a):
        if not base <= a < base + 4 * len(words):
            raise KeyError(hex(a))
        return words[(a - base) // 4]
    return fetch
