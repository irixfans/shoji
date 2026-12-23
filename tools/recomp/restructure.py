"""Tiers 1 and 2: from instruction-level to structured Rust, automatically.

Input is one routine's machine code; output is a Rust function over locals with structured control flow. The passes, each
counted so the report can say what is mechanical:

  1 decode   instructions to statements over register locals, delay slots folded into their block
  2 slots    stack-frame recovery: sp adjustments dropped, sp-relative words become locals, sub-word loads of a spilled
             word become shifts (big-endian guest layout, so the result no longer depends on any byte order)
  3 fold     copy and constant propagation, forward substitution of single-use values, expression simplification
  4 dce      liveness-based removal of dead assignments (this deletes callee-saved save/restore pairs, link register
             traffic and every dead temporary)
  5 args     parameters from live-in argument registers, call arguments from the registers defined since the last call
  6 shape    control flow structuring (Ramsey, "Beyond Relooper": labelled blocks and loops from the dominator tree)
  7 tidy     tail break/continue removal, label inlining, while/if recognition

Anything it cannot place (floating point, 64-bit data, computed jumps, partial stores into frame slots, lwl/lwr) raises
Unsup and the caller keeps the tier-0 text for that routine.
"""
import collections

import abi
import fp
import jumps
import mips
from expr import *

