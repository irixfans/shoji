"""Computed jumps: a `jr` through anything but ra, resolved from the instructions above it to a constant target, a switch table or
a return through a copy of ra. Addresses are canonical: an alias of the image (kseg0, kseg1, xkphys) maps to where the image loads."""
import abi
import mips

M = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF
U = ("u",)
ALL = frozenset(range(1, 32))
SAVED_REGS = frozenset({16, 17, 18, 19, 20, 21, 22, 23, 28, 29, 30})

# set from the image by lift_image; hand-assembled tests leave the defaults
CTX = {"canon": lambda a: a, "gp": None, "starts": []}


def set_image(img, starts):
    CTX["canon"] = img.canon
    CTX["gp"] = img.gp()
    CTX["starts"] = sorted(starts)


def reset():
    CTX.update({"canon": lambda a: a, "gp": None, "starts": []})


def wmask():
    return M64 if abi.cur().word == 64 else M


def s32(v):
    v &= M
    return v | 0xFFFFFFFF00000000 if v >> 31 else v


def rw(i):
    import restructure
    return restructure.insn_rw(i)


def writes(i):
    """General registers one instruction writes."""
    w = set(rw(i)[1])
    if i.name in ("jal", "jalr") or i.name in mips.LINK:
        w.add(31)
    w.discard(0)
    return w


def read_word(fetch, addr, width):
    """The big-endian word or doubleword at addr (canonical), or None outside the image."""
    a = CTX["canon"](addr)
    try:
        if width == 4:
            return fetch(a)
        return (fetch(a) << 32) | fetch(a + 4)
    except KeyError:
        return None


def home_lo(a, start):
    """Start of the map routine containing a: the window never reaches above it."""
    s = CTX["starts"]
    lo, hi = 0, len(s)
    while lo < hi:
        mid = (lo + hi) // 2
        if s[mid] <= a:
            lo = mid + 1
        else:
            hi = mid
    return s[lo - 1] if lo and a - s[lo - 1] < 0x10000 else start


def window(fetch, a, lo, n=64):
    win = {}
    for x in range(max(lo, a - 4 * n), a, 4):
        try:
            win[x] = mips.Insn(x, fetch(x))
        except KeyError:
            pass
    return win


# ---------------------------------------------------------------- symbolic values
# ('c', n) constant; ('in', reg) not defined in the window; ('add', a, b); ('shl', s, addr, reg) `reg` read at `addr`, scaled by 1<<s;
# ('ld', width, address); ('u',) unknown

def add(a, b):
    if a == U or b == U:
        return U
    if a[0] == "c" and b[0] == "c":
        return ("c", (a[1] + b[1]) & wmask())
    if a == ("c", 0):
        return b
    if b == ("c", 0):
        return a
    return ("add", a, b)


