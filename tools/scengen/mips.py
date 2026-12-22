"""A small MIPS III/IV decoder: what the generator needs to know about an instruction without running it.

Only the integer subset the firmware uses is named; anything else decodes as `bad`. Addresses are 32 bits on an o32 image and 64 on an
n64 one: a branch or jump target keeps the width of the address it is taken from.
"""
import dataclasses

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
CONDITIONAL = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl", "bltzal", "bgezal", "bltzall", "bgezall"}
LIKELY = {"beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl", "bltzall", "bgezall"}
LINK_BRANCH = {"bltzal", "bgezal", "bltzall", "bgezall"}
# load name -> (size, aligned word it touches when unaligned); the byte count is what a load of that name reads
LOADS = {"lb": 1, "lbu": 1, "lh": 2, "lhu": 2, "lw": 4, "lwu": 4, "ld": 8, "ll": 4, "lld": 8, "lwl": 4, "lwr": 4, "ldl": 8, "ldr": 8, "lwc1": 4, "ldc1": 8}
STORES = {"sb": 1, "sh": 2, "sw": 4, "sd": 8, "swl": 4, "swr": 4, "sdl": 8, "sdr": 8, "sc": 4, "scd": 8, "swc1": 4, "sdc1": 8}
DELAYED = CONDITIONAL | {"j", "jal", "jr", "jalr"}
M32 = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF


def sx(v, bits):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


@dataclasses.dataclass(frozen=True)
class Insn:
    addr: int
    w: int
    name: str

    @property
    def op(self):
        return self.w >> 26

    @property
    def rs(self):
        return (self.w >> 21) & 31

    @property
    def rt(self):
        return (self.w >> 16) & 31

    @property
    def rd(self):
        return (self.w >> 11) & 31

    @property
    def imm(self):
        return sx(self.w, 16)

    @property
    def uimm(self):
        return self.w & 0xFFFF

    @property
    def conditional(self):
        if self.name not in CONDITIONAL:
            return False
        # beq/bne on the same register (or beq zero, zero) never varies: an unconditional branch spelled as a compare
        return not (self.name in ("beq", "bne") and self.rs == self.rt)

    @property
    def delayed(self):
        return self.name in DELAYED

    @property
    def likely(self):
        return self.name in LIKELY

    @property
    def is_call(self):
        return self.name in ("jal", "jalr") or self.name in LINK_BRANCH

    @property
    def btarget(self):
        return (self.addr + 4 + (self.imm << 2)) & (M32 if self.addr <= M32 else M64)

    @property
    def jtarget(self):
        return (self.addr & ~0x0FFFFFFF & (M32 if self.addr <= M32 else M64)) | ((self.w & 0x3FFFFFF) << 2)

    def reads_writes(self):
        """(registers read, registers written) by encoding class; enough for argument liveness and v0 tracking."""
        n, rs, rt, rd = self.name, self.rs, self.rt, self.rd
        if n in ("sll", "srl", "sra", "dsll", "dsrl", "dsra", "dsll32", "dsrl32", "dsra32"):
            r, w = {rt}, {rd}
        elif n in ("jr", "mthi", "mtlo"):
            r, w = {rs}, set()
        elif n == "jalr":
            r, w = {rs}, {rd}
        elif n in ("mfhi", "mflo"):
            r, w = set(), {rd}
        elif n in ("mult", "multu", "div", "divu", "dmult", "dmultu", "ddiv", "ddivu", "tge", "tgeu", "tlt", "tltu", "teq", "tne"):
            r, w = {rs, rt}, set()
        elif n in ("movz", "movn"):
            r, w = {rs, rt, rd}, {rd}
        elif self.op == 0:
            r, w = {rs, rt}, {rd}
        elif n in CONDITIONAL:
            r, w = ({rs, rt} if n in ("beq", "bne", "beql", "bnel") else {rs}), ({31} if n in LINK_BRANCH else set())
        elif n == "jal":
            r, w = set(), {31}
        elif n == "j":
            r, w = set(), set()
        elif n == "lui":
            r, w = set(), {rt}
        elif n in LOADS and n not in ("lwc1", "ldc1"):
            r, w = ({rs, rt} if n in ("lwl", "lwr", "ldl", "ldr") else {rs}), {rt}
        elif n in STORES or n in ("lwc1", "ldc1", "cache", "pref"):
            r, w = ({rs, rt} if n not in ("lwc1", "ldc1", "cache", "pref", "swc1", "sdc1") else {rs}), ({rt} if n in ("sc", "scd") else set())
        elif n == "cop1":     # the rs field is the sub-operation: only the move-to/from forms touch a general register (rt)
            r, w = ({rt}, set()) if rs in (4, 5, 6) else (set(), {rt}) if rs in (0, 1, 2) else (set(), set())
        elif n in ("mfc0", "dmfc0"):
            r, w = set(), {rt}
        elif n in ("mtc0", "dmtc0"):
            r, w = {rt}, set()
        elif self.op in (8, 9, 10, 11, 12, 13, 14, 24, 25):
            r, w = {rs}, {rt}
        else:
            r, w = {rs}, set()
        return r - {0}, w - {0}

    def mem_access(self):
        """(bytes, is_store) for a load or store, else None."""
        if self.name in LOADS:
            return LOADS[self.name], False
        if self.name in STORES:
            return STORES[self.name], True
        return None