SAVED = {"s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "gp"}


def REG(n):
    return abi.cur().regs[n]


KEPT = (16, 17, 18, 19, 20, 21, 22, 23, 30, 31)      # the registers a routine hands back as it found them: callee-saved ones and ra
EXPLICITSP = [False]   # the frame is not recovered at all: every write of sp is an ordinary one (a piece of an epilogue, a boot stack)
MEMFRAME = [False]     # the frame is guest memory (an address of it is taken, or it is read as bytes) instead of one local per slot


# ---------------------------------------------------------------- statements
# ('set', var, expr)  ('st', width, addr, val)  ('do', expr)  ('clob', [vars])
# terminators: ('goto', id) ('br', cond, id_true, id_false) ('ret',)

def stmt_uses(s):
    if s[0] == "set":
        return expr_vars(s[2])
    if s[0] == "st":
        return expr_vars(s[2]) | expr_vars(s[3])
    if s[0] == "do":
        return expr_vars(s[1])
    return set()


def stmt_defs(s):
    if s[0] == "set":
        return {s[1]}
    if s[0] == "clob":
        return set(s[1])
    return set()


def term_uses(t):
    if t[0] == "br":
        return expr_vars(t[1])
    if t[0] == "ret":
        return expr_vars(t[1])
    return set()


def term_succ(t):
    return {"goto": lambda: [t[1]], "br": lambda: [t[2], t[3]], "ret": lambda: [], "halt": lambda: []}[t[0]]()


class Block:
    def __init__(self, bid):
        self.id, self.stmts, self.term = bid, [], None


# ---------------------------------------------------------------- decode
def decode_stmts(i, frame, slots_used):
    """Statements for one non-control instruction. frame: the stack adjustment N (positive) or None."""
    n, rs, rt, rd, sa, imm, u = i.name, i.rs, i.rt, i.rd, i.sa, i.imm, i.uimm
    a, b = V(REG(rs)), V(REG(rt))

    def dst(r, e):
        return [] if r == 0 else [("set", REG(r), e)]
    if n == "nop" or (n == "sll" and i.w == 0):
        return []
    D = lambda op, x, y: ("b", op, x, y)
    OV = overflowing
    I64 = CW(imm)
    T = {
        "addu": lambda: dst(rd, D("add", a, b)), "subu": lambda: dst(rd, D("sub", a, b)), "add": lambda: dst(rd, OV("add", a, b)),
        "sub": lambda: dst(rd, OV("sub", a, b)),
        "daddu": lambda: dst(rd, D("dadd", a, b)), "dsubu": lambda: dst(rd, D("dsub", a, b)), "dadd": lambda: dst(rd, OV("dadd", a, b)),
        "dsub": lambda: dst(rd, OV("dsub", a, b)),
        "and": lambda: dst(rd, D("and", a, b)), "or": lambda: dst(rd, D("or", a, b)), "xor": lambda: dst(rd, D("xor", a, b)),
        "nor": lambda: dst(rd, ("not", D("or", a, b))),
        "slt": lambda: dst(rd, ("cmpv", "lts", a, b)), "sltu": lambda: dst(rd, ("cmpv", "ltu", a, b)),
        "sll": lambda: dst(rd, D("shl", b, C(sa))), "srl": lambda: dst(rd, D("shr", b, C(sa))), "sra": lambda: dst(rd, D("sar", b, C(sa))),
        "sllv": lambda: dst(rd, D("shl", b, a)), "srlv": lambda: dst(rd, D("shr", b, a)), "srav": lambda: dst(rd, D("sar", b, a)),
        "dsll": lambda: dst(rd, D("dshl", b, CW(sa))), "dsrl": lambda: dst(rd, D("dshr", b, CW(sa))), "dsra": lambda: dst(rd, D("dsar", b, CW(sa))),
        "dsll32": lambda: dst(rd, D("dshl", b, CW(sa + 32))), "dsrl32": lambda: dst(rd, D("dshr", b, CW(sa + 32))),
        "dsra32": lambda: dst(rd, D("dsar", b, CW(sa + 32))),
        "dsllv": lambda: dst(rd, D("dshl", b, a)), "dsrlv": lambda: dst(rd, D("dshr", b, a)), "dsrav": lambda: dst(rd, D("dsar", b, a)),
        "addiu": lambda: dst(rt, D("add", a, C(imm))), "addi": lambda: dst(rt, (D if rt == 29 else OV)("add", a, C(imm))),
        "daddiu": lambda: dst(rt, D("dadd", a, I64)), "daddi": lambda: dst(rt, (D if rt == 29 else OV)("dadd", a, I64)),
        "slti": lambda: dst(rt, ("cmpv", "lts", a, I64)), "sltiu": lambda: dst(rt, ("cmpv", "ltu", a, I64)),
        "andi": lambda: dst(rt, D("and", a, C(u))), "ori": lambda: dst(rt, D("or", a, C(u))), "xori": lambda: dst(rt, D("xor", a, C(u))),
        "lui": lambda: dst(rt, C(u << 16)),
        "mult": lambda: [("set", "lo", D("mul", a, b)), ("set", "hi", D("mulhs", a, b))],
        "multu": lambda: [("set", "lo", D("mul", a, b)), ("set", "hi", D("mulhu", a, b))],
        "div": lambda: [("set", "lo", D("divs", a, b)), ("set", "hi", D("rems", a, b))],
        "divu": lambda: [("set", "lo", D("divu", a, b)), ("set", "hi", D("remu", a, b))],
        "dmult": lambda: [("set", "lo", D("dmul", a, b)), ("set", "hi", D("dmulhs", a, b))],
        "dmultu": lambda: [("set", "lo", D("dmul", a, b)), ("set", "hi", D("dmulhu", a, b))],
        "ddiv": lambda: [("set", "lo", D("ddivs", a, b)), ("set", "hi", D("drems", a, b))],
        "ddivu": lambda: [("set", "lo", D("ddivu", a, b)), ("set", "hi", D("dremu", a, b))],
        "mfhi": lambda: dst(rd, V("hi")), "mflo": lambda: dst(rd, V("lo")),
        "mthi": lambda: [("set", "hi", a)], "mtlo": lambda: [("set", "lo", a)],
        "movz": lambda: dst(rd, ("sel", ("cmp", "eq", b, C(0)), a, V(REG(rd)))), "movn": lambda: dst(rd, ("sel", ("cmp", "ne", b, C(0)), a, V(REG(rd)))),
        "pref": lambda: [],
        "ll": lambda: dst(rt, ("ac", "ll32", [padd(a, imm)], 32)), "lld": lambda: dst(rt, ("ac", "ll64", [padd(a, imm)], 64)),
        "sc": lambda: dst(rt, ("ac", "sc32", [padd(a, imm), b], 32)), "scd": lambda: dst(rt, ("ac", "sc64", [padd(a, imm), b], 64)),
        "tge": lambda: trap(i, a, b), "tgeu": lambda: trap(i, a, b), "tlt": lambda: trap(i, a, b), "tltu": lambda: trap(i, a, b),
        "teq": lambda: trap(i, a, b), "tne": lambda: trap(i, a, b),
    }
    if i.kind == "fp":
        return fp.stmts(i, a, b, dst, padd, MEMFRAME[0], Unsup)
    if i.kind == "cp0" or n in ("tlbr", "tlbwi", "tlbwr", "tlbp"):
        return cp0_stmts(i, a, b, dst)
    if n in T:
        return T[n]()
    if n in mips.LOAD or n in mips.STORE:
        if n in UNALIGNED:
            if rs == 29 and not MEMFRAME[0]:
                raise Unsup(n)
            if n in mips.STORE:
                return [("do", ("ac", n, [padd(a, imm), b], False))]
            return dst(rt, ("ac", n, [padd(a, imm), b], 64 if n[1] == "d" else 32))
        w = {"lb": 1, "lbu": 1, "sb": 1, "lh": 2, "lhu": 2, "sh": 2, "lw": 4, "lwu": 4, "sw": 4, "ld": 8, "sd": 8}[n]
        if rs == 29 and not MEMFRAME[0]:
            return frame_access(i, n, w, b, dst, slots_used)
        addr = padd(a, imm)
        if n in mips.STORE:
            return [("st", w, addr, b)]
        signed = n in ("lb", "lh")
        e = ("ld", w, signed, addr)
        if n == "lwu":
            e = ("zx", e)
        return dst(rt, e) if rt else [("do", e)]
    raise Unsup(n)


def overflowing(op, x, y):
    """add, sub, dadd and dsub trap on signed overflow: a call that does, except where one operand is the zero register and it cannot."""
    if y == ("c", 0) or x == ("c", 0) and op in ("add", "dadd"):
        return ("b", op, x, y)
    return ("ac", op + "_ov", [x, y], 64 if op[0] == "d" else 32)


def trap(i, a, b):
    """A conditional trap: the comparison is made in Rust and the trap itself is the real instruction, so it raises as on SGI's core."""
    return [("do", ("ac", "trap::<%d, %d>" % (TRAPS.index(i.name), (i.w >> 6) & 0x3FF), [a, b], False))]


TRAPS = ["teq", "tne", "tge", "tgeu", "tlt", "tltu"]
UNALIGNED = ("lwl", "lwr", "swl", "swr", "ldl", "ldr", "sdl", "sdr")


def saves_register(i, w, frame):
    """A word or doubleword move of a callee-saved register or ra within the frame: the prologue and epilogue, not data."""
    return w in (4, 8) and not i.imm & (w - 1) and i.imm < frame and i.rt in (16, 17, 18, 19, 20, 21, 22, 23, 28, 30, 31)


def frame_access(i, n, w, b, dst, slots_used):
    """A load or store through sp: the frame is locals. A word (or doubleword) slot is one local; a byte or half of a word is a shift."""
    off, rt = i.imm, i.rt
    if n in mips.STORE:
        if w not in (4, 8) or off & (w - 1):
            raise Unsup("partial store into a frame slot")
        slots_used[off] = slots_used.get(off, 0) + 1
        return [("set", "slot%s_%x" % ("8" if w == 8 else "", off), b)]
    # a load: a slot, or a byte/half of a word slot (the guest's frame is big endian, so the result is independent of the CPU's order)
    if w == 8:
        if off & 7:
            raise Unsup("unaligned slot load")
        slots_used.setdefault(off, 0)
        return dst(rt, V("slot8_%x" % off))
    base, k = off & ~3, off & 3
    if w == 4 and k:
        raise Unsup("unaligned slot load")
    v = V("slot_%x" % base)
    if w == 4:
        e = v
    else:
        shift = (4 - w - k) * 8
        if shift < 0:
            raise Unsup("slot load past the word")
        e = ("b", "and", ("b", "shr", v, C(shift)), C((1 << (8 * w)) - 1))
        if n in ("lb", "lh"):
            raise Unsup("signed sub-word slot load")
    slots_used.setdefault(base, 0)
    return dst(rt, ("zx", e) if n == "lwu" else e)


def padd(base, imm):
    """base + imm as an address: 64-bit arithmetic in a 64-bit image, 32-bit in an o32 one."""
    return ("b", "dadd", base, CW(imm)) if abi.cur().word == 64 else ("b", "add", base, C(imm))


def cp0_stmts(i, a, b, dst):
    """Privileged and system instructions stay as small calls into rt.rs (asm! there), in order, never dropped."""
    n = i.name
    sel = i.w & 7
    if n == "mfc0":
        e = ("ac", "cp0_read::<%d, %d>" % (i.rd, sel), [], 32)
        return dst(i.rt, e) if i.rt else [("do", e)]
    if n == "mtc0":
        return [("do", ("ac", "cp0_write::<%d, %d>" % (i.rd, sel), [b], False))]
    if n == "dmfc0":
        e = ("ac", "dcp0_read::<%d, %d>" % (i.rd, sel), [], 64)
        return dst(i.rt, e) if i.rt else [("do", e)]
    if n == "dmtc0":
        return [("do", ("ac", "dcp0_write::<%d, %d>" % (i.rd, sel), [b], False))]
    if n == "cache":
        return [("do", ("ac", "cache::<%d>" % i.rt, [padd(a, i.imm)], False))]
    if n in ("sync", "tlbr", "tlbwi", "tlbwr", "tlbp", "syscall"):
        return [("do", ("ac", n + "", [], False))]
    if n == "break":
        return [("do", ("ac", "brk::<%d, %d>" % ((i.w >> 16) & 0x3FF, (i.w >> 6) & 0x3FF), [], False))]
    raise Unsup(n)


def checked(stmts):
    for st in stmts:
        if not EXPLICITSP[0] and ("sp" in stmt_defs(st) or not MEMFRAME[0] and "sp" in stmt_uses(st)):
            raise Unsup("sp used as a value")
    return stmts


CALLED = set()        # addresses that a jal somewhere in the image calls: the routines that follow a calling convention
EXTENT = 4096         # most instructions a routine may borrow from the code after it (shared tails, delay slots)


def discover(fetch, start, size_, starts):
    """The routine's code: everything reachable from start. A branch into the middle of a neighbour (a shared tail) and a delay slot
    chips put in the next routine are part of it; a branch or fall-through to another routine's first instruction is a tail call
    when a jal elsewhere calls it, and a piece of this routine (the map split it) otherwise. Returns (instructions by address, tail
    targets, borrowed count, switch tables by the address of their jr, jumps to a constant address by the address of their jr)."""
    end = start + size_
    ins, tails, todo, tables, consts = {}, set(), [start], {}, {}

    def go(t):
        if t != start and t in starts and t in CALLED:
            tails.add(t)
        else:
            todo.append(t)
    while todo:
        a = todo.pop()
        while a not in ins:
            if a != start and a in starts and a in CALLED:
                tails.add(a)
                break
            try:
                i = ins[a] = mips.Insn(a, fetch(a))
            except KeyError:
                raise Unsup("runs off the image")
            if len(ins) > size_ // 4 + EXTENT:
                raise Unsup("control flow leaves the routine")
            n = i.name
            if i.kind == "branch" or n == "j":
                ins.setdefault(a + 4, mips.Insn(a + 4, fetch(a + 4)))
                go(i.btarget() if i.kind == "branch" else i.target())
                if n == "j" or (n in ("beq", "beql") and i.rs == i.rt and i.rs == 0):
                    break
                a += 8
            elif n in ("jr", "jalr") or n == "jal":
                ins.setdefault(a + 4, mips.Insn(a + 4, fetch(a + 4)))
                if n == "jr":
                    if i.rs != 31 and (r := jumps.resolve(fetch, a, start)):
                        if r[0] == "table":
                            tables[a] = r[1:]
                        else:
                            consts[a] = r[1]      # None for a jump through a code pointer
                        for t in r[2] if r[0] == "table" else [r[1]] if r[1] else []:
                            go(t)
                    break
                a += 8
            elif n == "eret":
                break
            else:
                a += 4
    borrowed = sum(not start <= a < end for a in ins)
    return ins, tails, borrowed, tables, consts


def is_move(i, dst=None, src=None):
    return (i.name in ("addu", "daddu", "or") and i.rt == 0 and (dst is None or i.rd == dst) and (src is None or i.rs == src)
            and i.rd != 0)


def pc_capture(ins, i):
    """True for `bal .+8` that only reads the program counter: ra was copied to a register before it and is put back from that
    register before the next branch, so the link value is not a return address."""
    if i.name != "bgezal" or i.rs != 0 or i.btarget() != i.addr + 8:
        return False
    keep = next((j.rd for j in (ins.get(i.addr - 4 * k) for k in range(1, 6)) if j and is_move(j, None, 31)), None)
    if keep is None:
        return False
    a = i.addr + 4
    for _ in range(12):
        j = ins.get(a)
        if j is None or j.kind in ("branch", "jump") and not is_move(j):
            return False
        if is_move(j, 31, keep):
            return True
        if j.kind != "alu" or keep in insn_rw(j)[1]:
            return False
        a += 4
    return False


def build_cfg(fetch, start, size_, void=False, sizes=None):
    starts = set(sizes or ())
    ins, tails, _, tables, consts = discover(fetch, start, size_, starts)
    loose = [a for a, i in ins.items() if i.name == "jr" and i.rs != 31 and a not in tables and (a not in consts or consts[a] is None)]
    # `move t9, ra` at the top and `jr t9` at the end: the jr is a return
    returns = jumps.returns_through_copy(fetch, ins, start, {**{a: t[1] for a, t in tables.items()}, **{a: [t] for a, t in consts.items()}},
                                         sizes or {}, {}) if loose else set()
    for i in ins.values():
        if i.name == "jr" and i.rs != 31 and i.addr not in tables and i.addr not in consts and i.addr not in returns:
            raise Unsup("computed jump")
        if i.name == "jalr" and i.rd != 31:
            raise Unsup("jalr with a link register other than ra")
        if i.kind == "bad":
            raise Unsup(i.name)
        if i.name in LINKB and not pc_capture(ins, i):
            raise Unsup("branch and link")
        if i.name == "cop1" and i.rs == 2 and i.rd == 31 and any(
                (j := ins.get(i.addr + 4 * k)) and j.name == "andi" and j.rs == i.rt and j.imm & 0x3F07C for k in range(1, 8)):
            raise Unsup("tests the floating-point status flags")      # the build's flags come from its own instructions, not SGI's
    leaders = {start}
    for a, i in ins.items():
        if i.kind == "branch" or i.name == "j":
            t = i.btarget() if i.kind == "branch" else i.target()
            leaders |= {t, a + 8}
    for a, t in consts.items():
        leaders |= {t, a + 8} if t else {a + 8}
    for _, targets, _ in tables.values():
        leaders |= set(targets)
    # the index is read where the table's shift reads it: the load that follows may reuse its register
    snap = {sll: ("sw%x" % sll, reg) for reg, _, sll in tables.values()}
    # frame size from the prologue: the routine's own first adjustment of sp
    frame = 0
    for a in sorted(ins, key=lambda x: (EXPLICITSP[0] or not start <= x < start + size_, x)):
        if not EXPLICITSP[0] and ins[a].name in ("addiu", "daddiu") and ins[a].rt == 29 and ins[a].rs == 29 and ins[a].imm < 0:
            frame = -ins[a].imm
            break
    ra_saved = {i.imm for i in ins.values() if i.name in ("sw", "sd") and i.rt == 31 and i.rs == 29}
    if EXPLICITSP[0] and any(i.name in ("lw", "ld") and i.rt == 31 and i.rs == 29 and i.imm not in ra_saved for i in ins.values()):
        raise Unsup("returns through a return address read from a frame it did not set up")
    slots_used = {}
    blocks = {}
    nsyn = [0]

    def get(bid):
        if bid not in blocks:
            blocks[bid] = Block(bid)
        return blocks[bid]

    def handoff(t, ra=None):
        """Stores that leave the callee's inputs (registers it reads that are not arguments) in the register file, and what puts the
        callee-saved ones back afterwards: the register file holds this routine's own inputs, which its caller finds intact. ra only
        for a call."""
        pre, post = [], []
        for n in sorted(callee_inputs(fetch, sizes, t)):
            if n == 31 and ra is None:
                continue
            v = (CW(ra) if abi.cur().word == 64 else C(ra)) if n == 31 else V(REG(n))
            pre.append(("do", ("ac", "rfset::<%d>" % n, [v], False)))
            if n in KEPT:
                post.append(("do", ("ac", "rfset::<%d>" % n, [V("sv%d" % n)], False)))
        return pre, post
    def resolve(t):
        """The block to go to for target t: a tail call (the other routine called with this one's arguments, its result returned) or t."""
        if t not in tails:
            return t
        bid = "T%x" % t
        if bid not in blocks:
            tb = get(bid)
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            pre, post = handoff(t)
            tb.stmts = pre + [("set", "v0", ("call", t, nargs)), ("set", "v1", ("rv1",)), ("clob", [r for r in abi.cur().clobber if r != "v1"])] + post
            tb.term = ("ret", C(0) if void else V("v0"))
        return bid
    def switch(b, idx, targets):
        """A multiway jump on idx as a tree of two-way branches (the structurer only knows those); targets repeat freely."""
        def tree(lo, hi, bid):
            if hi - lo == 1:
                return ("goto", resolve(targets[lo]))
            mid = (lo + hi) // 2
            kids = []
            for lo2, hi2 in ((lo, mid), (mid, hi)):
                if hi2 - lo2 == 1:
                    kids.append(resolve(targets[lo2]))
                else:
                    sid = "S%x_%d_%d" % (a, lo2, hi2)
                    get(sid).term = tree(lo2, hi2, sid)
                    kids.append(sid)
            return ("br", ("cmp", "ltu", idx, C(mid)), kids[0], kids[1])
        todo.extend(t for t in targets if t not in tails)
        return tree(0, len(targets), b.id)
    todo, seen = [start], set()
    while todo:
        L = todo.pop()
        if L in seen:
            continue
        seen.add(L)
        b = get(L)
        a = L
        while True:
            if a in tails or a not in ins:
                if a in tails:
                    b.term = ("goto", resolve(a))
                    break
                raise Unsup("falls off the routine")
            i = ins[a]
            if i.name in ("addiu", "daddiu") and i.rt == 29 and i.rs == 29 and not EXPLICITSP[0]:
                if abs(i.imm) != frame:
                    raise Unsup("sp adjusted by %d" % i.imm)
                a += 4
            elif i.kind == "branch" or i.kind == "jump":
                break
            elif i.name == "eret":
                b.term = ("halt", "eret")
                break
            else:
                if a in snap:
                    b.stmts.append(("set", snap[a][0], V(REG(snap[a][1]))))
                b.stmts += checked(decode_stmts(i, frame, slots_used))
                a += 4
                if a in leaders:
                    b.term = ("goto", a)
                    todo.append(a)
                    break
        if b.term:
            continue
        i = ins[a]
        d = ins[a + 4]
        if d.kind in ("branch", "jump"):
            raise Unsup("branch in a delay slot")

        def delay():
            if d.name in ("addiu", "daddiu") and d.rt == 29 and d.rs == 29 and not EXPLICITSP[0]:
                return []
            if d.kind not in ("alu", "load", "store", "cp0", "fp") and d.name not in TRAPS or d.name == "eret":
                raise Unsup("delay slot " + d.name)
            pre = [("set", snap[d.addr][0], V(REG(snap[d.addr][1])))] if d.addr in snap else []
            return pre + checked(decode_stmts(d, frame, slots_used))
        n = i.name
        if n == "jr" and a in tables:
            b.stmts += delay()
            _, targets, sll = tables[a]
            b.term = switch(b, V(snap[sll][0]), targets)
        elif n == "jr" and a in consts and consts[a] is None and a not in returns:
            # a jump to a code pointer from outside: a tail call, the routine's caller gets what the target returns
            ds = delay()
            tgt = V(REG(i.rs))
            if set().union(*[stmt_defs(s) for s in ds]) & {REG(i.rs)}:
                nsyn[0] += 1
                tgt = V("jt%d" % nsyn[0])
                b.stmts.append(("set", tgt[1], V(REG(i.rs))))
            b.stmts += ds
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            b.stmts += [("set", "v0", ("call", tgt, nargs)), ("set", "v1", ("rv1",)), ("clob", [r for r in abi.cur().clobber if r != "v1"])]
            b.term = ("ret", C(0) if void else V("v0"))
        elif n == "jr" and a in consts and a not in returns:
            b.stmts += delay()
            b.term = ("goto", resolve(consts[a]))
            todo.append(consts[a])
        elif n == "jr":
            b.stmts += delay()
            b.term = ("ret", C(0) if void else V("v0"))
        elif n == "jal":
            b.stmts += delay()
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            pre, post = handoff(i.target(), a + 8)
            b.stmts += pre
            b.stmts.append(("set", "v0", ("call", i.target(), nargs)))
            b.stmts.append(("set", "v1", ("rv1",)))
            b.stmts.append(("clob", callee_clobbers(fetch, sizes, i.target())))
            b.stmts += post
            todo.append(a + 8)
            b.term = ("goto", a + 8)
        elif n == "jalr":
            # the target is read before the delay slot runs; the call's arguments, after it
            ds = delay()
            tgt = V(REG(i.rs))
            if set().union(*[stmt_defs(s) for s in ds]) & {REG(i.rs)}:
                nsyn[0] += 1
                tgt = V("jt%d" % nsyn[0])
                b.stmts.append(("set", tgt[1], V(REG(i.rs))))
            b.stmts += ds
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            b.stmts.append(("set", "v0", ("call", tgt, nargs)))
            b.stmts.append(("set", "v1", ("rv1",)))
            b.stmts.append(("clob", [r for r in abi.cur().clobber if r != "v1"]))
            todo.append(a + 8)
            b.term = ("goto", a + 8)
        elif n == "j":
            b.stmts += delay()
            b.term = ("goto", resolve(i.target()))
            todo.append(i.target())
        else:
            t, f = i.btarget(), a + 8
            base = {"beql": "beq", "bnel": "bne", "blezl": "blez", "bgtzl": "bgtz", "bltzl": "bltz", "bgezl": "bgez", "bc1fl": "bc1f", "bc1tl": "bc1t"}.get(n, n)
            cond = {"beq": ("cmp", "eq", V(REG(i.rs)), V(REG(i.rt))), "bne": ("cmp", "ne", V(REG(i.rs)), V(REG(i.rt))),
                    "blez": ("cmp", "les", V(REG(i.rs)), C(0)), "bgtz": ("cmp", "gts", V(REG(i.rs)), C(0)),
                    "bltz": ("cmp", "lts", V(REG(i.rs)), C(0)), "bgez": ("cmp", "ges", V(REG(i.rs)), C(0)), "bgezal": ("cmp", "ges", V(REG(i.rs)), C(0)),
                    "bc1f": ("cmp", "eq", ("ac", "fcc", [], 32), C(0)), "bc1t": ("cmp", "ne", ("ac", "fcc", [], 32), C(0))}[base]
            if n == "bgezal":
                b.stmts.append(("set", REG(31), C(a + 8)))    # a `bal .+8` that pc_capture accepted
            ds = delay()
            c0 = simp(cond)
            known = ("eq" if c0 == ("cmp", "eq", C(0), C(0)) else "ne" if c0 == ("cmp", "ne", C(0), C(0)) else None) if c0[2][0] == "c" and c0[3][0] == "c" else None
            todo += [t] if known == "eq" else [f] if known == "ne" else [t, f]       # `b label` is beq zero, zero: no way to fall through
            if n in mips.LIKELY:
                if ds:
                    nsyn[0] += 1
                    sid = "d%d" % nsyn[0]
                    sb = get(sid)
                    sb.stmts, sb.term = ds, ("goto", resolve(t))
                    b.term = ("br", cond, sid, f)
                else:
                    b.term = ("br", cond, resolve(t), f)
            else:
                # the delay slot runs before the test takes effect: freeze the condition if the slot rewrites its inputs
                dd = set().union(*[stmt_defs(s) for s in ds]) if ds else set()
                if dd & expr_vars(cond) or cond[2][0] == "ac" and any(t[0] == "do" and t[1][1].startswith("fp_cmp") for t in ds):
                    tmp = "c%d" % (nsyn[0] + 1)
                    nsyn[0] += 1
                    b.stmts.append(("set", tmp, ("cmpv", cond[1], cond[2], cond[3])))
                    b.stmts += ds
                    cond = ("cmp", "ne", V(tmp), C(0))
                else:
                    b.stmts += ds
                b.term = ("br", cond, resolve(t), f)
            c = simp(b.term[1])
            if b.term[0] == "br" and c[2][0] == "c" and c[3][0] == "c":
                b.term = ("goto", b.term[2] if c == ("cmp", "eq", C(0), C(0)) else b.term[3])
    if MEMFRAME[0]:
        frame_in_memory(blocks, start, frame)
    write_back(blocks, ins)
    return blocks, frame, slots_used


def frame_in_memory(blocks, entry, frame):
    """sp is the frame's base, computed on entry from the register file; every call sees it as sp, and a return puts the caller's back."""
    word = abi.cur().word
    for b in blocks.values():
        out = []
        for st in b.stmts:
            if st[0] == "set" and st[2][0] == "call":
                out.append(("do", ("ac", "sp_set", [V("sp")], False)))
            out.append(st)
        b.stmts = out
        if b.term[0] == "ret":
            b.stmts.append(("do", ("ac", "sp_set", [padd(V("sp"), frame)], False)))
    blocks[entry].stmts.insert(0, ("set", "sp", ("ac", "sp_get", [C(frame)], word)))


def write_back(blocks, ins):
    """A return leaves in the register file what the caller may read: v1 (the second word of a 64-bit result) and a callee-saved register
    the routine changed without saving it, as the guest's own code does. In a memory frame a restore is a load that may read something else."""
    saved = {i.rt for i in ins.values() if i.name in ("sw", "sd") and i.rs == 29}
    regs = {s[1] for b in blocks.values() for s in b.stmts if s[0] == "set" and s[2] != ("rv1",)}
    out = [n for n in (3, 16, 17, 18, 19, 20, 21, 22, 23, 28, 30) if REG(n) in regs and (n == 3 or n not in saved or MEMFRAME[0])]
    for b in blocks.values():
        if b.term[0] == "ret":
            b.stmts += [("do", ("ac", "rfset::<%d>" % n, [V(REG(n))], "out")) for n in out]


LINKB = {"bltzal", "bgezal", "bltzall", "bgezall"}


# ---------------------------------------------------------------- dataflow
def cfg_succ(blocks):
    return {b.id: term_succ(b.term) for b in blocks.values()}


def liveness(blocks, entry):
    succ = cfg_succ(blocks)
    live_in = {b: set() for b in blocks}
    live_out = {b: set() for b in blocks}
    changed = True
    while changed:
        changed = False
        for bid, b in blocks.items():
            out = set()
            for s in succ[bid]:
                out |= live_in[s]
            live = set(out) | term_uses(b.term)
            for s in reversed(b.stmts):
                live -= stmt_defs(s)
                live |= stmt_uses(s)
            if out != live_out[bid] or live != live_in[bid]:
                live_out[bid], live_in[bid] = out, live
                changed = True
    return live_in, live_out


def dce(blocks, entry, stats):
    live_in, live_out = liveness(blocks, entry)
    did = False
    for bid, b in blocks.items():
        live = set(live_out[bid]) | term_uses(b.term)
        new = []
        for s in reversed(b.stmts):
            if s[0] == "set" and s[1] not in live:
                if s[2][0] in ("rv1", "rf"):
                    stats["dce_removed"] += 1
                    did = True
                    continue
                if effectful(s[2]):
                    s = ("do", s[2])
                    stats["dce_to_do"] += 1
                else:
                    stats["dce_removed"] += 1
                    did = True
                    continue
            if s[0] == "clob" and not (set(s[1]) & live):
                stats["dce_removed"] += 1
                did = True
                continue
            live -= stmt_defs(s)
            live |= stmt_uses(s)
            new.append(s)
        new.reverse()
        if len(new) != len(b.stmts):
            did = True
        b.stmts = new
    return did


def subst_stmt(t, x, e):
    if t[0] == "set":
        return ("set", t[1], simp(subst(t[2], x, e)))
    if t[0] == "st":
        return ("st", t[1], simp(subst(t[2], x, e)), simp(subst(t[3], x, e)))
    if t[0] == "do":
        return ("do", simp(subst(t[1], x, e)))
    raise Unsup("subst into " + t[0])


def eff_args(e):
    """Effects that run before e's own operation: an asm call's own effect comes after its arguments, so it is not counted."""
    return sum(effectful(a) for a in e[2]) if e[0] == "ac" else effectful(e)


def n_effects(t):
    if t[0] == "set":
        return eff_args(t[2])
    if t[0] == "do":
        return eff_args(t[1])
    if t[0] == "st":
        return effectful(t[2]) + effectful(t[3])
    return 0


def forward(blocks, entry, stats):
    """Forward substitution inside one block: constants and copies everywhere they are valid, a pure single-use value
    into its use, an effectful value (load, call) only into the very next statement."""
    _, live_out = liveness(blocks, entry)
    did = False
    for bid, b in blocks.items():
        progress = True
        while progress:
            progress = False
            seq = list(b.stmts) + [("T",)]
            for i, s in enumerate(seq[:-1]):
                if s[0] != "set":
                    continue
                x, e = s[1], simp(s[2])
                if e == ("v", x):
                    seq[i] = None
                    b.stmts = [t for t in seq[:-1] if t is not None]
                    progress = did = True
                    break
                evars = expr_vars(e)
                uses, redef = [], False
                for j in range(i + 1, len(seq)):
                    t = seq[j]
                    if x in (term_uses(b.term) if t[0] == "T" else stmt_uses(t)):
                        uses.append(j)
                    if t[0] != "T" and x in stmt_defs(t):
                        redef = True
                        break
                if not uses:
                    continue
                if any((stmt_defs(seq[k]) if seq[k][0] != "T" else set()) & evars for j in uses for k in range(i + 1, j)):
                    continue
                live_after = (not redef) and x in live_out[bid]
                atomic = e[0] in ("c", "v")
                if effectful(e):
                    if live_after or len(uses) != 1 or uses[0] != i + 1:
                        continue
                    if repr(b.term if seq[i + 1][0] == "T" else seq[i + 1]).count("('v', %r)" % x) != 1:
                        continue        # a load or call used twice in one statement would run twice
                    t = seq[i + 1]
                    if t[0] != "T" and n_effects(t):
                        continue
                    if t[0] == "T" and b.term[0] in ("br", "ret") and effectful(b.term[1]):
                        continue
                elif not atomic and (len(uses) != 1 or live_after):
                    continue
                for j in uses:
                    if seq[j][0] == "T":
                        b.term = (b.term[0], simp(subst(b.term[1], x, e))) + tuple(b.term[2:])
                    else:
                        seq[j] = subst_stmt(seq[j], x, e)
                stats["fold"] += len(uses)
                if not live_after:
                    seq[i] = None
                b.stmts = [t for t in seq[:-1] if t is not None]
                progress = did = True
                break
        b.stmts = [("set", t[1], simp(t[2])) if t[0] == "set" else ("st", t[1], simp(t[2]), simp(t[3])) if t[0] == "st" else
                   ("do", simp(t[1])) if t[0] == "do" else t for t in b.stmts]
        if b.term[0] == "br":
            b.term = ("br", simp(b.term[1]), b.term[2], b.term[3])
        elif b.term[0] == "ret":
            b.term = ("ret", simp(b.term[1]))
    return did


ARITY = {}
CLOBBERS = {}
WRITES = {}
INPUTS = {}
STACKARGS = {}


def insn_rw(i):
    """(registers read, registers written) of one instruction, by encoding class; enough for argument liveness."""
    n, rs, rt, rd = i.name, i.rs, i.rt, i.rd
    if n.startswith("bc1"):
        return set(), set()
    if n == "cop1":
        return ({rt}, set()) if rs in (4, 5) else (set(), {rt}) if rs in (0, 1) else (set(), set())
    if n in ("ldc1", "sdc1", "lwc1", "swc1"):
        return {rs}, set()
    if n in ("sll", "srl", "sra", "dsll", "dsrl", "dsra", "dsll32", "dsrl32", "dsra32"):
        return {rt}, {rd}
    if n in ("jr", "mthi", "mtlo"):
        return {rs}, set()
    if n == "jalr":
        return {rs}, {rd}
    if n in ("mfhi", "mflo"):
        return set(), {rd}
    if n in ("mult", "multu", "div", "divu", "dmult", "dmultu", "ddiv", "ddivu", "tge", "tgeu", "tlt", "tltu", "teq", "tne"):
        return {rs, rt}, set()
    if n in ("movz", "movn"):
        return {rs, rt, rd}, set()
    if i.op == 0:
        return {rs, rt}, {rd}
    if n in mips.BRANCH:
        return ({rs, rt} if n in ("beq", "bne", "beql", "bnel") else {rs}), (set() if n not in mips.LINK else {31})
    if n in ("j", "jal"):
        return set(), set()
    if n == "lui":
        return set(), {rt}
    if n in mips.LOAD:
        return ({rs, rt} if n in UNALIGNED else {rs}), {rt}
    if n in mips.STORE or n in ("swc1", "sdc1", "cache", "pref", "sc", "scd"):
        return {rs, rt}, set()
    if n == "mfc0" or n == "dmfc0":
        return set(), {rt}
    if n in ("mtc0", "dmtc0"):
        return {rt}, set()
    if i.kind == "alu":
        return {rs}, {rt}
    return {rs}, set()


def raw_live(fetch, start, size_, inputs_of=None):
    """Registers a routine reads before writing them, over its instructions with no lifting. inputs_of(target) gives what a routine it
    calls (or tail-calls) reads in turn. A prologue's save of a callee-saved register is not a read."""
    end = start + size_
    ins = {a: mips.Insn(a, fetch(a)) for a in range(start, end, 4)}
    frame = next((-i.imm for i in ins.values() if i.name in ("addiu", "daddiu") and i.rt == 29 and i.rs == 29 and i.imm < 0), 0)
    use, kill, nxt = {}, {}, {}
    for a, i in ins.items():
        u, d = insn_rw(i)
        if i.name in ("sw", "sd") and i.rs == 29 and saves_register(i, 4 if i.name == "sw" else 8, frame):
            u = {29}
        elif i.name == "jr" and i.rs == 31:
            u = set()      # a return reads ra, but the routine's caller has it
        first = d      # the delay slot runs after the jump reads and writes its own registers, but before a callee does
        if i.name in ("jal", "jalr"):
            d = d | {2, 3, 4, 5, 6, 7} | set(range(8, 16)) | {24, 25, 31}
            if inputs_of and i.name == "jal":
                u = u | inputs_of(i.target())
        elif i.name == "j" and inputs_of and not start <= i.target() < end:
            u = u | inputs_of(i.target())
        use[a], kill[a] = u, d
        s = []
        if i.kind in ("branch", "jump"):
            u2, d2 = insn_rw(ins[a + 4]) if a + 4 in ins else (set(), set())
            use[a] = u | (u2 - (first | ({31} if i.name == "jal" else set())))
            kill[a] = d | d2
            if i.name in ("j",):
                s = [i.target()]
            elif i.name == "jr":
                s = []
            elif i.name in ("jal", "jalr"):
                s = [a + 8]
            else:
                s = [i.btarget(), a + 8]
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
    return live[start]


def raw_arity(fetch, start, size_):
    """Argument registers (a0..a3) a routine reads before writing them: used for callees."""
    return max([r - 3 for r in raw_live(fetch, start, size_) if 4 <= r < 4 + abi.cur().nargs] + [0])


def callee_inputs(fetch, sizes, addr):
    """Registers other than the arguments, sp and gp that a routine reads before writing them: its caller leaves them in the register file."""
    if sizes is None or addr not in sizes:
        return frozenset()
    if addr not in INPUTS:
        INPUTS[addr] = frozenset()        # a routine that calls itself finds none yet
        live = raw_live(fetch, addr, sizes[addr], lambda t: callee_inputs(fetch, sizes, t))
        INPUTS[addr] = frozenset(r for r in live if r not in (0, 2, 28, 29) and not 4 <= r < 4 + abi.cur().nargs)
    return INPUTS[addr]


def callee_clobbers(fetch, sizes, addr):
    """Names of the caller-saved registers the routine at addr may change, through its callees too (all of them when that is unknown)."""
    if sizes is None or addr not in sizes:
        return abi.cur().clobber
    if addr not in CLOBBERS:
        w = jumps.callee_writes(fetch, addr, sizes, WRITES)
        CLOBBERS[addr] = [r for r in abi.cur().clobber if r in ("hi", "lo") or abi.cur().regs.index(r) in w]
    return CLOBBERS[addr]


def callee_arity(fetch, sizes, addr):
    if sizes is None or addr not in sizes:
        return None
    if addr not in ARITY:
        ARITY[addr] = raw_arity(fetch, addr, sizes[addr])
    return ARITY[addr]


def calls_args(blocks, entry, arity, stats, fetch=None, sizes=None):
    """Trim each call's arguments to the registers defined since entry or the previous call (plus the routine's own incoming ones).
    A callee whose arity is known also gets an argument register nobody wrote on the way from entry: that is one of this routine's
    own arguments passed straight on, which then counts as a parameter."""
    preds = collections.defaultdict(list)
    for b in blocks.values():
        for s in term_succ(b.term):
            preds[s].append(b.id)
    everything = {"a%d" % k for k in range(abi.cur().nargs)}

    def flow(init, meet=set.intersection):
        din = {b: None for b in blocks}
        din[entry] = set(init)
        dout = {}
        for _ in range(len(blocks) + 2):
            before = dict(dout)
            for bid, b in blocks.items():
                if bid != entry:
                    ins_ = [dout[p] for p in preds[bid] if p in dout]
                    din[bid] = meet(*ins_) if ins_ else set()
                cur = set(din[bid] or set())
                for s in b.stmts:
                    if s[0] == "set" and s[2][0] == "call":
                        cur -= set(abi.cur().clobber)
                        cur |= {"v0", "v1"}
                        continue
                    cur |= stmt_defs(s) if s[0] == "set" else set()
                    if s[0] == "clob":
                        cur -= set(s[1])
                dout[bid] = cur
            if dout == before:
                break
        return din
    clobbered = {r for b in blocks.values() for t in b.stmts if t[0] == "clob" for r in t[1]}
    din = flow({"a%d" % k for k in range(arity)})
    dinx = flow(everything)
    dinm = flow(everything, set.union)
    dinn = flow({"a%d" % k for k in range(arity)}, set.union)
    carry = set()

    def after_call(cur):
        return cur | {"v0", "v1"}      # the clob that follows removes what the callee may change
    for bid, b in blocks.items():
        cur, curx, curm, curn = set(din[bid] or set()), set(dinx[bid] or set()), set(dinm[bid] or set()), set(dinn[bid] or set())
        out, unset = [], set()
        for s in b.stmts:
            if s[0] == "do" and s[1][0] == "ac" and s[1][1].startswith("rfset::"):
                n, v = int(s[1][1][8:-1]), s[1][2][0]
                if s[1][3] == "out":
                    pass
                elif v[0] == "v" and v[1] == "sv%d" % n:
                    if n in unset:
                        unset.discard(n)
                        continue      # its store was left out: nothing to put back
                elif v[0] == "v" and v[1] not in (cur if v[1] in clobbered else curm):
                    unset.add(n)
                    continue      # nothing set the register on every path, or a call may have changed it on one: the callee finds the register file's
            call = s[2] if s[0] == "set" and s[2][0] == "call" else s[1] if s[0] == "do" and s[1][0] == "call" else None
            if call is not None:
                ca = callee_arity(fetch, sizes, call[1])
                have = curx if ca is not None else cur
                n = 0
                while n < abi.cur().nargs and ("a%d" % n) in have:
                    n += 1
                args = call[2][:n]
                if ca is not None:
                    stats["callee_arity_known"] += 1
                    # an argument register a call cleared on some paths only keeps the register file's value there (carried); one
                    # cleared on every path is stale, and the callee's view of it is not compared
                    top = max([k + 1 for k in range(min(ca, abi.cur().nargs)) if ("a%d" % k) in curm] + [0])
                    args = []
                    for k in range(top):
                        r = "a%d" % k
                        if r not in curm:
                            args.append(("c", 0))
                        else:
                            args.append(call[2][k])
                            if r not in curx:
                                carry.add(r)
                    n = len(args)
                else:
                    # an unknown callee may read any argument register some path set: pass those, the rest being stale
                    top = max([k + 1 for k in range(abi.cur().nargs) if ("a%d" % k) in curn] + [0])
                    args = []
                    for k in range(top):
                        r = "a%d" % k
                        args.append(call[2][k] if r in curn else ("c", 0))
                        if r in curn and r not in cur:
                            carry.add(r)
                    n = len(args)
                stats["call_args"] += n
                stats["calls"] += 1
                call = ("call", call[1], args)
                s = ("set", s[1], call) if s[0] == "set" else ("do", call)
                cur, curx, curm, curn = after_call(cur), after_call(curx), after_call(curm), after_call(curn)
            elif s[0] == "clob":
                cur -= set(s[1])
                curx -= set(s[1])
                curm -= set(s[1])
                curn -= set(s[1])
            elif s[0] == "set":
                cur.add(s[1])
                curx.add(s[1])
                curm.add(s[1])
                curn.add(s[1])
            out.append(s)
        b.stmts = out
    if carry:
        carry_registers(blocks, carry)


def carry_registers(blocks, carry):
    """After every call a carried argument register takes the register file's value again: SGI's code reads whatever the callee left in
    it, which a lifted callee and the stubbed one in the checks leave as it was."""
    for b in blocks.values():
        out = []
        for s in b.stmts:
            out.append(s)
            if s[0] == "clob":
                out += [("set", r, ("rf", 4 + int(r[1:]))) for r in sorted(carry & set(s[1]))]
        b.stmts = out


def entry_live(blocks, entry):
    li, _ = liveness(blocks, entry)
    return li[entry]


# ---------------------------------------------------------------- structuring
def rpo_order(blocks, entry):
    seen, post = set(), []

    def dfs(x):
        seen.add(x)
        for s in term_succ(blocks[x].term):
            if s not in seen:
                dfs(s)
        post.append(x)
    dfs(entry)
    return list(reversed(post))


def dominators(blocks, entry, rpo):
    idx = {b: i for i, b in enumerate(rpo)}
    preds = collections.defaultdict(list)
    for b in blocks.values():
        if b.id in idx:
            for s in term_succ(b.term):
                preds[s].append(b.id)
    idom = {entry: entry}

    def inter(a, b):
        while a != b:
            while idx[a] > idx[b]:
                a = idom[a]
            while idx[b] > idx[a]:
                b = idom[b]
        return a
    changed = True
    while changed:
        changed = False
        for x in rpo[1:]:
            ps = [p for p in preds[x] if p in idom and p in idx]
            n = ps[0]
            for p in ps[1:]:
                n = inter(n, p)
            if idom.get(x) != n:
                idom[x] = n
                changed = True
    return idom, preds, idx


DISPATCH = [False]     # the routine under way runs as a loop over a block number


def dispatch_loop(blocks, rpo):
    """Control flow no nest of blocks and loops can express (a loop with two entries): every block is one arm of a `loop` over a block
    number, and each jump sets the number and goes round again."""
    num = {x: k for k, x in enumerate(rpo)}
    DISPATCH[0] = True

    def go(t):
        return [("set", "pc", C(num[t])), ("continue", "lpc")]
    arms = []
    for x in rpo:
        b, t = blocks[x], blocks[x].term
        out = list(b.stmts)
        if t[0] == "ret":
            out.append(("return", t[1]))
        elif t[0] == "halt":
            out.append(("halt", t[1]))
        elif t[0] == "goto":
            out += go(t[1])
        else:
            out.append(("if", t[1], go(t[2]), go(t[3])))
        arms.append(out)
    def tree(lo, hi):
        if hi - lo == 1:
            return arms[lo]
        mid = (lo + hi) // 2
        return [("if", ("cmp", "ltu", V("pc"), C(mid)), tree(lo, mid), tree(mid, hi))]
    body = tree(0, len(arms))
    return [("set", "pc", C(0)), ("loop", "lpc", body)]


def structure(blocks, entry, stats):
    DISPATCH[0] = False
    rpo = rpo_order(blocks, entry)
    idom, preds, idx = dominators(blocks, entry, rpo)
    kids = collections.defaultdict(list)
    for x in rpo[1:]:
        kids[idom[x]].append(x)
    fwd_in, back_in = collections.Counter(), collections.Counter()
    for x in rpo:
        for s in term_succ(blocks[x].term):
            if idx[s] <= idx[x]:
                back_in[s] += 1
                # reducible: the target dominates the source
                y = x
                while y != s and y != entry:
                    y = idom[y]
                if y != s:
                    stats["dispatch_loop"] += 1
                    return dispatch_loop(blocks, rpo)
            else:
                fwd_in[s] += 1
    merge = {x for x in rpo if fwd_in[x] >= 2}
    loops = {x for x in rpo if back_in[x]}
    label = {}

    def lab(kind, x):
        return "%s%s" % (kind, x if isinstance(x, str) else "%x" % (x & 0xFFFF))

    def do_tree(x, ctx):
        ys = sorted([c for c in kids[x] if c in merge], key=lambda c: idx[c], reverse=True)
        if x in loops:
            L = lab("l", x)
            return [("loop", L, within(x, ys, ctx + [("loop", x)]))]
        return within(x, ys, ctx)

    def within(x, ys, ctx):
        if not ys:
            b = blocks[x]
            out = list(b.stmts)
            t = b.term
            if t[0] == "ret":
                out.append(("return", t[1]))
            elif t[0] == "halt":
                out.append(("halt", t[1]))
            elif t[0] == "goto":
                out += branch(x, t[1], ctx)
            else:
                out.append(("if", t[1], branch(x, t[2], ctx), branch(x, t[3], ctx)))
            return out
        y = ys[0]
        return [("block", lab("b", y), within(x, ys[1:], ctx + [("block", y)]))] + do_tree(y, ctx)

    def branch(src, t, ctx):
        if idx[t] <= idx[src]:
            return [("continue", lab("l", t))]
        if t in merge:
            return [("break", lab("b", t))]
        return do_tree(t, ctx)
    return do_tree(entry, [])


# ---------------------------------------------------------------- tidy
def tail_strip(body, kind, label):
    """Drop a `break label` (or `continue label` for a loop) that ends the body: control would get there anyway."""
    if not body:
        return body
    last = body[-1]
    if last[0] == kind and last[1] == label:
        return body[:-1]
    if last[0] == "if":
        return body[:-1] + [("if", last[1], tail_strip(last[2], kind, label), tail_strip(last[3], kind, label))]
    return body


def uses_label(body, kind, label):
    for s in body:
        if s[0] == kind and s[1] == label:
            return True
        if s[0] == "if" and (uses_label(s[2], kind, label) or uses_label(s[3], kind, label)):
            return True
        if s[0] in ("block", "loop") and uses_label(s[2], kind, label):
            return True
    return False


def diverges(body):
    return bool(body) and body[-1][0] in ("return", "break", "continue", "halt") or (
        bool(body) and body[-1][0] == "if" and diverges(body[-1][2]) and diverges(body[-1][3]))


def tidy(body, stats):
    out = []
    for s in body:
        if s[0] == "if":
            c, a, b = s[1], tidy(s[2], stats), tidy(s[3], stats)
            if not a and b:
                c, a, b = neg(c), b, a
            if not a and not b:
                continue
            out.append(("if", c, a, b))
        elif s[0] == "block":
            inner = tidy(s[2], stats)
            inner = tail_strip(inner, "break", s[1])
            if uses_label(inner, "break", s[1]):
                out.append(("block", s[1], inner))
            else:
                stats["labels_inlined"] += 1
                out += inner
        elif s[0] == "loop":
            inner = tidy(s[2], stats)
            inner = tail_strip(inner, "continue", s[1])
            out.append(("loop", s[1], inner))
        else:
            out.append(s)
    # `if c { A; diverge } else { B }`: B follows the if (early exit shape)
    res = []
    for k, s in enumerate(out):
        if s[0] == "if" and s[3] and diverges(s[2]) and not diverges(s[3]):
            res.append(("if", s[1], s[2], []))
            res += s[3]
            stats["early_exit"] += 1
        elif s[0] == "if" and s[3] and diverges(s[3]) and not diverges(s[2]):
            res.append(("if", neg(s[1]), s[3], []))
            res += s[2]
            stats["early_exit"] += 1
        else:
            res.append(s)
    return res


def while_ify(body, stats):
    out = []
    for s in body:
        if s[0] == "if":
            out.append(("if", s[1], while_ify(s[2], stats), while_ify(s[3], stats)))
        elif s[0] == "block":
            out.append(("block", s[1], while_ify(s[2], stats)))
        elif s[0] == "loop":
            L, inner = s[1], while_ify(s[2], stats)
            # loop { if !c { break 'X }  rest }  ==  while c { rest }  when 'X is the loop's own exit i.e. we are directly followed by it
            if inner and inner[0][0] == "if" and not inner[0][3] and len(inner[0][2]) == 1 and inner[0][2][0][0] in ("break", "return"):
                out.append(("while", L, neg(inner[0][1]), inner[1:], inner[0][2][0]))
                stats["while_loops"] += 1
            else:
                out.append(("loop", L, inner))
        else:
            out.append(s)
    return out


# ---------------------------------------------------------------- rendering
USED = set()
VOID = [False]


def lbl(name):
    return "'%s: " % name if name in USED else ""


def find_labels(body, acc):
    for t in body:
        if t[0] in ("break", "continue"):
            acc.add(t[1])
        for part in t[1:]:
            if isinstance(part, list) and part and isinstance(part[0], tuple):
                find_labels(part, acc)
        if t[0] == "while" and t[4][0] in ("break", "continue"):
            acc.add(t[4][1])
    return acc


def r_stmt(s, ind, out):
    sp = "    " * ind
    k = s[0]
    if k == "set":
        out.append("%s%s = %s;" % (sp, s[1], rx(s[2], 0, VW.get(s[1], 32))))
    elif k == "do":
        out.append("%s%s;" % (sp, rx(s[1])))
    elif k == "st":
        w = s[1]
        a = address(s[2])
        if w == 8:
            val = rx(s[3], 0, 64)
        elif w == 4:
            val = rx(s[3], 0, 32)
        elif s[3][0] == "c":
            val = num(s[3][1] & ((1 << (8 * w)) - 1), 32)
        else:
            val = rx(s[3], 9, 32) + {1: " as u8", 2: " as u16"}[w]
        out.append("%s%s(%s, %s);" % (sp, {1: "st8", 2: "st16", 4: "st32", 8: "st64"}[w], a, val))
    elif k == "clob":
        pass
    elif k == "halt":
        out.append("%s%s();" % (sp, s[1]))
    elif k == "return":
        out.append("%sreturn %s;" % (sp, rx(s[1], 0, abi.cur().word)) if s[1] != C(0) or not VOID[0] else "%sreturn;" % sp)
    elif k == "break":
        out.append("%sbreak '%s;" % (sp, s[1]))
    elif k == "continue":
        out.append("%scontinue '%s;" % (sp, s[1]))
    elif k == "block":
        out.append("%s'%s: {" % (sp, s[1]))
        r_body(s[2], ind + 1, out)
        out.append("%s}" % sp)
    elif k == "loop":
        out.append("%s%sloop {" % (sp, lbl(s[1])))
        r_body(s[2], ind + 1, out)
        out.append("%s}" % sp)
    elif k == "while":
        out.append("%s%swhile %s {" % (sp, lbl(s[1]), rx(s[2])))
        r_body(s[3], ind + 1, out)
        out.append("%s}" % sp)
        r_stmt(s[4], ind, out)
    elif k == "if":
        out.append("%sif %s {" % (sp, rx(s[1])))
        r_body(s[2], ind + 1, out)
        if s[3]:
            out.append("%s} else {" % sp)
            r_body(s[3], ind + 1, out)
        out.append("%s}" % sp)
    else:
        raise Unsup("render " + k)


def r_body(body, ind, out):
    for s in body:
        r_stmt(s, ind, out)


def collect_vars(body, acc):
    for s in body:
        if s[0] == "set":
            acc.add(s[1])
        for part in s[1:]:
            if isinstance(part, list) and part and isinstance(part[0], tuple):
                collect_vars(part, acc)
    return acc


def const_prop(blocks, entry, stats):
    """Constants that reach a use along every path (a lui/addiu pair split across blocks, a zeroed counter)."""
    preds = collections.defaultdict(list)
    for b in blocks.values():
        for t in term_succ(b.term):
            preds[t].append(b.id)
    IN = {b: None for b in blocks}
    IN[entry] = {}
    OUT = {}

    def step(env, st):
        env = dict(env)
        if st[0] == "set":
            e = simp(st[2])
            for v in expr_vars(e):
                if v in env:
                    e = subst(e, v, env[v])
            e = simp(e)
            if e[0] == "c":
                env[st[1]] = e
            else:
                env.pop(st[1], None)
        else:
            for d in stmt_defs(st):
                env.pop(d, None)
        return env
    for _ in range(len(blocks) + 3):
        before = dict(OUT)
        for bid, b in blocks.items():
            if bid != entry:
                ins_ = [OUT[p] for p in preds[bid] if p in OUT]
                if ins_:
                    m = dict(ins_[0])
                    for o in ins_[1:]:
                        m = {k: v for k, v in m.items() if o.get(k) == v}
                    IN[bid] = m
                else:
                    IN[bid] = {}
            env = IN[bid] or {}
            for st in b.stmts:
                env = step(env, st)
            OUT[bid] = env
        if OUT == before:
            break
    n = 0
    for bid, b in blocks.items():
        env = dict(IN[bid] or {})
        new = []
        for st in b.stmts:
            if st[0] == "set":
                e = st[2]
                for v in expr_vars(e):
                    if v in env:
                        e = subst(e, v, env[v])
                        n += 1
                st = ("set", st[1], simp(e))
            elif st[0] == "st":
                a, v = st[2], st[3]
                for x in expr_vars(a) | expr_vars(v):
                    if x in env:
                        a, v = subst(a, x, env[x]), subst(v, x, env[x])
                        n += 1
                st = ("st", st[1], simp(a), simp(v))
            elif st[0] == "do":
                e = st[1]
                for v in expr_vars(e):
                    if v in env:
                        e = subst(e, v, env[v])
                        n += 1
                st = ("do", simp(e))
            env = step(env, st)
            new.append(st)
        b.stmts = new
        if b.term[0] in ("br", "ret"):
            e = b.term[1]
            for v in expr_vars(e):
                if v in env:
                    e = subst(e, v, env[v])
                    n += 1
            b.term = (b.term[0], simp(e)) + tuple(b.term[2:])
    stats["const_prop"] += n
    return n > 0


def merge_chains(blocks, entry, stats):
    """A block whose only way in is a goto from another block is part of it."""
    changed = True
    while changed:
        changed = False
        preds = collections.Counter(s for b in blocks.values() for s in term_succ(b.term))
        for b in list(blocks.values()):
            if b.id in blocks and b.term[0] == "goto":
                t = b.term[1]
                if t != b.id and t != entry and preds[t] == 1:
                    n = blocks.pop(t)
                    b.stmts += n.stmts
                    b.term = n.term
                    stats["blocks_merged"] += 1
                    changed = True
                    break
    # unreachable blocks (the other half of a shared return, say) go
    seen, todo = set(), [entry]
    while todo:
        x = todo.pop()
        if x not in seen:
            seen.add(x)
            todo += term_succ(blocks[x].term)
    for k in [k for k in blocks if k not in seen]:
        del blocks[k]


def prepare(fetch, start, size_, stats, arity, sizes=None, void=False):
    blocks, frame, slots = build_cfg(fetch, start, size_, void, sizes)
    merge_chains(blocks, start, stats)
    calls_args(blocks, start, arity, stats, fetch, sizes)
    for b in blocks.values():
        b.stmts = [("set", t[1], simp(t[2])) if t[0] == "set" else ("st", t[1], simp(t[2]), simp(t[3])) if t[0] == "st" else t for t in b.stmts]
    for _ in range(50):
        c1 = forward(blocks, start, stats)
        c2 = dce(blocks, start, stats)
        c4 = const_prop(blocks, start, stats)
        c3 = False
        for b in blocks.values():
            if b.term[0] == "br" and b.term[1][2][0] == "c" and b.term[1][3][0] == "c":
                stats["const_branches"] += 1
                b.term = ("goto", b.term[2] if b.term[1] == ("cmp", "eq", C(0), C(0)) else b.term[3])
                c3 = True
        if c3:
            merge_chains(blocks, start, stats)
        if not (c1 or c2 or c3 or c4):
            return blocks
    raise Unsup("no fixpoint")


FRAME_REASONS = ("sp used as a value", "sp adjusted by", "partial store into a frame slot", "unaligned slot load", "signed sub-word slot load", "slot load past the word")


def stack_args(fetch, sizes, addr):
    """Words an o32 callee reads from its caller's outgoing argument area (the frame above its own, past the four argument slots)."""
    if sizes is None or addr not in sizes or abi.cur().word != 32:
        return 0
    if addr not in STACKARGS:
        ins = [mips.Insn(a, fetch(a)) for a in range(addr, addr + sizes[addr], 4)]
        frame = next((-i.imm for i in ins if i.name == "addiu" and i.rt == 29 and i.rs == 29 and i.imm < 0), 0)
        top = [i.imm - frame - 16 for i in ins if i.name in mips.LOAD and i.rs == 29 and i.imm >= frame + 16]
        STACKARGS[addr] = max(top) // 4 + 1 if top else 0
    return STACKARGS[addr]


def bal_target(w, a, starts):
    """The routine a `bal` (bgezal with $zero) at a calls, or None: only a call to the start of a routine in the same 256 MB is one."""
    if w & 0xFFFF0000 != 0x04110000:
        return None
    t = (a + 4 + (((w & 0xFFFF) ^ 0x8000) - 0x8000) * 4) & (M64 if a >> 32 else 0xFFFFFFFF)
    return t if t in starts and (t ^ (a + 4)) >> 28 == 0 else None


def bal_as_jal(fetch, starts):
    """Reads each such `bal` as the `jal` it is."""
    def f(a):
        w = fetch(a)
        t = bal_target(w, a, starts)
        return 3 << 26 | (t >> 2) & 0x3FFFFFF if t is not None else w
    return f


def bal_targets(word, start, size, starts):
    return {t for a in range(start, start + size, 4) if (t := bal_target(word(a), a, starts)) is not None}


def restructure(fetch, start, size_, sizes=None, name=None, abi_name="o32"):
    """Rust text of the routine as `pub unsafe fn NAME(g, params) -> u32` (NAME defaults to r_<addr>) plus the `h_<addr>(g)` entry
    that takes the register file. A routine that never sets v0 is taken as returning nothing; one whose frame has an address taken,
    or is read as bytes, keeps its frame in guest memory."""
    abi.use(abi_name)
    fetch = bal_as_jal(fetch, sizes or ())
    MEMFRAME[0] = False
    try:
        # a callee that reads stack arguments finds them in guest memory, so the frame cannot be locals
        if any(stack_args(fetch, sizes, i.target()) for i in (mips.Insn(a, fetch(a)) for a in range(start, start + size_, 4)) if i.name == "jal"):
            raise Unsup("sp used as a value: a callee reads stack arguments")
        return restructure_void(fetch, start, size_, sizes, name)
    except Unsup as e:
        if not (str(e).startswith(FRAME_REASONS) or "never wrote" in str(e) and "'slot" in str(e)):     # a slot read before any store: a stack argument
            raise
    MEMFRAME[0] = True
    try:
        try:
            return restructure_void(fetch, start, size_, sizes, name)
        except Unsup as e:
            if not str(e).startswith(("sp used as a value", "sp adjusted by")):
                raise
        EXPLICITSP[0] = True      # sp is written outside a prologue and epilogue: a register like the others, kept in the register file
        return restructure_void(fetch, start, size_, sizes, name)
    finally:
        MEMFRAME[0] = EXPLICITSP[0] = False


def restructure_void(fetch, start, size_, sizes, name):
    try:
        return restructure1(fetch, start, size_, sizes, False, name)
    except Unsup as e:
        if "['v0']" in str(e):
            return restructure1(fetch, start, size_, sizes, True, name)
        raise


def restructure1(fetch, start, size_, sizes, void, name=None):
    arity = 0
    for _ in range(5):
        blocks = prepare(fetch, start, size_, collections.Counter(), arity, sizes, void)
        want = max([int(v[1]) + 1 for v in entry_live(blocks, start) if v[0] == "a" and v[1:].isdigit()] + [0])
        if want <= arity:
            break
        arity = want
    stats = collections.Counter()
    stats["arity"] = arity
    raw, _, _ = build_cfg(fetch, start, size_, void, sizes)
    _, tails, stats["borrowed"], tables, consts = discover(fetch, start, size_, set(sizes or ()))
    stats["tail_calls"], stats["jump_tables"] = len(tails), len(tables)
    if consts:
        stats["constant_jumps"] = len(consts)
    stats["insns_in"] = size_ // 4
    stats["stmts_decoded"] = sum(len(b.stmts) for b in raw.values())
    stats["blocks"] = len(raw)
    stats["void"] = void
    blocks = prepare(fetch, start, size_, stats, arity, sizes, void)
    stats["stmts_after_fold_dce"] = sum(len(b.stmts) for b in blocks.values())
    for b in blocks.values():
        for t in b.stmts:
            if t[0] == "clob":
                raise Unsup("reads a register a call clobbered: %s" % sorted(t[1]))
    entry = start
    live = entry_live(blocks, entry)
    # a register the routine reads before writing it is an input, taken from the register file on entry: gp is the image's global
    # pointer, v0 is what the caller left when only some paths set it, and the others are what the callers hand over (see handoff)
    v0_in = not void and "v0" in live and (any(t[0] == "set" and t[1] == "v0" for b in blocks.values() for t in b.stmts)
                                           or any(b.term[0] == "ret" and b.term[1] != V("v0") for b in blocks.values()))
    bad = {v for v in live if v in ("sp", "hi", "lo") or v == "v0" and not v0_in or v.startswith("slot")}
    if bad:
        raise Unsup("reads values the routine never wrote: %s" % sorted(bad))
    params = ["a%d" % k for k in range(arity)]
    inputs = (["gp"] if "gp" in live else []) + (["v0"] if v0_in else []) + sorted(v for v in live if v not in params and v not in ("gp", "v0"))
    body = structure(blocks, entry, stats)
    stats["lines_shaped"] = len(render(body, params, start, stats, void, name, inputs)[0].splitlines())
    for _ in range(4):
        body = tidy(body, stats)
    body = while_ify(body, stats)
    text, wrapper = render(body, params, start, stats, void, name, inputs)
    stats["lines"] = text.count("\n") + 1
    return "#[allow(unused_assignments, unused_mut, unused_variables)]\n" + text + "\n\n" + wrapper, stats


def collect_sets(body, acc):
    for s in body:
        if s[0] == "set":
            acc.append((s[1], s[2]))
        for part in s[1:]:
            if isinstance(part, list) and part and isinstance(part[0], tuple):
                collect_sets(part, acc)
    return acc


def infer_widths(body, params):
    """The width of each local is the widest value assigned to it; parameters are as wide as a register in the image's ABI."""
    VW.clear()
    for p in params:
        VW[p] = abi.cur().word
    sets = collect_sets(body, [])
    changed = True
    while changed:
        changed = False
        for v, e in sets:
            w = width(e)
            if w > VW.get(v, 32):
                VW[v] = w
                changed = True


def hname(start):
    return "h_%016x" % start if abi.cur().word == 64 else "h_%08x" % (start & M)


def render(body, params, start, stats, void=False, name=None, inputs=()):
    USED.clear()
    VOID[0] = void
    find_labels(body, USED)
    infer_widths(body, list(params) + list(inputs))
    allv = collect_vars(body, set())
    names = allv - set(params) - set(inputs)
    w = abi.cur().word
    wide = [p for p in params if VW.get(p, w) > w]      # a lwu result or the like in an o32 argument register: widen it once, on entry
    out = ["pub unsafe fn %s(g: &mut Regs%s)%s {" % (name or "r_%08x" % start, "".join(", %s%s: u%d" % ("" if p in wide else "mut " if p in allv else "", p + "_in" if p in wide else p, w) for p in params),
                                                   "" if void else " -> u%d" % w)]
    for p in wide:
        out.append("    let mut %s: u%d = sx32(%s_in);" % (p, VW[p], p))
    for v in inputs:
        out.append("    let mut %s: u%d = g.r[%d] as u%d;" % (v, VW.get(v, w), int(v[2:]) if v.startswith("sv") else abi.cur().regs.index(v), VW.get(v, w)))
    for v in sorted(names):
        out.append("    let mut %s: u%d%s;" % (v, VW.get(v, 32), " = 0" if DISPATCH[0] else ""))      # rustc cannot follow a loop over a block number
    SELF[:] = [start, hname(start)]
    try:
        r_body(body, 1, out)
    finally:
        SELF[:] = [None, None]
    out.append("}")
    text = "\n".join(out)
    args = ", ".join("g.r[%d]%s" % (4 + k, " as u32" if w == 32 else "") for k in range(len(params)))
    fn = name or "r_%08x" % start
    ret = "sx32(v)" if w == 32 else "v"
    wrapper = ("pub unsafe fn %s(g: &mut Regs) {\n    let v = %s(g%s);\n    g.r[2] = %s;\n}" %
               (hname(start), fn, (", " + args) if args else "", ret)) if not void else (
        "pub unsafe fn %s(g: &mut Regs) {\n    %s(g%s);\n}" % (hname(start), fn, (", " + args) if args else ""))
    return text, wrapper