def evaluate(fetch, win, reg, before, lo, depth=0):
    W = wmask()
    if reg == 0:
        return ("c", 0)
    if reg == 28 and CTX["gp"] is not None:        # the image's global pointer is one constant for the whole run
        return ("c", CTX["gp"])
    if depth > 40:
        return U
    x = before - 4
    while x >= lo:
        i = win.get(x)
        if i is None:
            return U
        w = writes(i)
        if i.name in ("jal", "jalr"):
            w |= set(range(2, 16)) | {24, 25, 1}
        if reg in w:
            break
        x -= 4
    else:
        return ("in", reg)
    n = i.name
    ev = lambda r: evaluate(fetch, win, r, x, lo, depth + 1)
    wide = abi.cur().word == 64
    if n == "lui":
        return ("c", s32(i.uimm << 16) & W)
    if n in ("addiu", "addi"):
        a = ev(i.rs)
        return U if a == U else ("c", s32(a[1] + i.imm) & W) if a[0] == "c" else add(a, ("c", i.imm & W)) if not wide else U
    if n in ("daddiu", "daddi"):
        return add(ev(i.rs), ("c", i.imm & W))
    if n in ("addu", "add"):
        a, b = ev(i.rs), ev(i.rt)
        return ("c", s32(a[1] + b[1]) & W) if a[0] == b[0] == "c" else U if wide else add(a, b)
    if n in ("daddu", "dadd"):
        return add(ev(i.rs), ev(i.rt))
    if n in ("ori", "xori", "andi"):
        a = ev(i.rs)
        if a[0] == "c":
            return ("c", {"ori": a[1] | i.uimm, "xori": a[1] ^ i.uimm, "andi": a[1] & i.uimm}[n] & W)
        return a if n == "ori" and i.uimm == 0 else U
    if n in ("or", "and", "xor"):
        a, b = ev(i.rs), ev(i.rt)
        if a[0] == b[0] == "c":
            return ("c", {"or": a[1] | b[1], "and": a[1] & b[1], "xor": a[1] ^ b[1]}[n] & W)
        if n == "or" and a == ("c", 0):
            return b
        if n == "or" and b == ("c", 0):
            return a
        return U
    if n in ("sll", "dsll", "dsll32"):
        s = i.sa + (32 if n == "dsll32" else 0)
        a = ev(i.rt)
        if a[0] == "c":
            return ("c", (s32(a[1] << s) if n == "sll" else a[1] << s) & W)
        return ("shl", s, x, i.rt)
    if n == "bgezal" and reg == 31 and i.rs == 0:
        return ("c", (x + 8) & W)     # `bal` reads the program counter
    if n == "cop1" and i.rs in (0, 1):
        return ("hook",)        # a value another routine left in a floating-point register
    if n in ("lw", "lwu", "ld"):
        width = 8 if n == "ld" else 4
        a = add(ev(i.rs), ("c", i.imm & W))
        if a[0] == "c":
            v = read_word(fetch, a[1], width)
            if v is None:
                return U
            return ("c", (s32(v) if n == "lw" else v) & W)
        return ("ld", width, a) if a != U and n != "lwu" else U
    return U


def terms(e, out):
    if e[0] == "add":
        terms(e[1], out)
        terms(e[2], out)
    else:
        out.append(e)
    return out


def table_shape(node):
    """(base constant, scaled index, entry width) of a load through `const + index << log2(width)`, or None."""
    if node[0] != "ld":
        return None
    ts = terms(node[2], [])
    consts = [t for t in ts if t[0] == "c"]
    other = [t for t in ts if t[0] != "c"]
    if len(other) != 1 or other[0][0] != "shl" or 1 << other[0][1] != node[1]:
        return None
    return sum(c[1] for c in consts) & wmask(), other[0], node[1]


def code_table(fetch, node):
    """(base, scaled index, entries) of a jump to `const + index * 8` into a run of `jr ra` entries with a plain instruction in the
    delay slot (a register-number accessor), or None."""
    ts = terms(node, [])
    other = [t for t in ts if t[0] != "c"]
    if len(other) != 1 or other[0][0] != "shl" or other[0][1] != 3 or len(ts) < 2:
        return None
    base = sum(t[1] for t in ts if t[0] == "c") & wmask()
    out = []
    while len(out) < 512:
        t = CTX["canon"](base + 8 * len(out))
        try:
            e, d = mips.Insn(t, fetch(t)), mips.Insn(t + 4, fetch(t + 4))
        except KeyError:
            break
        if e.name != "jr" or e.rs != 31 or d.kind not in ("alu", "load", "store", "cp0", "fp"):
            break
        out.append(t)
    return (other[0], out) if out else None


