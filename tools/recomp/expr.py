"""Expressions of the structurer: constants, locals, operations with an explicit width, and how they print as Rust.

An expression is a tuple:
  ('c', n)             a constant, as the 64-bit register value (a 32-bit value is kept sign-extended, as the CPU keeps it)
  ('v', name)          a local
  ('b', op, x, y)      an operation. NARROW ops use the low 32 bits of their operands and give a 32-bit result (the 64-bit
                       register holds it sign-extended); WIDE ops use all 64 bits; and, or, xor take the wider operand
  ('not', x) ('cmpv', op, x, y) (0 or 1) ('cmp', op, x, y) (a condition) ('sel', cond, a, b) ('zx', x) ('tr', x)
  ('ld', bytes, signed, addr) ('st'... is a statement) ('call', target, [args]) ('rv1',) ('ac', name, [args], result width)
A 32-bit value is thus a 64-bit one that happens to be a sign-extension, and every widening or narrowing is explicit in the
rendering: sx32(v) when a 32-bit local is read as 64 bits, `v as u32` the other way. The width of a local is the widest of the
values assigned to it, so a routine that never touches 64-bit values prints plain u32 code."""
import abi

M = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF
SELF = [None, None]      # the routine being rendered: its address and its register-file entry, so a call to itself is direct

NARROW = {"add", "sub", "mul", "shl", "shr", "sar", "mulhs", "mulhu", "divs", "divu", "rems", "remu"}
WIDE = {"dadd", "dsub", "dmul", "dshl", "dshr", "dsar", "dmulhs", "dmulhu", "ddivs", "ddivu", "drems", "dremu"}
POLY = {"and", "or", "xor"}
NEG = {"eq": "ne", "ne": "eq", "lts": "ges", "ges": "lts", "les": "gts", "gts": "les", "ltu": "geu", "geu": "ltu"}


def C(n):
    """A 32-bit constant: its low word, sign-extended."""
    n &= M
    return ("c", n | 0xFFFFFFFF00000000 if n >> 31 else n)


def CW(n):
    return ("c", n & M64)


def V(n):
    return ("c", 0) if n == "zero" else ("v", n)


def sgn(n):
    return n - (1 << 64) if n >> 63 else n


class Unsup(Exception):
    pass


def fits32(n):
    return n == C(n)[1]


def neg(c):
    return ("cmp", NEG[c[1]], c[2], c[3])


def cdiv(a, b):
    """Integer division rounding toward zero, as the hardware does."""
    q = abs(a) // abs(b)
    return -q if (a < 0) != (b < 0) else q


