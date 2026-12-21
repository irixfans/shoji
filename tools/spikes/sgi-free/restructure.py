"""Tier 1 and 2: from instruction-level to structured Rust, automatically. SPIKE, see README.md.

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

import lift

REG = ["zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "s0", "s1", "s2", "s3", "s4", "s5",
       "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "s8", "ra"]
M = 0xFFFFFFFF
SAVED = {"s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "gp"}
CLOBBER = ["a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "at"]


class Unsup(Exception):
    pass


# ---------------------------------------------------------------- expressions
# ('c', n)  ('v', name)  ('b', op, x, y)  ('not', x)  ('cmpv', op, x, y)  ('ld', width, signed, addr)  ('call', target, [args])
# ('w', name, x) is a 64-bit idiom that must vanish again. Conditions: ('cmp', op, x, y).

def C(n):
    return ("c", n & M)


def V(n):
    return ("c", 0) if n == "zero" else ("v", n)


def sgn(n):
    return n - (1 << 32) if n >> 31 else n


NEG = {"eq": "ne", "ne": "eq", "lts": "ges", "ges": "lts", "les": "gts", "gts": "les", "ltu": "geu", "geu": "ltu"}


def neg(c):
    return ("cmp", NEG[c[1]], c[2], c[3])


def simp(e):
    k = e[0]
    if k in ("c", "v", "rv1"):
        return e
    if k == "ld":
        return ("ld", e[1], e[2], simp(e[3]))
    if k == "call":
        return ("call", e[1], [simp(a) for a in e[2]])
    if k == "not":
        x = simp(e[1])
        return C(~x[1]) if x[0] == "c" else ("not", x)
    if k == "w":
        x = simp(e[2])
        if e[1] in ("dsrl32", "dsra32") and x[0] == "w" and x[1] == "dsll32":
            return x[2]
        return ("w", e[1], x)
    if k == "cmpv":
        return ("cmpv", e[1], simp(e[2]), simp(e[3]))
    if k == "cmp":
        op, x, y = e[1], simp(e[2]), simp(e[3])
        if op in ("ne", "eq") and y == C(0) and x[0] == "cmpv":
            c = ("cmp", x[1], x[2], x[3])
            return c if op == "ne" else neg(c)
        if op in ("ne", "eq") and x == C(0) and y[0] != "c":
            x, y = y, x
        if op in ("lts", "ges") and y == C(0) and x[0] == "b" and x[1] == "mul" and x[3][0] == "c" and x[3][1] & (x[3][1] - 1) == 0 and x[3][1] >= 2:
            k = x[3][1].bit_length() - 1
            t = ("cmp", "ne", ("b", "and", x[2], C(1 << (31 - k))), C(0))
            return t if op == "lts" else neg(t)
        if op == "ltu" and y == C(1):
            return ("cmp", "eq", x, C(0))
        if op == "geu" and y == C(1):
            return ("cmp", "ne", x, C(0))
        if x[0] == "c" and y[0] == "c":
            a, b = x[1], y[1]
            r = {"eq": a == b, "ne": a != b, "lts": sgn(a) < sgn(b), "ges": sgn(a) >= sgn(b), "les": sgn(a) <= sgn(b),
                 "gts": sgn(a) > sgn(b), "ltu": a < b, "geu": a >= b}[op]
            return ("cmp", "eq", C(0), C(0)) if r else ("cmp", "ne", C(0), C(0))
        return ("cmp", op, x, y)
    op, x, y = e[1], simp(e[2]), simp(e[3])
    if x[0] == "c" and y[0] == "c":
        a, b = x[1], y[1]
        f = {"add": lambda: a + b, "sub": lambda: a - b, "and": lambda: a & b, "or": lambda: a | b, "xor": lambda: a ^ b,
             "shl": lambda: a << (b & 31), "shr": lambda: a >> (b & 31), "sar": lambda: sgn(a) >> (b & 31), "mul": lambda: a * b}
        if op in f:
            return C(f[op]())
    if op in ("add", "or", "xor") and x[0] == "c" and y[0] != "c" and op != "sub":
        x, y = y, x
    if op in ("add", "sub", "or", "xor", "shl", "shr", "sar") and y == C(0):
        return x
    if op == "and" and y == C(M):
        return x
    if op == "add" and x[0] == "b" and x[1] == "add" and x[3][0] == "c" and y[0] == "c":
        return simp(("b", "add", x[2], C(x[3][1] + y[1])))
    if op == "sub" and y[0] == "c":
        return simp(("b", "add", x, C(-y[1])))
    if op == "shl" and y[0] == "c":
        return simp(("b", "mul", x, C(1 << y[1])))
    if op == "mul" and x[0] == "c":
        x, y = y, x
    if op == "mul" and y[0] == "c":
        if x[0] == "b" and x[1] == "mul" and x[3][0] == "c":
            return simp(("b", "mul", x[2], C(x[3][1] * y[1])))
        if y[1] == 1:
            return x
    if op == "add" and x[0] == "b" and x[1] == "mul" and x[3][0] == "c" and x[2] == y:      # x*c + x
        return simp(("b", "mul", y, C(x[3][1] + 1)))
    if op == "mul" and x[0] == "b" and x[1] == "add" and y[0] == "c":                           # (x*c + x) * k
        pass
    return ("b", op, x, y)


def expr_vars(e, acc=None):
    acc = set() if acc is None else acc
    if e[0] == "v":
        acc.add(e[1])
    elif e[0] in ("b", "cmpv", "cmp"):
        expr_vars(e[2], acc)
        expr_vars(e[3], acc)
    elif e[0] in ("not",):
        expr_vars(e[1], acc)
    elif e[0] == "w":
        expr_vars(e[2], acc)
    elif e[0] == "ld":
        expr_vars(e[3], acc)
    elif e[0] == "call":
        for a in e[2]:
            expr_vars(a, acc)
    return acc


def subst(e, var, val):
    k = e[0]
    if k == "v":
        return val if e[1] == var else e
    if k in ("c", "rv1"):
        return e
    if k in ("b", "cmpv", "cmp"):
        return (k, e[1], subst(e[2], var, val), subst(e[3], var, val))
    if k == "not":
        return ("not", subst(e[1], var, val))
    if k == "w":
        return ("w", e[1], subst(e[2], var, val))
    if k == "ld":
        return ("ld", e[1], e[2], subst(e[3], var, val))
    if k == "call":
        return ("call", e[1], [subst(a, var, val) for a in e[2]])
    raise Unsup("subst " + k)


def effectful(e):
    k = e[0]
    if k in ("ld", "call", "rv1"):
        return True
    if k in ("b", "cmpv", "cmp"):
        return effectful(e[2]) or effectful(e[3])
    if k == "not":
        return effectful(e[1])
    if k == "w":
        return effectful(e[2])
    return False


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
    return {"goto": lambda: [t[1]], "br": lambda: [t[2], t[3]], "ret": lambda: []}[t[0]]()


class Block:
    def __init__(self, bid):
        self.id, self.stmts, self.term = bid, [], None


# ---------------------------------------------------------------- decode
def decode_stmts(i, frame, slots_used):
    """Statements for one non-control instruction. frame: the stack adjustment N (positive) or None."""
    n, rs, rt, rd, sa, imm, u = i.name, i.rs, i.rt, i.rd, i.sa, i.imm, i.uimm
    a, b = V(REG[rs]), V(REG[rt])

    def dst(r, e):
        return [] if r == 0 else [("set", REG[r], e)]
    if n == "nop" or (n == "sll" and i.w == 0):
        return []
    T = {
        "addu": lambda: dst(rd, ("b", "add", a, b)), "subu": lambda: dst(rd, ("b", "sub", a, b)),
        "and": lambda: dst(rd, ("b", "and", a, b)), "or": lambda: dst(rd, ("b", "or", a, b)), "xor": lambda: dst(rd, ("b", "xor", a, b)),
        "nor": lambda: dst(rd, ("not", ("b", "or", a, b))),
        "slt": lambda: dst(rd, ("cmpv", "lts", a, b)), "sltu": lambda: dst(rd, ("cmpv", "ltu", a, b)),
        "sll": lambda: dst(rd, ("b", "shl", b, C(sa))), "srl": lambda: dst(rd, ("b", "shr", b, C(sa))), "sra": lambda: dst(rd, ("b", "sar", b, C(sa))),
        "sllv": lambda: dst(rd, ("b", "shl", b, a)), "srlv": lambda: dst(rd, ("b", "shr", b, a)), "srav": lambda: dst(rd, ("b", "sar", b, a)),
        "addiu": lambda: dst(rt, ("b", "add", a, C(imm))), "slti": lambda: dst(rt, ("cmpv", "lts", a, C(imm))),
        "sltiu": lambda: dst(rt, ("cmpv", "ltu", a, C(imm))), "andi": lambda: dst(rt, ("b", "and", a, C(u))),
        "ori": lambda: dst(rt, ("b", "or", a, C(u))), "xori": lambda: dst(rt, ("b", "xor", a, C(u))), "lui": lambda: dst(rt, C(u << 16)),
        "mult": None, "multu": None,
    }
    if n in ("dsll32", "dsrl32", "dsra32"):
        if sa != 0:
            raise Unsup("64-bit shift by %d" % (32 + sa))
        return dst(rd, ("w", n, b))
    if n in T and T[n] is not None:
        if rs == 29 or rt == 29 and n in ("addiu",):
            pass
        return T[n]()
    if n in lift.LOAD or n in lift.STORE:
        if n in ("lwl", "lwr", "swl", "swr", "ld", "sd"):
            raise Unsup(n)
        w = {"lb": 1, "lbu": 1, "sb": 1, "lh": 2, "lhu": 2, "sh": 2, "lw": 4, "lwu": 4, "sw": 4}[n]
        if rs == 29:
            off = imm
            slot = ("slot", off & ~3)
            if n in lift.STORE:
                if w != 4 or off & 3:
                    raise Unsup("partial store into a frame slot")
                slots_used[off] = slots_used.get(off, 0) + 1
                return [("set", "slot_%x" % off, b)]
            # load: word slot or a byte/half of one (big-endian layout of the guest's frame)
            base = off & ~3
            k = off & 3
            if w == 4 and k:
                raise Unsup("unaligned slot load")
            if base not in slots_used and (base + 0) not in slots_used:
                pass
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
            slots_used[base] = slots_used.get(base, 0)
            return dst(rt, e)
        addr = ("b", "add", a, C(imm))
        if n in lift.STORE:
            return [("st", w, addr, b)]
        signed = n in ("lb", "lh")
        return dst(rt, ("ld", w, signed, addr)) if rt else [("do", ("ld", w, signed, addr))]
    raise Unsup(n)


def checked(stmts):
    for st in stmts:
        if "sp" in stmt_uses(st) or "sp" in stmt_defs(st):
            raise Unsup("sp used as a value")
    return stmts


def build_cfg(fetch, start, size_, void=False):
    end = start + size_
    ins = {a: lift.Insn(a, fetch(a)) for a in range(start, end, 4)}
    inside = lambda t: start <= t < end
    for i in ins.values():
        if i.name in ("jalr", "jr") and i.rs != 31:
            raise Unsup("computed jump")
        if i.name in ("j",) and not inside(i.target()):
            raise Unsup("tail jump")
        if i.kind in ("fp", "bad") or i.name in ("mfc0", "mtc0", "cache", "eret", "sync", "mult", "multu", "div", "divu", "mfhi", "mflo",
                                                  "movz", "movn", "syscall", "break", "tlbr", "tlbwi", "tlbwr", "tlbp"):
            raise Unsup(i.name)
        if i.name in LINKB:
            raise Unsup("branch and link")
    leaders = {start}
    for a, i in ins.items():
        if i.kind == "branch" or i.name == "j":
            t = i.btarget() if i.kind == "branch" else i.target()
            if not inside(t):
                raise Unsup("branch out of the routine")
            leaders |= {t, a + 8}
    # frame size from the prologue
    frame = 0
    for a in sorted(ins):
        if ins[a].name == "addiu" and ins[a].rt == 29 and ins[a].rs == 29 and ins[a].imm < 0:
            frame = -ins[a].imm
            break
    slots_used = {}
    blocks = {}
    nsyn = [0]

    def get(bid):
        if bid not in blocks:
            blocks[bid] = Block(bid)
        return blocks[bid]
    todo, seen = [start], set()
    while todo:
        L = todo.pop()
        if L in seen:
            continue
        seen.add(L)
        b = get(L)
        a = L
        while True:
            if a >= end:
                raise Unsup("falls off the routine")
            i = ins[a]
            if i.name == "addiu" and i.rt == 29 and i.rs == 29:
                if abs(i.imm) != frame:
                    raise Unsup("sp adjusted by %d" % i.imm)
                a += 4
            elif i.kind == "branch" or i.kind == "jump":
                break
            else:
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
            if d.name == "addiu" and d.rt == 29 and d.rs == 29:
                return []
            if d.kind not in ("alu", "load", "store"):
                raise Unsup("delay slot " + d.name)
            return checked(decode_stmts(d, frame, slots_used))
        n = i.name
        if n == "jr":
            b.stmts += delay()
            b.term = ("ret", C(0) if void else V("v0"))
        elif n == "jal":
            b.stmts += delay()
            nargs = [V("a%d" % k) for k in range(4)]
            b.stmts.append(("set", "v0", ("call", i.target(), nargs)))
            b.stmts.append(("set", "v1", ("rv1",)))
            b.stmts.append(("clob", [r for r in CLOBBER if r != "v1"]))
            todo.append(a + 8)
            b.term = ("goto", a + 8)
        elif n == "j":
            b.stmts += delay()
            b.term = ("goto", i.target())
            todo.append(i.target())
        else:
            t, f = i.btarget(), a + 8
            base = {"beql": "beq", "bnel": "bne", "blezl": "blez", "bgtzl": "bgtz", "bltzl": "bltz", "bgezl": "bgez"}.get(n, n)
            cond = {"beq": ("cmp", "eq", V(REG[i.rs]), V(REG[i.rt])), "bne": ("cmp", "ne", V(REG[i.rs]), V(REG[i.rt])),
                    "blez": ("cmp", "les", V(REG[i.rs]), C(0)), "bgtz": ("cmp", "gts", V(REG[i.rs]), C(0)),
                    "bltz": ("cmp", "lts", V(REG[i.rs]), C(0)), "bgez": ("cmp", "ges", V(REG[i.rs]), C(0))}[base]
            ds = delay()
            todo += [t, f]
            if n in lift.LIKELY:
                if ds:
                    nsyn[0] += 1
                    sid = "d%d" % nsyn[0]
                    sb = get(sid)
                    sb.stmts, sb.term = ds, ("goto", t)
                    b.term = ("br", cond, sid, f)
                else:
                    b.term = ("br", cond, t, f)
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
                b.term = ("br", cond, t, f)
            c = simp(b.term[1])
            if b.term[0] == "br" and c[2][0] == "c" and c[3][0] == "c":
                b.term = ("goto", b.term[2] if c == ("cmp", "eq", C(0), C(0)) else b.term[3])
    return blocks, frame, slots_used


LINKB = {"bltzal", "bgezal", "bltzall", "bgezall", "jalr"}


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


def n_effects(t):
    if t[0] == "set":
        return effectful(t[2])
    if t[0] == "do":
        return effectful(t[1])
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
    if n in lift.BRANCH:
        return ({rs, rt} if n in ("beq", "bne", "beql", "bnel") else {rs}), (set() if n not in lift.LINK else {31})
    if n in ("j", "jal"):
        return set(), set()
    if n == "lui":
        return set(), {rt}
    if n in lift.LOAD:
        return ({rs, rt} if n in ("lwl", "lwr") else {rs}), {rt}
    if n in lift.STORE or n in ("swc1", "sdc1", "cache", "pref", "sc", "scd"):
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
    ins = {a: lift.Insn(a, fetch(a)) for a in range(start, end, 4)}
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
    return max([r - 3 for r in live[start] if 4 <= r <= 7] + [0])


def callee_arity(fetch, sizes, addr):
    if sizes is None or addr not in sizes:
        return None
    if addr not in ARITY:
        ARITY[addr] = raw_arity(fetch, addr, sizes[addr])
    return ARITY[addr]


def calls_args(blocks, entry, arity, stats, fetch=None, sizes=None):
    """Trim each call's arguments to the registers defined since entry or the previous call (plus the routine's own incoming ones)."""
    preds = collections.defaultdict(list)
    for b in blocks.values():
        for s in term_succ(b.term):
            preds[s].append(b.id)
    full = {"a0", "a1", "a2", "a3"}
    din = {b: None for b in blocks}
    din[entry] = {"a%d" % k for k in range(arity)}
    dout = {}
    order = list(blocks)
    for _ in range(len(blocks) + 2):
        for bid in order:
            b = blocks[bid]
            if bid != entry:
                ins_ = [dout[p] for p in preds[bid] if p in dout]
                din[bid] = set.intersection(*ins_) if ins_ else set()
            cur = set(din[bid] or set())
            for s in b.stmts:
                if s[0] == "set" and s[2][0] == "call":
                    cur -= set(CLOBBER)
                    cur |= {"v0", "v1"}
                    continue
                cur |= stmt_defs(s) if s[0] == "set" else set()
                if s[0] == "clob":
                    cur -= set(s[1])
            dout[bid] = cur
    for bid, b in blocks.items():
        cur = set(din[bid] or set())
        out = []
        for s in b.stmts:
            call = s[2] if s[0] == "set" and s[2][0] == "call" else s[1] if s[0] == "do" and s[1][0] == "call" else None
            if call is not None:
                n = 0
                while n < 4 and ("a%d" % n) in cur:
                    n += 1
                ca = callee_arity(fetch, sizes, call[1])
                if ca is not None:
                    stats["callee_arity_known"] += 1
                    n = min(n, ca)
                stats["call_args"] += n
                stats["calls"] += 1
                call = ("call", call[1], call[2][:n])
                s = ("set", s[1], call) if s[0] == "set" else ("do", call)
                cur -= set(CLOBBER)
                cur |= {"v0", "v1"}
            elif s[0] == "clob":
                cur -= set(s[1])
            elif s[0] == "set":
                cur.add(s[1])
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
    return bool(body) and body[-1][0] in ("return", "break", "continue") or (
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
def rx(e, p=0):
    k = e[0]
    if k == "rv1":
        return "ret_v1(g)"
    if k == "c":
        n = e[1]
        return "%d" % n if n < 10 else "%#x" % n if n < 0x80000000 else "%#x" % n
    if k == "v":
        return e[1]
    if k == "not":
        return "!" + rx(e[1], 9)
    if k == "ld":
        fn = {1: "ld8", 2: "ld16", 4: "ld32"}[e[1]]
        c = fn + "(" + rx(e[3]) + ")"
        if e[2]:
            c += {1: " as i8 as i32 as u32", 2: " as i16 as i32 as u32"}[e[1]]
        elif e[1] != 4:
            c += " as u32"
        return "(" + c + ")" if p and " as " in c else c
    if k == "call":
        return "callg(g, %#x, &[%s])" % (e[1], ", ".join(rx(a) for a in e[2]))
    if k == "cmpv":
        c = "(%s) as u32" % rx(("cmp", e[1], e[2], e[3]))
        return "(" + c + ")" if p else c
    if k == "cmp":
        op, x, y = e[1], e[2], e[3]
        sym = {"eq": "==", "ne": "!=", "lts": "<", "ges": ">=", "les": "<=", "gts": ">", "ltu": "<", "geu": ">="}[op]
        if op in ("lts", "ges", "les", "gts"):
            if y == C(0):
                return "(%s as i32) %s 0" % (rx(x, 9), sym)
            return "(%s as i32) %s (%s as i32)" % (rx(x, 9), sym, rx(y, 9)) if y[0] != "c" else "(%s as i32) %s %d" % (rx(x, 9), sym, sgn(y[1]))
        if x[0] == "b" and x[1] == "and" and y == C(0) and op in ("ne", "eq"):
            return "%s %s 0" % (rx(x, 5), sym)
        return "%s %s %s" % (rx(x, 5), sym, rx(y, 5))
    if k == "w":
        raise Unsup("64-bit value left over (%s)" % e[1])
    op, x, y = e[1], e[2], e[3]

    def recv(v):
        return rx(v, 9) + ("u32" if v[0] == "c" else "")
    if op == "add":
        if y[0] == "c" and y[1] >= 0xFFFF0000:
            return "%s.wrapping_sub(%d)" % (recv(x), (1 << 32) - y[1])
        return "%s.wrapping_add(%s)" % (recv(x), rx(y, 0))
    if op == "sub":
        return "%s.wrapping_sub(%s)" % (recv(x), rx(y))
    if op == "mul":
        return "%s.wrapping_mul(%s)" % (recv(x), rx(y))
    sym = {"and": "&", "or": "|", "xor": "^", "shl": "<<", "shr": ">>"}.get(op)
    if op == "sar":
        c = "((%s as i32) >> %s) as u32" % (rx(x, 9), rx(y, 9)) if x[0] != "c" else "((%d) >> %s) as u32" % (sgn(x[1]), rx(y, 9))
        return "(" + c + ")" if p else c
    s = "%s %s %s" % (recv(x) if op in ("shl", "shr") else rx(x, 9), sym, rx(y, 9))
    return "(%s)" % s if p else s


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
        out.append("%s%s = %s;" % (sp, s[1], rx(s[2])))
    elif k == "do":
        out.append("%s%s;" % (sp, rx(s[1])))
    elif k == "st":
        cast = "" if s[1] == 4 or s[3][0] == "c" else {1: " as u8", 2: " as u16"}[s[1]]
        val = rx(s[3], 9)
        if s[3][0] == "c" and s[3][1] >> (8 * s[1]) and s[1] != 4:
            val = "%#x" % (s[3][1] & ((1 << (8 * s[1])) - 1))
        out.append("%s%s(%s, %s%s);" % (sp, {1: "st8", 2: "st16", 4: "st32"}[s[1]], rx(s[2]), val, cast))
    elif k == "clob":
        pass
    elif k == "return":
        out.append("%sreturn %s;" % (sp, rx(s[1])) if s[1] != C(0) or not VOID[0] else "%sreturn;" % sp)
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
    blocks, frame, slots = build_cfg(fetch, start, size_, void)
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


def restructure(fetch, start, size_, sizes=None):
    """Rust text of the routine as `pub unsafe fn r_<addr>(g, params) -> u32` plus the `h_<addr>(g)` entry the harness calls.
    Returns (text, stats). A routine that leaves v0 unset on some path is taken as returning nothing."""
    try:
        return restructure1(fetch, start, size_, sizes, False)
    except Unsup as e:
        if "['v0']" in str(e):
            return restructure1(fetch, start, size_, sizes, True)
        raise


def restructure1(fetch, start, size_, sizes, void):
    arity = 0
    for _ in range(5):
        blocks = prepare(fetch, start, size_, collections.Counter(), arity, sizes, void)
        want = max([int(v[1]) + 1 for v in entry_live(blocks, start) if v[0] == "a"] + [0])
        if want <= arity:
            break
        arity = want
    stats = collections.Counter()
    raw, _, _ = build_cfg(fetch, start, size_, void)
    stats["insns_in"] = size_ // 4
    stats["stmts_decoded"] = sum(len(b.stmts) for b in raw.values())
    stats["blocks"] = len(raw)
    stats["void"] = void
    blocks = prepare(fetch, start, size_, stats, arity, sizes, void)
    stats["stmts_after_fold_dce"] = sum(len(b.stmts) for b in blocks.values())
    entry = start
    live = entry_live(blocks, entry)
    bad = {v for v in live if v in SAVED or v in ("ra", "sp", "v0", "v1", "at") or v.startswith("slot_") or v[0] == "t" or v[0] == "k"}
    if bad:
        raise Unsup("reads values the routine never wrote: %s" % sorted(bad))
    params = ["a%d" % k for k in range(arity)]
    body = structure(blocks, entry, stats)
    stats["lines_shaped"] = len(render(body, params, start, stats, void)[0].splitlines())
    for _ in range(4):
        body = tidy(body, stats)
    body = while_ify(body, stats)
    text, wrapper = render(body, params, start, stats, void)
    stats["lines"] = text.count("\n") + 1
    return "#[allow(unused_assignments, unused_mut, unused_variables)]\n" + text + "\n\n" + wrapper, stats


def render(body, params, start, stats, void=False):
    USED.clear()
    VOID[0] = void
    find_labels(body, USED)
    allv = collect_vars(body, set())
    names = allv - set(params)
    out = ["pub unsafe fn r_%08x(g: &mut Regs%s)%s {" % (start, "".join(", %s%s: u32" % ("mut " if p in allv else "", p) for p in params), "" if void else " -> u32")]
    for v in sorted(names):
        out.append("    let mut %s: u32;" % v)
    r_body(body, 1, out)
    out.append("}")
    text = "\n".join(out)
    args = ", ".join("g.r[%d] as u32" % (4 + k) for k in range(len(params)))
    wrapper = ("pub unsafe fn h_%08x(g: &mut Regs) {\n    let v = r_%08x(g%s);\n    g.r[2] = sx32(v);\n}" %
               (start, start, (", " + args) if args else "")) if not void else (
        "pub unsafe fn h_%08x(g: &mut Regs) {\n    r_%08x(g%s);\n}" % (start, start, (", " + args) if args else ""))
    return text, wrapper