def decode(addr, w):
    op = w >> 26
    if op == 0:
        n = SPECIAL.get(w & 63)
        if n == "sll" and w == 0:
            n = "nop"
    elif op == 1:
        n = REGIMM.get((w >> 16) & 31)
    elif op == 16:
        rs = (w >> 21) & 31
        n = {0: "mfc0", 1: "dmfc0", 4: "mtc0", 5: "dmtc0"}.get(rs) if rs < 16 else {1: "tlbr", 2: "tlbwi", 6: "tlbwr", 8: "tlbp", 24: "eret"}.get(w & 63)
    elif op in (17, 18, 19):
        n = "cop%d" % (op - 16)
    else:
        n = OPS.get(op)
    return Insn(addr, w, n or "bad")


def decode_range(fetch, start, size):
    """{address: Insn} of the words in [start, start+size)."""
    return {a: decode(a, fetch(a)) for a in range(start, start + size, 4)}


@dataclasses.dataclass
class Cfg:
    """Static shape of a routine: its instructions, basic-block leaders, conditional branches and call sites."""
    start: int
    size: int
    insns: dict
    leaders: list
    branches: list          # addresses of conditional branches
    calls: dict             # address of a jal -> target (a jalr has no static target)
    indirect: list          # addresses of jalr and of jr through a register that is not ra


def build_cfg(fetch, start, size):
    ins = decode_range(fetch, start, size)
    end = start + size
    leaders = {start}
    branches, calls, indirect = [], {}, []
    for a, i in ins.items():
        if not i.delayed:
            continue
        if i.name in CONDITIONAL:
            if i.conditional:
                branches.append(a)
            if start <= i.btarget < end:
                leaders.add(i.btarget)
            leaders.add(a + 8)
        elif i.name == "j" and start <= i.jtarget < end:
            leaders.add(i.jtarget)
            leaders.add(a + 8)
        elif i.name == "jal":
            calls[a] = i.jtarget
        elif i.name == "jalr":
            indirect.append(a)
        elif i.name == "jr" and i.rs != 31:
            indirect.append(a)
    return Cfg(start, size, ins, sorted(x for x in leaders if start <= x < end), sorted(branches), calls, sorted(indirect))