def fold(op, x, y):
    """The constant `op` gives on constants, or None. Narrow ops see the low words; a zero divisor is left alone."""
    if op in NARROW:
        a, b = x & M, y & M
        sa, sb = a - (1 << 32) if a >> 31 else a, b - (1 << 32) if b >> 31 else b
        f = {"add": lambda: a + b, "sub": lambda: a - b, "mul": lambda: a * b, "shl": lambda: a << (b & 31), "shr": lambda: a >> (b & 31),
             "sar": lambda: sa >> (b & 31), "mulhs": lambda: (sa * sb) >> 32, "mulhu": lambda: (a * b) >> 32}
        if b:
            f.update({"divs": lambda: cdiv(sa, sb), "divu": lambda: a // b, "remu": lambda: a % b, "rems": lambda: sa - sb * cdiv(sa, sb)})
        return C(f[op]())[1] if op in f else None
    if op in WIDE:
        a, b = x, y
        sa, sb = sgn(a), sgn(b)
        f = {"dadd": lambda: a + b, "dsub": lambda: a - b, "dmul": lambda: a * b, "dshl": lambda: a << (b & 63), "dshr": lambda: a >> (b & 63),
             "dsar": lambda: sa >> (b & 63), "dmulhs": lambda: (sa * sb) >> 64, "dmulhu": lambda: (a * b) >> 64}
        if b:
            f.update({"ddivs": lambda: cdiv(sa, sb), "ddivu": lambda: a // b, "dremu": lambda: a % b, "drems": lambda: sa - sb * cdiv(sa, sb)})
        return f[op]() & M64 if op in f else None
    return {"and": x & y, "or": x | y, "xor": x ^ y}[op]


def is_narrow(e):
    """Whether e is a 32-bit value by its own structure (a local's width is not known here)."""
    if e[0] == "c":
        return fits32(e[1])
    return e[0] in ("cmpv", "tr") or (e[0] == "b" and e[1] in NARROW) or (e[0] == "ld" and e[1] < 8) or (
        e[0] == "not" and is_narrow(e[1])) or (e[0] == "b" and e[1] in POLY and is_narrow(e[2]) and is_narrow(e[3]))


def simp(e):
    k = e[0]
    if k in ("c", "v", "rv1", "rf"):
        return e
    if k == "ld":
        return ("ld", e[1], e[2], simp(e[3]))
    if k == "call":
        return ("call", e[1] if isinstance(e[1], int) else simp(e[1]), [simp(a) for a in e[2]])
    if k == "ac":
        return unaligned_pair(e) if e[1] in UNALIGNED_PAIR else ("ac", e[1], [simp(a) for a in e[2]], e[3])
    if k == "not":
        x = simp(e[1])
        return ("c", ~x[1] & M64) if x[0] == "c" else ("not", x)
    if k == "zx":
        x = simp(e[1])
        return ("c", x[1] & M) if x[0] == "c" else ("zx", x)
    if k == "tr":
        x = simp(e[1])
        if x[0] == "c":
            return C(x[1])
        return x if is_narrow(x) else ("tr", x)
    if k == "sel":
        return ("sel", simp(e[1]), simp(e[2]), simp(e[3]))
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
        r = fold(op, x[1], y[1])
        if r is not None:
            return ("c", r)
    commutes = ("add", "or", "xor", "and", "dadd")
    if op in commutes and x[0] == "c" and y[0] != "c":
        x, y = y, x
    zero = C(0)
    if op in ("or", "xor", "dadd", "dsub", "dshl", "dshr", "dsar") and y == zero:
        return x
    if op in ("add", "sub", "shl", "shr", "sar") and y == zero:
        return simp(("tr", x))      # a 32-bit operation by nothing is the low word of x, sign-extended
    if op == "and" and y == ("c", M64):
        return x
    if op in ("add", "dadd") and x[0] == "b" and x[1] == op and x[3][0] == "c" and y[0] == "c":
        return simp(("b", op, x[2], ("c", x[3][1] + y[1])))
    if op == "sub" and y[0] == "c":
        return simp(("b", "add", x, C(-y[1])))
    if op == "dsub" and y[0] == "c":
        return simp(("b", "dadd", x, CW(-y[1])))
    if op == "shl" and y[0] == "c":
        return simp(("b", "mul", x, C(1 << (y[1] & 31))))
    if op == "mul" and x[0] == "c":
        x, y = y, x
    if op == "mul" and y[0] == "c":
        if x[0] == "b" and x[1] == "mul" and x[3][0] == "c":
            return simp(("b", "mul", x[2], C(x[3][1] * y[1])))
        if y[1] == 1:
            return x if is_narrow(x) else ("tr", x)
    if op == "add" and x[0] == "b" and x[1] == "mul" and x[3][0] == "c" and x[2] == y:      # x*c + x
        return simp(("b", "mul", y, C(x[3][1] + 1)))
    if op == "dshr" and y[0] == "c" and y[1] == 32 and x[0] == "b" and x[1] == "dshl" and x[3] == CW(32):     # (x << 32) >> 32 keeps the low word, unsigned
        return ("zx", x[2])
    if op == "dsar" and y[0] == "c" and y[1] == 32 and x[0] == "b" and x[1] == "dshl" and x[3] == CW(32):     # the same, signed: a 32-bit value
        return simp(("tr", x[2]))
    return ("b", op, x, y)


def expr_vars(e, acc=None):
    acc = set() if acc is None else acc
    k = e[0]
    if k == "v":
        acc.add(e[1])
    elif k in ("b", "cmpv", "cmp"):
        expr_vars(e[2], acc)
        expr_vars(e[3], acc)
    elif k in ("not", "zx", "tr"):
        expr_vars(e[1], acc)
    elif k == "sel":
        for x in e[1:]:
            expr_vars(x, acc)
    elif k == "ld":
        expr_vars(e[3], acc)
    elif k in ("call", "ac"):
        if k == "call" and not isinstance(e[1], int):
            expr_vars(e[1], acc)
        for a in e[2]:
            expr_vars(a, acc)
    return acc


def subst(e, var, val):
    k = e[0]
    if k == "v":
        return val if e[1] == var else e
    if k in ("c", "rv1", "rf"):
        return e
    if k in ("b", "cmpv", "cmp"):
        return (k, e[1], subst(e[2], var, val), subst(e[3], var, val))
    if k in ("not", "zx", "tr"):
        return (k, subst(e[1], var, val))
    if k == "sel":
        return ("sel", subst(e[1], var, val), subst(e[2], var, val), subst(e[3], var, val))
    if k == "ld":
        return ("ld", e[1], e[2], subst(e[3], var, val))
    if k == "call":
        return ("call", e[1] if isinstance(e[1], int) else subst(e[1], var, val), [subst(a, var, val) for a in e[2]])
    if k == "ac":
        return ("ac", e[1], [subst(a, var, val) for a in e[2]], e[3])
    raise ValueError("subst " + k)


def effectful(e):
    k = e[0]
    if k in ("ld", "call", "rv1", "rf", "ac"):
        return True
    if k in ("b", "cmpv", "cmp"):
        return effectful(e[2]) or effectful(e[3])
    if k in ("not", "zx", "tr"):
        return effectful(e[1])
    if k == "sel":
        return any(effectful(x) for x in e[1:])
    return False


# ---------------------------------------------------------------- widths and rendering
VW = {}          # width of each local, set by the renderer before it prints


def width(e):
    k = e[0]
    if k == "c":
        return 32 if fits32(e[1]) else 64
    if k == "v":
        return VW.get(e[1], 32)
    if k == "b":
        if e[1] in NARROW:
            return 32
        if e[1] in WIDE:
            return 64
        return max(width(e[2]), width(e[3]))
    if k == "not":
        return width(e[1])
    if k == "zx":
        return 64
    if k == "ld":
        return 64 if e[1] == 8 else 32
    if k in ("call", "rv1", "rf"):
        return abi.cur().word
    if k == "ac":
        return e[3] or 32
    if k == "sel":
        return max(width(e[2]), width(e[3]))
    return 32            # cmpv, tr


def num(n, w):
    """A constant as a literal of width w."""
    if w == 32:
        n &= M
        return "%d" % n if n < 10 else "%#x" % n
    n &= M64
    return "%d" % n if n < 10 else "%#x" % n


def has_wide_const(e):
    return isinstance(e, tuple) and (e[0] == "c" and not fits32(e[1] & M64) or any(has_wide_const(x) for x in e[1:] if isinstance(x, tuple)))


def address(e):
    """Rust text of a memory address: a register wide. A 32-bit build cannot reach a 64-bit one (xkphys), and cutting it would read elsewhere."""
    w = abi.cur().word
    if w == 32 and has_wide_const(e):
        raise Unsup("64-bit address in a 32-bit build")
    return rx(e, 0, w)


def rx(e, p=0, want=None):
    """Rust text of e as a value of `want` bits (its own width when None). p > 0: it will be a method receiver or operand."""
    nat = width(e)
    w = want or nat
    if e[0] == "c":
        # a narrow constant read as 64 bits is its sign-extension, which the canonical form already is
        return num(e[1], w)
    s = rx1(e, p if w == nat else 9)
    if w == nat:
        return s
    if w == 64:
        return "sx32(%s)" % rx1(e, 0)
    return "(%s as u32)" % rx1(e, 9)


def recv(v, w):
    """A method receiver of width w (a bare literal needs its type)."""
    return num(v[1], w) + ("u32" if w == 32 else "u64") if v[0] == "c" else rx(v, 9, w)


def acw(name):
    """The widths of an asm call's arguments: addresses are a register wide, the data of an unaligned access as wide as its name says."""
    if name.startswith("fpr_"):
        return (32, 64)
    if name[:2] in ("ll", "sc") and name[2:] in ("32", "64"):
        return abi.cur().word, int(name[2:])
    if name[:3] in ("lwl", "lwr", "swl", "swr", "ldl", "ldr", "sdl", "sdr"):
        return abi.cur().word, 64 if name[1] == "d" else 32
    return (abi.cur().word,) * 4 if name.startswith(("cache", "trap")) else (64,) * 4 if name.startswith(("dcp0_write", "dadd_ov", "dsub_ov")) else (32,) * 4


def rx1(e, p):
    k = e[0]
    if k == "rv1":
        return "ret_v1(g)"
    if k == "rf":
        return "g.r[%d]" % e[1] + (" as u32" if abi.cur().word == 32 else "")
    if k == "v":
        return e[1]
    if k == "not":
        w = width(e)
        return ("(!%s)" if p else "!%s") % rx(e[1], 9, w)
    if k == "zx":
        return "(%s as u64)" % rx(e[1], 9, 32)
    if k == "tr":
        return "(%s as u32)" % rx(e[1], 9, 64) if width(e[1]) == 64 else rx(e[1], p)
    if k == "ld":
        a = address(e[3])
        if e[1] == 8:
            return "ld64(%s)" % a
        c = {1: "ld8", 2: "ld16", 4: "ld32"}[e[1]] + "(" + a + ")"
        if e[2]:
            c += {1: " as i8 as i32 as u32", 2: " as i16 as i32 as u32", 4: ""}[e[1]]
        elif e[1] != 4:
            c += " as u32"
        return "(" + c + ")" if p and " as " in c else c
    if k == "call":
        w = abi.cur().word
        if e[1] == SELF[0]:
            return "callh(g, %s, &[%s])" % (SELF[1], ", ".join(rx(a, 0, w) for a in e[2]))
        t = "%#x" % e[1] if isinstance(e[1], int) else rx(e[1], 0, w)
        return "callg(g, %s, &[%s])" % (t, ", ".join(rx(a, 0, w) for a in e[2]))
    if k == "ac" and (e[1] in ("sp_get", "sp_set") or e[1].startswith("rfset::")):
        v = rx(e[2][0], 0, abi.cur().word)
        return "{ let t = %s; %s(g, t) }" % (v, e[1]) if "(g," in v else "%s(g, %s)" % (e[1], v)      # one borrow of g at a time
    if k == "ac":
        return "%s(%s)" % (e[1], ", ".join(rx(a, 0, w) for a, w in zip(e[2], acw(e[1]))))
    if k == "sel":
        w = width(e)
        both = e[2][0] == e[3][0] == "c"      # two bare literals take rustc's default type, i32
        val = lambda x: recv(x, w) if both else rx(x, 0, w)
        s = "if %s { %s } else { %s }" % (rx(e[1]), val(e[2]), val(e[3]))
        return "(%s)" % s if p else s
    if k == "cmpv":
        c = "(%s) as u32" % rx(("cmp", e[1], e[2], e[3]))
        return "(" + c + ")" if p else c
    if k == "cmp":
        op, x, y = e[1], e[2], e[3]
        w = 64 if 64 in (width(x), width(y)) else 32
        sym = {"eq": "==", "ne": "!=", "lts": "<", "ges": ">=", "les": "<=", "gts": ">", "ltu": "<", "geu": ">="}[op]
        if op in ("lts", "ges", "les", "gts"):
            it = "i%d" % w
            if x[0] == "c" and y[0] != "c":      # a literal with its top bit set does not fit the signed type: put the constant on the right
                op, x, y = {"lts": "gts", "gts": "lts", "ges": "les", "les": "ges"}[op], y, x
                sym = {"lts": "<", "ges": ">=", "les": "<=", "gts": ">"}[op]
            if y == C(0):
                return "(%s as %s) %s 0" % (rx(x, 9, w), it, sym)
            if y[0] == "c":
                return "(%s as %s) %s %d" % (rx(x, 9, w), it, sym, sgn(y[1]) if w == 64 else sgn(y[1] & M) if not y[1] >> 31 & 1 else (y[1] & M) - (1 << 32))
            return "(%s as %s) %s (%s as %s)" % (rx(x, 9, w), it, sym, rx(y, 9, w), it)
        if x[0] == "b" and x[1] == "and" and y == C(0) and op in ("ne", "eq"):
            return "%s %s 0" % (rx(x, 5), sym)
        return "%s %s %s" % (rx(x, 5, w), sym, rx(y, 5, w))
    op, x, y = e[1], e[2], e[3]
    if op in NARROW or op in WIDE:
        w = 32 if op in NARROW else 64
        d = op[1:] if op in WIDE else op
        sh = {"shl": "<<", "shr": ">>"}
        if d in ("add", "sub", "mul"):
            if d == "add" and y[0] == "c" and w == 32 and y[1] & M >= 0xFFFF0000:
                return "%s.wrapping_sub(%d)" % (recv(x, w), (1 << 32) - (y[1] & M))
            return "%s.wrapping_%s(%s)" % (recv(x, w), d, rx(y, 0, w))
        if d in sh:
            s = "%s %s %s" % (recv(x, w), sh[d], rx(y, 9, 32 if y[0] != "c" else w) if y[0] != "c" else str(y[1] & (w - 1)))
            return "(%s)" % s if p else s
        if d == "sar":
            it, ut = "i%d" % w, "u%d" % w
            xs = rx(x, 9, w) if x[0] != "c" else "(%d)" % (sgn(x[1]) if w == 64 else (x[1] & M) - (1 << 32) * (x[1] >> 31 & 1))
            c = "((%s as %s) >> %s) as %s" % (xs, it, rx(y, 9, 32), ut) if x[0] != "c" else "((%s) >> %s) as %s" % (xs, rx(y, 9, 32), ut)
            return "(" + c + ")" if p else c
        return "%s(%s, %s)" % (op, rx(x, 0, w), rx(y, 0, w))     # mulhs, divu, dmulhu: helpers of rt.rs
    w = width(e)
    sym = {"and": "&", "or": "|", "xor": "^"}[op]
    s = "%s %s %s" % (rx(x, 9, w), sym, rx(y, 9, w))
    return "(%s)" % s if p else s


UNALIGNED_PAIR = {"lwr": ("lwl", 3, 32), "lwl": ("lwr", -3, 32), "ldr": ("ldl", 7, 64), "ldl": ("ldr", -7, 64)}


def base_off(a):
    """An address as (base expression, constant offset)."""
    a = simp(a)
    if a[0] == "tr":
        a = a[1]
    if a[0] == "b" and a[1] in ("add", "dadd") and a[3][0] == "c":
        b, o = base_off(a[2])
        return b, o + sgn(a[3][1]) if a[3][1] >> 63 else o + (a[3][1] if a[1] == "dadd" or a[3][1] < 1 << 31 else a[3][1] - (1 << 32))
    return a, 0


def unaligned_pair(e):
    """An lwl/lwr (or ldl/ldr) pair at the two ends of one word loads all of it, whatever the register held: drop the old value."""
    name, args, w = e[1], [simp(a) for a in e[2]], e[3]
    other, d, _ = UNALIGNED_PAIR[name]
    inner = args[1]
    if inner[0] == "ac" and inner[1] == other and inner[2][1] != ("c", 0):
        (b0, o0), (b1, o1) = base_off(inner[2][0]), base_off(args[0])
        if b0 == b1 and o0 + d == o1:
            inner = ("ac", other, [inner[2][0], ("c", 0)], w)
    return ("ac", name, [args[0], inner], w)