def resolve(fetch, a, start):
    """What the `jr` at a (not through ra) is: ("const", canonical target), ("table", index register, targets, address of the
    shift that scales the index), ("indirect", None) for a jump to a code pointer from outside the routine, or None."""
    i = mips.Insn(a, fetch(a))
    lo = home_lo(a, start)
    win = window(fetch, a, lo)
    node = evaluate(fetch, win, i.rs, a, lo)
    if node[0] == "c":
        return ("const", CTX["canon"](node[1]))
    shape = table_shape(node)
    if not shape and (code := code_table(fetch, node)):
        (_, _, sx, idx), out = code
        return ("table", idx, out, sx)
    if not shape:
        if node[0] in ("in", "hook") or node[0] == "ld" and not any(t[0] == "shl" for t in terms(node[2], [])):
            return ("indirect", None)     # a code pointer from outside the routine: its caller, a hook register or a variable
        return None
    base, (_, s, sx, idx), width = shape
    guards = [(x, j.imm & wmask()) for x, j in win.items() if j.name == "sltiu" and j.rs == idx and x < sx and j.imm > 0]
    n = None
    if guards:
        g, n = max(guards)
        if any(idx in writes(j) for x, j in win.items() if g < x < sx):
            return None
    out = []
    while n is None or len(out) < n:
        v = read_word(fetch, base + width * len(out), width)
        if v is None:
            break
        t = CTX["canon"](s32(v) & wmask() if width == 4 and wmask() == M64 else v)
        if t & 3 or not lo - 0x1000 <= t < a + 0x10000 or is_data(fetch, t):
            if n is None:
                break
            return None
        out.append(t)
        if len(out) > 512:
            return None
    return ("table", idx, out, sx) if out and (n is None or len(out) == n) else None


def is_data(fetch, t):
    try:
        return mips.Insn(t, fetch(t)).name == "bad"
    except KeyError:
        return True


# ---------------------------------------------------------------- a return through a copy of ra
def copy_of(i):
    """(destination, source) of a register move, else None."""
    if i.name in ("or", "addu", "daddu") and i.rd and (i.rt == 0 or i.rs == 0):
        return i.rd, (i.rs if i.rt == 0 else i.rt)
    return None


def callee_writes(fetch, addr, sizes, memo):
    """Registers the routine at addr may write, through its callees too; all of them when it jumps through a register, leaves its range or recurses."""
    if addr in memo:
        return memo[addr]
    if addr not in sizes:
        return ALL
    memo[addr] = ALL        # a cycle: assume the worst
    end, w, body = addr + sizes[addr], set(), []
    seen, todo, hops = set(), [addr], set()
    while todo:        # the code reachable from the entry: a message or table after the last return is not part of it
        x = todo.pop()
        while x not in seen and addr <= x < end:
            seen.add(x)
            try:
                i = mips.Insn(x, fetch(x))
            except KeyError:
                return ALL
            body.append(i)
            if i.kind == "branch" or i.name in ("j", "jal", "jalr", "jr"):
                try:
                    body.append(mips.Insn(x + 4, fetch(x + 4)))
                except KeyError:
                    return ALL
                seen.add(x + 4)
                if i.kind == "branch":
                    todo.append(i.btarget())
                elif i.name == "j":
                    todo.append(i.target())
                elif i.name == "jr" and i.rs != 31:
                    r = resolve(fetch, x, addr)
                    if r and r[0] == "const" and addr <= r[1] < end:       # a hop to its own code, such as into the uncached alias
                        todo.append(r[1])
                        hops.add(x)
                if i.name in ("j", "jr") or i.name in ("beq", "beql") and i.rs == i.rt == 0:
                    break
                x += 8
            else:
                x += 4
    copies = {c[0] for i in body if (c := copy_of(i)) and c[1] == 31}      # a `jr` through one of these is this routine's return
    frame = next((-i.imm for i in body if i.name in ("addiu", "daddiu") and i.rt == 29 and i.rs == 29 and i.imm < 0), 0)
    for i in body:
        if not (i.name in ("lw", "ld") and i.rs == 29 and 0 <= i.imm < frame and i.rt in (16, 17, 18, 19, 20, 21, 22, 23, 28, 30, 31)):
            w |= writes(i)      # an epilogue's restore of a saved register leaves the caller's value there
        if i.name == "jalr" or i.name == "jr" and i.rs != 31 and i.rs not in copies and i.addr not in hops:
            return ALL
        if i.name in ("jal", "j") or i.kind == "branch":
            t = i.target() if i.name in ("jal", "j") else i.btarget()
            if i.name == "jal" or (i.name == "j" and not addr <= t < end):
                w |= callee_writes(fetch, t, sizes, memo)
            elif not addr <= t < end:
                return ALL
    memo[addr] = frozenset(w)
    return memo[addr]