def arity(fetch, start, size, nargs=4):
    """Argument registers (a0..a3, or a0..a7 on n64) the routine reads before it writes them, as a count from a0: the callee's own view of its arguments."""
    end = start + size
    ins = decode_range(fetch, start, size)
    use, kill, nxt = {}, {}, {}
    clobber = set(range(2, 16)) | {24, 25}
    for a, i in ins.items():
        u, d = i.reads_writes()
        if i.name in ("jal", "jalr"):
            d = d | clobber
        use[a], kill[a] = u, d
        if i.delayed:
            u2, d2 = ins[a + 4].reads_writes() if a + 4 in ins else (set(), set())
            use[a] = u | (u2 - d)
            kill[a] = d | d2
            if i.name == "j":
                s = [i.jtarget]
            elif i.name == "jr":
                s = []
            elif i.name in ("jal", "jalr"):
                s = [a + 8]
            else:
                s = [i.btarget, a + 8]
            nxt[a] = [t for t in s if t in ins]
            nxt[a + 4] = None
        elif a not in nxt:
            nxt[a] = [a + 4] if a + 4 in ins else []
    live = {a: set() for a in ins}
    changed = True
    while changed:
        changed = False
        for a in sorted(ins, reverse=True):
            if nxt.get(a) is None:
                continue
            out = set()
            for t in nxt[a]:
                out |= live[t]
            new = use[a] | (out - kill[a])
            if new != live[a]:
                live[a] = new
                changed = True
    used = live[start] & set(range(4, 4 + nargs))
    return max((r - 3 for r in used), default=0), used


def constants(cfg, wide=False):
    """Immediates the routine compares and masks with, and the constants it builds with lui: the values worth trying for its arguments.
    On an n64 image they are sign-extended to 64 bits, as the registers hold them."""
    out = set()
    ins = cfg.insns
    m = M64 if wide else M32
    for a, i in ins.items():
        n = i.name
        if n in ("slti", "sltiu", "addiu", "addi") or (wide and n in ("daddiu", "daddi")):
            out.update({i.imm & m, (-i.imm) & m, (i.imm + 1) & m, (i.imm - 1) & m})
        elif n in ("andi", "ori", "xori"):
            out.add(i.uimm)
            if n == "andi":
                out.update({i.uimm & -i.uimm, (i.uimm + 1) & m})
        elif n == "lui":
            hi = sx(i.uimm << 16, 32) & m
            out.add(hi)
            nxt = ins.get(a + 4)
            if nxt is not None and (nxt.name in ("ori", "addiu") or (wide and nxt.name == "daddiu")) and nxt.rs == i.rt:
                v = (hi | nxt.uimm) if nxt.name == "ori" else (hi + nxt.imm) & m
                out.update({v, (v + 1) & m, (v - 1) & m})
        elif n in ("sll", "srl", "sra"):
            out.add(1 << (i.w >> 6 & 31) if n == "sll" else 1 << (31 - (i.w >> 6 & 31)))
    return sorted(x & m for x in out)


def global_refs(cfg, ok, wide=False):
    """[(address, bytes, is_store)] of the fixed addresses the routine loads or stores through a constant it builds (lui, then addiu or ori) for which
    `ok(address)` holds: its globals and the low-memory words it reads. On an n64 image the constant is the sign-extended 32-bit value."""
    out = set()
    ins = cfg.insns
    m = M64 if wide else M32
    for a, i in ins.items():
        if i.name != "lui":
            continue
        r, val = i.rt, sx(i.uimm << 16, 32) & m
        for k in range(1, 9):
            j = ins.get(a + 4 * k)
            if j is None:
                break
            acc = j.mem_access()
            if acc and j.rs == r:
                ea = (val + j.imm) & m
                if ok(ea):
                    out.add((ea, acc[0], acc[1]))
            if j.rs == r and j.rt == r and (j.name in ("addiu", "ori", "addi") or (wide and j.name == "daddiu")):
                val = (val + j.imm) & m if j.name != "ori" else val | j.uimm
                continue
            if r in j.reads_writes()[1] or j.delayed:
                break
    return sorted(out)


def pointer_args(cfg, nargs=4):
    """Argument positions (0 to 3, or 0 to 7 on n64) the routine uses as the base of a load or store before it overwrites that register."""
    written, out = set(), set()
    for a in sorted(cfg.insns):
        i = cfg.insns[a]
        if i.mem_access() and 4 <= i.rs < 4 + nargs and i.rs not in written:
            out.add(i.rs - 4)
        written |= {r for r in i.reads_writes()[1] if 4 <= r < 4 + nargs}
    return out
