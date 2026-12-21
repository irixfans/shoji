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
import mips
from expr import *

SAVED = {"s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "gp"}


def REG(n):
    return abi.cur().regs[n]


class Unsup(Exception):
    pass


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
    I64 = CW(imm)
    T = {
        "addu": lambda: dst(rd, D("add", a, b)), "subu": lambda: dst(rd, D("sub", a, b)), "add": lambda: dst(rd, D("add", a, b)),
        "sub": lambda: dst(rd, D("sub", a, b)),
        "daddu": lambda: dst(rd, D("dadd", a, b)), "dsubu": lambda: dst(rd, D("dsub", a, b)), "dadd": lambda: dst(rd, D("dadd", a, b)),
        "dsub": lambda: dst(rd, D("dsub", a, b)),
        "and": lambda: dst(rd, D("and", a, b)), "or": lambda: dst(rd, D("or", a, b)), "xor": lambda: dst(rd, D("xor", a, b)),
        "nor": lambda: dst(rd, ("not", D("or", a, b))),
        "slt": lambda: dst(rd, ("cmpv", "lts", a, b)), "sltu": lambda: dst(rd, ("cmpv", "ltu", a, b)),
        "sll": lambda: dst(rd, D("shl", b, C(sa))), "srl": lambda: dst(rd, D("shr", b, C(sa))), "sra": lambda: dst(rd, D("sar", b, C(sa))),
        "sllv": lambda: dst(rd, D("shl", b, a)), "srlv": lambda: dst(rd, D("shr", b, a)), "srav": lambda: dst(rd, D("sar", b, a)),
        "dsll": lambda: dst(rd, D("dshl", b, CW(sa))), "dsrl": lambda: dst(rd, D("dshr", b, CW(sa))), "dsra": lambda: dst(rd, D("dsar", b, CW(sa))),
        "dsll32": lambda: dst(rd, D("dshl", b, CW(sa + 32))), "dsrl32": lambda: dst(rd, D("dshr", b, CW(sa + 32))),
        "dsra32": lambda: dst(rd, D("dsar", b, CW(sa + 32))),
        "dsllv": lambda: dst(rd, D("dshl", b, a)), "dsrlv": lambda: dst(rd, D("dshr", b, a)), "dsrav": lambda: dst(rd, D("dsar", b, a)),
        "addiu": lambda: dst(rt, D("add", a, C(imm))), "addi": lambda: dst(rt, D("add", a, C(imm))),
        "daddiu": lambda: dst(rt, D("dadd", a, I64)), "daddi": lambda: dst(rt, D("dadd", a, I64)),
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
    }
    if i.kind == "cp0" or n in ("tlbr", "tlbwi", "tlbwr", "tlbp"):
        return cp0_stmts(i, a, b, dst)
    if n in T:
        return T[n]()
    if n in mips.LOAD or n in mips.STORE:
        if n in UNALIGNED:
            if rs == 29:
                raise Unsup(n)
            if n in mips.STORE:
                return [("do", ("ac", n, [padd(a, imm), b], False))]
            return dst(rt, ("ac", n, [padd(a, imm), b], 64 if n[1] == "d" else 32))
        w = {"lb": 1, "lbu": 1, "sb": 1, "lh": 2, "lhu": 2, "sh": 2, "lw": 4, "lwu": 4, "sw": 4, "ld": 8, "sd": 8}[n]
        if rs == 29:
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


UNALIGNED = ("lwl", "lwr", "swl", "swr", "ldl", "ldr", "sdl", "sdr")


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
        if "sp" in stmt_uses(st) or "sp" in stmt_defs(st):
            raise Unsup("sp used as a value")
    return stmts


RTYPE_DEST = {"addu", "subu", "add", "sub", "and", "or", "xor", "nor", "sll", "srl", "sra", "sllv", "srlv", "srav", "slt", "sltu", "movz", "movn",
              "mflo", "mfhi", "dsll", "dsrl", "dsra", "dsll32", "dsrl32", "dsra32", "daddu", "dsubu", "dadd", "dsub"}


def dest(i):
    """The general register an instruction writes, if it writes one."""
    if i.op == 0:
        return i.rd if i.name in RTYPE_DEST else None
    return i.rt if i.kind in ("alu", "load") or i.name in ("mfc0", "dmfc0") else None


def jump_table(fetch, a, start):
    """The targets of the `jr` at a when it is a switch: sll idx, 2; lui; addu; lw t, lo(base); jr t, guarded by sltiu idx, N.
    Returns (index register, [targets]) or None. N comes from the guard, else from the entries that look like code."""
    mask = 0xFFFFFFFFFFFFFFFF if a >> 32 else 0xFFFFFFFF
    window = [(x, mips.Insn(x, fetch(x))) for x in range(max(start, a - 4 * 32), a, 4)]
    jr = mips.Insn(a, fetch(a))

    def last(reg, before, name):
        for x, i in reversed(window):
            if x < before and dest(i) == reg:
                return (x, i) if i.name == name else None
        return None
    lw = last(jr.rs, a, "lw")
    ad = lw and last(lw[1].rs, lw[0], "addu")
    if not ad:
        return None
    sc = hi = None
    for reg in (ad[1].rs, ad[1].rt):
        s, h = last(reg, ad[0], "sll"), last(reg, ad[0], "lui")
        if s and s[1].sa == 2:
            sc = s
        elif h:
            hi = h
    if not sc or not hi:
        return None
    idx = sc[1].rt
    table = ((hi[1].uimm << 16) + lw[1].imm) & mask
    guard = [i.imm & mask for x, i in window if i.name == "sltiu" and i.rs == idx and x < sc[0]]
    n = guard[-1] if guard else None
    if any(dest(i) == idx for x, i in window if sc[0] < x < ad[0]):
        return None
    out = []
    while n is None or len(out) < n:
        try:
            t = fetch(table + 4 * len(out))
        except KeyError:
            break
        if t & 3 or not start - 0x1000 <= t < start + 0x10000:      # not a case label of this routine
            if n is None:
                break
            return None
        out.append(t)
        if len(out) > 512:
            return None
    return (idx, out, sc[0]) if out and (n is None or len(out) == n) else None


CALLED = set()        # addresses that a jal somewhere in the image calls: the routines that follow a calling convention
EXTENT = 1024         # most instructions a routine may borrow from the code after it (shared tails, delay slots)


def discover(fetch, start, size_, starts):
    """The routine's code: everything reachable from start. A branch into the middle of a neighbour (a shared tail) and a delay slot
    chips put in the next routine are part of it; a branch or fall-through to another routine's first instruction is a tail call
    when a jal elsewhere calls it, and a refusal otherwise. Returns (instructions by address, tail targets, borrowed count)."""
    end = start + size_
    ins, tails, todo, tables = {}, set(), [start], {}
    while todo:
        a = todo.pop()
        while a not in ins:
            if a != start and a in starts:
                if a not in CALLED:
                    raise Unsup("runs into another routine")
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
                t = i.btarget() if i.kind == "branch" else i.target()
                if t != start and t in starts:
                    if t not in CALLED:
                        raise Unsup("branch into another routine")
                    tails.add(t)
                else:
                    todo.append(t)
                if n == "j" or (n in ("beq", "beql") and i.rs == i.rt and i.rs == 0):
                    break
                a += 8
            elif n in ("jr", "jalr") or n == "jal":
                ins.setdefault(a + 4, mips.Insn(a + 4, fetch(a + 4)))
                if n == "jr":
                    if i.rs != 31 and (tab := jump_table(fetch, a, start)):
                        tables[a] = tab
                        for t in tab[1]:
                            if t != start and t in starts:
                                if t not in CALLED:
                                    raise Unsup("branch into another routine")
                                tails.add(t)
                            else:
                                todo.append(t)
                    break
                a += 8
            elif n == "eret":
                break
            else:
                a += 4
    borrowed = sum(not start <= a < end for a in ins)
    return ins, tails, borrowed, tables


def build_cfg(fetch, start, size_, void=False, sizes=None):
    starts = set(sizes or ())
    ins, tails, _, tables = discover(fetch, start, size_, starts)
    for i in ins.values():
        if i.name == "jr" and i.rs != 31 and i.addr not in tables:
            raise Unsup("computed jump")
        if i.name == "jalr" and i.rd != 31:
            raise Unsup("jalr with a link register other than ra")
        if i.kind in ("fp", "bad") or i.name in ("ll", "lld", "sc", "scd") or i.kind == "unsup" and i.name in ("tge", "tgeu", "tlt", "tltu", "teq", "tne"):
            raise Unsup(i.name)
        if i.name in LINKB:
            raise Unsup("branch and link")
    leaders = {start}
    for a, i in ins.items():
        if i.kind == "branch" or i.name == "j":
            t = i.btarget() if i.kind == "branch" else i.target()
            leaders |= {t, a + 8}
    for _, targets, _ in tables.values():
        leaders |= set(targets)
    # the index is read where the table's shift reads it: the load that follows may reuse its register
    snap = {sll: ("sw%x" % sll, reg) for reg, _, sll in tables.values()}
    # frame size from the prologue: the routine's own first adjustment of sp
    frame = 0
    for a in sorted(ins, key=lambda x: (not start <= x < start + size_, x)):
        if ins[a].name in ("addiu", "daddiu") and ins[a].rt == 29 and ins[a].rs == 29 and ins[a].imm < 0:
            frame = -ins[a].imm
            break
    slots_used = {}
    blocks = {}
    nsyn = [0]

    def get(bid):
        if bid not in blocks:
            blocks[bid] = Block(bid)
        return blocks[bid]
    def resolve(t):
        """The block to go to for target t: a tail call (the other routine called with this one's arguments, its result returned) or t."""
        if t not in tails:
            return t
        bid = "T%x" % t
        if bid not in blocks:
            tb = get(bid)
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            tb.stmts = [("set", "v0", ("call", t, nargs)), ("set", "v1", ("rv1",)), ("clob", [r for r in abi.cur().clobber if r != "v1"])]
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
            if i.name in ("addiu", "daddiu") and i.rt == 29 and i.rs == 29:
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
            if d.name in ("addiu", "daddiu") and d.rt == 29 and d.rs == 29:
                return []
            if d.kind not in ("alu", "load", "store", "cp0") or d.name == "eret":
                raise Unsup("delay slot " + d.name)
            pre = [("set", snap[d.addr][0], V(REG(snap[d.addr][1])))] if d.addr in snap else []
            return pre + checked(decode_stmts(d, frame, slots_used))
        n = i.name
        if n == "jr" and a in tables:
            b.stmts += delay()
            _, targets, sll = tables[a]
            b.term = switch(b, V(snap[sll][0]), targets)
        elif n == "jr":
            b.stmts += delay()
            b.term = ("ret", C(0) if void else V("v0"))
        elif n == "jal":
            b.stmts += delay()
            nargs = [V("a%d" % k) for k in range(abi.cur().nargs)]
            b.stmts.append(("set", "v0", ("call", i.target(), nargs)))
            b.stmts.append(("set", "v1", ("rv1",)))
            b.stmts.append(("clob", [r for r in abi.cur().clobber if r != "v1"]))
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
            base = {"beql": "beq", "bnel": "bne", "blezl": "blez", "bgtzl": "bgtz", "bltzl": "bltz", "bgezl": "bgez"}.get(n, n)
            cond = {"beq": ("cmp", "eq", V(REG(i.rs)), V(REG(i.rt))), "bne": ("cmp", "ne", V(REG(i.rs)), V(REG(i.rt))),
                    "blez": ("cmp", "les", V(REG(i.rs)), C(0)), "bgtz": ("cmp", "gts", V(REG(i.rs)), C(0)),
                    "bltz": ("cmp", "lts", V(REG(i.rs)), C(0)), "bgez": ("cmp", "ges", V(REG(i.rs)), C(0))}[base]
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
                if dd & expr_vars(cond):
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
    return blocks, frame, slots_used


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
                if s[2][0] == "rv1":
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


def insn_rw(i):
    """(registers read, registers written) of one instruction, by encoding class; enough for argument liveness."""
    n, rs, rt, rd = i.name, i.rs, i.rt, i.rd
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


def raw_arity(fetch, start, size_):
    """Argument registers (a0..a3) a routine reads before writing them, over its instructions with no lifting: used for callees."""
    end = start + size_
    ins = {a: mips.Insn(a, fetch(a)) for a in range(start, end, 4)}
    use, kill, nxt = {}, {}, {}
    for a, i in ins.items():
        u, d = insn_rw(i)
        if i.name in ("jal", "jalr"):
            d = d | {2, 3, 4, 5, 6, 7} | set(range(8, 16)) | {24, 25}
        use[a], kill[a] = u, d
        s = []
        if i.kind in ("branch", "jump"):
            u2, d2 = insn_rw(ins[a + 4]) if a + 4 in ins else (set(), set())
            use[a] = u | (u2 - d)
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
    return max([r - 3 for r in live[start] if 4 <= r < 4 + abi.cur().nargs] + [0])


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

    def flow(init):
        din = {b: None for b in blocks}
        din[entry] = set(init)
        dout = {}
        for _ in range(len(blocks) + 2):
            for bid, b in blocks.items():
                if bid != entry:
                    ins_ = [dout[p] for p in preds[bid] if p in dout]
                    din[bid] = set.intersection(*ins_) if ins_ else set()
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
        return din
    din = flow({"a%d" % k for k in range(arity)})
    dinx = flow(everything)

    def after_call(cur):
        return (cur - set(abi.cur().clobber)) | {"v0", "v1"}
    for bid, b in blocks.items():
        cur, curx = set(din[bid] or set()), set(dinx[bid] or set())
        out = []
        for s in b.stmts:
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
                    # a register the callee reads and nobody set can sit below one that was set: pass 0 for it, SGI's value there is stale
                    top = max([k + 1 for k in range(min(ca, abi.cur().nargs)) if ("a%d" % k) in have] + [0])
                    args = [call[2][k] if ("a%d" % k) in have else ("c", 0) for k in range(top)]
                    n = len(args)
                stats["call_args"] += n
                stats["calls"] += 1
                call = ("call", call[1], args)
                s = ("set", s[1], call) if s[0] == "set" else ("do", call)
                cur, curx = after_call(cur), after_call(curx)
            elif s[0] == "clob":
                cur -= set(s[1])
                curx -= set(s[1])
            elif s[0] == "set":
                cur.add(s[1])
                curx.add(s[1])
            out.append(s)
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


def structure(blocks, entry, stats):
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
                    raise Unsup("irreducible")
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
        a = rx(s[2], 0, abi.cur().word)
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


def restructure(fetch, start, size_, sizes=None, name=None, abi_name="o32"):
    """Rust text of the routine as `pub unsafe fn NAME(g, params) -> u32` (NAME defaults to r_<addr>) plus the `h_<addr>(g)` entry
    that takes the register file. Returns (text, stats). A routine that leaves v0 unset on some path is taken as returning nothing."""
    abi.use(abi_name)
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
    _, tails, stats["borrowed"], tables = discover(fetch, start, size_, set(sizes or ()))
    stats["tail_calls"], stats["jump_tables"] = len(tails), len(tables)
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
    # gp is the one register a routine may read that nothing in it wrote: the image's global pointer, fixed for the whole run
    # v0 is the same kind of input when some path sets it and another returns what the caller left there
    v0_in = not void and "v0" in live and any(t[0] == "set" and t[1] == "v0" for b in blocks.values() for t in b.stmts)
    bad = {v for v in live if v in SAVED and v != "gp" or v in ("ra", "sp", "v1", "at", "hi", "lo") or v == "v0" and not v0_in or v.startswith("slot") or v[0] == "t" or v[0] == "k"}
    if bad:
        raise Unsup("reads values the routine never wrote: %s" % sorted(bad))
    params = ["a%d" % k for k in range(arity)]
    inputs = (["gp"] if "gp" in live else []) + (["v0"] if v0_in else [])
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
        out.append("    let mut %s: u%d = g.r[%d] as u%d;" % (v, VW.get(v, w), abi.cur().regs.index(v), VW.get(v, w)))
    for v in sorted(names):
        out.append("    let mut %s: u%d;" % (v, VW.get(v, 32)))
    r_body(body, 1, out)
    out.append("}")
    text = "\n".join(out)
    args = ", ".join("g.r[%d]%s" % (4 + k, " as u32" if w == 32 else "") for k in range(len(params)))
    fn = name or "r_%08x" % start
    ret = "sx32(v)" if w == 32 else "v"
    wrapper = ("pub unsafe fn %s(g: &mut Regs) {\n    let v = %s(g%s);\n    g.r[2] = %s;\n}" %
               (hname(start), fn, (", " + args) if args else "", ret)) if not void else (
        "pub unsafe fn %s(g: &mut Regs) {\n    %s(g%s);\n}" % (hname(start), fn, (", " + args) if args else ""))
    return text, wrapper