def returns_through_copy(fetch, ins, start, edges, sizes, memo):
    """The `jr rX` in ins where rX holds ra's entry value on every path from start. A call keeps the copy unless its callee may write the register;
    a call through a register keeps only the callee-saved ones."""
    IN = {start: frozenset({31})}
    work = [start]

    def alias_of(i, s):
        """`and` with a mask of the low 29 bits and `or` with a segment base only change which alias of an address a register holds."""
        if i.name not in ("and", "or") or not i.rd:
            return None
        src, other = (i.rs, i.rt) if i.rs in s else (i.rt, i.rs) if i.rt in s else (None, None)
        if src is None:
            return None
        v = evaluate(fetch, ins, other, i.addr, start)
        keep = 0x1FFFFFFF
        return v[0] == "c" and (v[1] & keep == keep if i.name == "and" else v[1] & keep == 0)

    def step(i, s):
        c = copy_of(i)
        if c:
            return (s | {c[0]}) if c[1] in s else (s - {c[0]})
        if alias_of(i, s):
            return s | {i.rd}
        return s - writes(i)

    def call_out(i, s):
        if i.name == "jalr":
            return (s & SAVED_REGS) - {31}
        t = i.target()
        return (s - callee_writes(fetch, t, sizes, memo)) - {31}

    def push(t, s):
        if t not in ins:
            return
        new = s if t not in IN else IN[t] & s
        if IN.get(t) != new:
            IN[t] = new
            work.append(t)
    while work:
        a = work.pop()
        i, s = ins[a], IN[a]
        d = ins.get(a + 4)
        if i.kind == "branch":
            taken = step(d, s)
            push(i.btarget(), taken)
            push(a + 8, s if i.name in mips.LIKELY else taken)
        elif i.name == "j":
            push(i.target(), step(d, s))
        elif i.name in ("jal", "jalr"):
            push(a + 8, call_out(i, step(d, s)))
        elif i.name == "jr":
            for t in edges.get(a, ()):
                push(t, step(d, s))
        elif i.name == "eret":
            pass
        else:
            push(a + 4, step(i, s))
    return {a for a, i in ins.items() if i.name == "jr" and i.rs != 31 and i.rs in IN.get(a, ())}


def find_gp(img):
    """The constant the image's code loads into gp: the most common value of a `daddiu gp, gp, x` chain."""
    import collections
    abi.use(img.abi)
    seen, count = CTX["gp"], collections.Counter()
    CTX["gp"] = None
    for lo, hi, _ in img.chunks:
        for a in range(lo, hi - 4, 4):
            w = img.word(a)
            nxt = img.word(a + 4)
            more = nxt >> 26 in (25, 0) and (nxt >> 16) & 31 == 28 and (nxt >> 21) & 31 in (0, 28)     # dsll gp, gp, n or daddiu gp, gp, n follows
            if w >> 26 == 25 and (w >> 21) & 31 == 28 and (w >> 16) & 31 == 28 and not more:
                win = window(img.word, a + 4, a - 64, 16)
                v = evaluate(img.word, win, 28, a + 4, a - 64)
                if v[0] == "c":
                    count[v[1]] += 1
    CTX["gp"] = seen
    return count.most_common(1)[0][0] if count else None
