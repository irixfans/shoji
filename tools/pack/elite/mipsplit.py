"""A MIPS-aware transform to run before LZMA: each instruction word is cut into its fields and the fields of
one kind go into one stream, so each LZMA stream models one thing (opcodes, registers, offsets, call targets).

    streams = split(data, plan)          # {name: bytes}; data is a multiple of four bytes in big-endian word order
    data = join(streams, nwords, plan)   # the exact inverse for any input, code or not

Every 32-bit word is an R-type (opcode 0: rs, rt, rd, sa, funct), a J-type (opcodes 2 and 3: a 26-bit target) or
an I-type (everything else: rs, rt, a 16-bit immediate), so the cut covers all 32 bits and reverses for data that
is not code. A little-endian image is word-swapped first. `first` is the index of data's first word in the whole
image, which the absolute forms of branch and jump targets need.
"""
from dataclasses import dataclass

BRANCH_OPS = frozenset((4, 5, 6, 7, 20, 21, 22, 23))   # beq bne blez bgtz and the likely forms; REGIMM (1) too
LUI = 15
KINDS = ("br", "mem", "lui", "alu")


def kind16(op):
    """Which stream family the 16-bit immediate of an I-type word belongs to."""
    if op in BRANCH_OPS or op == 1:
        return "br"
    if op >= 32:
        return "mem"
    return "lui" if op == LUI else "alu"


@dataclass(frozen=True)
class Plan:
    """How the fields are grouped into streams. `regs`: "slots" puts rs, rt and rd (with sa) in three streams,
    "one" interleaves them in one, "head" in the opcode stream. `split16` sends the two bytes of each 16-bit field to separate streams.
    `jump` and `branch` are "abs" (target address) or "rel" (as the instruction encodes it). `merge16` lists the
    kinds of 16-bit field that share one stream."""
    regs: str = "slots"
    split16: bool = False
    jump: str = "abs"
    branch: str = "rel"
    merge16: tuple = ()


def stream16(plan, kind):
    return "imm" if kind in plan.merge16 else kind


def split(data, plan=Plan(), first=0, out=None):
    """The streams of `data` (a multiple of four bytes), appended to `out` when given."""
    out = {} if out is None else out
    o = lambda name: out.setdefault(name, bytearray())
    ops = o("op")
    one = plan.regs in ("one", "head")
    reg = o("op" if plan.regs == "head" else "reg") if one else None
    for i in range(len(data) // 4):
        w = int.from_bytes(data[4 * i:4 * i + 4], "big")
        op = w >> 26
        if op == 0:
            ops.append(64 + (w & 63))
            rs, rt, rd, sa = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31
            if one:
                reg.extend((rs, rt, rd, sa))
            else:
                o("rs").append(rs)
                o("rt").append(rt)
                o("rd").extend((rd, sa))
        elif op in (2, 3):
            ops.append(op)
            t = w & 0x3FFFFFF
            if plan.jump == "rel":
                t = (t - first - i) & 0x3FFFFFF
            o("jt").extend((t >> 24, (t >> 16) & 255, (t >> 8) & 255, t & 255))
        else:
            ops.append(op)
            rs, rt, imm = (w >> 21) & 31, (w >> 16) & 31, w & 0xFFFF
            if one:
                reg.extend((rs, rt))
            else:
                o("rs").append(rs)
                o("rt").append(rt)
            k = kind16(op)
            if k == "br" and plan.branch == "abs":
                imm = (imm + first + i + 1) & 0xFFFF
            s = stream16(plan, k)
            if plan.split16:
                o(s + "h").append(imm >> 8)
                o(s + "l").append(imm & 255)
            else:
                o(s).extend((imm >> 8, imm & 255))
    return out


class Cursor:
    """Read positions in each stream, kept across the runs of one image."""

    def __init__(self, streams):
        self.s, self.p = streams, {}

    def take(self, name):
        p = self.p.get(name, 0)
        self.p[name] = p + 1
        return self.s[name][p]


def join(streams, n, plan=Plan(), first=0, cur=None):
    """`n` words from `streams`, continuing at `cur`'s positions when given."""
    cur = cur or Cursor(streams)
    take = cur.take
    one = plan.regs in ("one", "head")
    reg = "op" if plan.regs == "head" else "reg"
    out = bytearray()
    for i in range(n):
        c = take("op")
        if c >= 64:
            if one:
                rs, rt, rd, sa = take(reg), take(reg), take(reg), take(reg)
            else:
                rs, rt, rd, sa = take("rs"), take("rt"), take("rd"), take("rd")
            w = rs << 21 | rt << 16 | rd << 11 | sa << 6 | (c - 64)
        elif c in (2, 3):
            t = take("jt") << 24 | take("jt") << 16 | take("jt") << 8 | take("jt")
            if plan.jump == "rel":
                t = (t + first + i) & 0x3FFFFFF
            w = c << 26 | t
        else:
            if one:
                rs, rt = take(reg), take(reg)
            else:
                rs, rt = take("rs"), take("rt")
            k = kind16(c)
            s = stream16(plan, k)
            if plan.split16:
                imm = take(s + "h") << 8 | take(s + "l")
            else:
                imm = take(s) << 8 | take(s)
            if k == "br" and plan.branch == "abs":
                imm = (imm - first - i - 1) & 0xFFFF
            w = c << 26 | rs << 21 | rt << 16 | imm
        out += w.to_bytes(4, "big")
    return bytes(out)


# ---- which words are code -------------------------------------------------------------------------------------------

SPECIAL_FUNCT = frozenset([0, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31]
                          + list(range(32, 40)) + [42, 43, 44, 45, 46, 47] + list(range(48, 56)) + [56, 58, 59, 60, 62, 63])
BAD_OPS = frozenset((28, 29, 30, 31, 59))


def plausible(w):
    """Could `w` be an R5000 or R10000 instruction? Rejects reserved opcodes and function codes, shifts and
    three-register operations with a field that must be zero, and words of four printable bytes."""
    op = w >> 26
    if op in BAD_OPS:
        return False
    if all(0x20 <= (w >> s & 255) <= 0x7E for s in (0, 8, 16, 24)):
        return False
    if op == 0:
        f = w & 63
        if f not in SPECIAL_FUNCT:
            return False
        rs, rt, rd, sa = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31
        if f in (0, 2, 3):
            return rs == 0
        if f == 8:
            return rt == 0 and rd == 0 and sa == 0
        if 32 <= f <= 47:
            return sa == 0
    return True


def code_runs(data, min_words=24, gap=1):
    """[(first word, end word, is_code)] tiling `data`. A code run has at least `min_words` words and no more than `gap`
    implausible words in a row."""
    n = len(data) // 4
    ok = [plausible(int.from_bytes(data[4 * i:4 * i + 4], "big")) for i in range(n)]
    found, i = [], 0
    while i < n:
        if not ok[i]:
            i += 1
            continue
        j, last = i, i
        while j < n and j - last <= gap:
            if ok[j]:
                last = j
            j += 1
        if last + 1 - i >= min_words:
            found.append((i, last + 1))
        i = last + 1
    runs, at = [], 0
    for a, b in found:
        if a > at:
            runs.append((at, a, False))
        runs.append((a, b, True))
        at = b
    if at < n:
        runs.append((at, n, False))
    return runs


def varint(v):
    out = bytearray()
    while v >= 128:
        out.append(v & 127 | 128)
        v >>= 7
    out.append(v)
    return bytes(out)


def run_table(runs):
    """Run lengths as varints, alternating non-code and code and starting with non-code (maybe 0)."""
    lens, want = [], False
    for a, b, code in runs:
        if code != want:
            lens.append(0)
            want = not want
        lens.append(b - a)
        want = not want
    return b"".join(varint(v) for v in lens)


def split_runs(data, runs, plan=Plan()):
    """(streams of the code runs, the other words in order)."""
    streams, raw = {}, bytearray()
    for a, b, is_code in runs:
        if is_code:
            split(data[4 * a:4 * b], plan, a, streams)
        else:
            raw += data[4 * a:4 * b]
    return streams, bytes(raw)


def join_runs(streams, raw, runs, plan=Plan()):
    cur, out, at = Cursor(streams), bytearray(), 0
    for a, b, is_code in runs:
        if is_code:
            out += join(streams, b - a, plan, a, cur)
        else:
            out += raw[at:at + 4 * (b - a)]
            at += 4 * (b - a)
    return bytes(out)


# ---- partial cut: words stay four bytes, only the chosen fields move out --------------------------------------------

def split_partial(data, take=("jt",), plan=Plan(), first=0, out=None):
    """`data` with the fields of kinds `take` ("jt" and the 16-bit kinds) cleared in place and moved to their own streams
    (`main` is the cleared words), in the plan's jump and branch forms."""
    out = {} if out is None else out
    main = out.setdefault("main", bytearray())
    for i in range(len(data) // 4):
        w = int.from_bytes(data[4 * i:4 * i + 4], "big")
        op = w >> 26
        if op in (2, 3):
            if "jt" in take:
                t = w & 0x3FFFFFF
                if plan.jump == "rel":
                    t = (t - first - i) & 0x3FFFFFF
                out.setdefault("jt", bytearray()).extend(t.to_bytes(4, "big"))
                w = op << 26
        elif op:
            k = kind16(op)
            if k in take:
                imm = w & 0xFFFF
                if k == "br" and plan.branch == "abs":
                    imm = (imm + first + i + 1) & 0xFFFF
                out.setdefault(k, bytearray()).extend(imm.to_bytes(2, "big"))
                w &= 0xFFFF0000
        main.extend(w.to_bytes(4, "big"))
    return out


def join_partial(streams, n, take=("jt",), plan=Plan(), first=0, cur=None):
    cur = cur or Cursor(streams)
    out = bytearray()
    for i in range(n):
        w = int.from_bytes(streams["main"][4 * i:4 * i + 4], "big")
        op = w >> 26
        if op in (2, 3):
            if "jt" in take:
                t = cur.take("jt") << 24 | cur.take("jt") << 16 | cur.take("jt") << 8 | cur.take("jt")
                if plan.jump == "rel":
                    t = (t + first + i) & 0x3FFFFFF
                w |= t
        elif op:
            k = kind16(op)
            if k in take:
                imm = cur.take(k) << 8 | cur.take(k)
                if k == "br" and plan.branch == "abs":
                    imm = (imm - first - i - 1) & 0xFFFF
                w |= imm
        out.extend(w.to_bytes(4, "big"))
    return bytes(out)



def split_partial_runs(data, runs, take=("jt",), plan=Plan()):
    """`split_partial` over the code runs only; the other words stay in `main` untouched."""
    out = {"main": bytearray()}
    for a, b, is_code in runs:
        if is_code:
            split_partial(data[4 * a:4 * b], take, plan, a, out)
        else:
            out["main"] += data[4 * a:4 * b]
    return out


def join_partial_runs(streams, runs, take=("jt",), plan=Plan()):
    cur, out, at = Cursor(streams), bytearray(), 0
    for a, b, is_code in runs:
        part = streams["main"][at:at + 4 * (b - a)]
        at += 4 * (b - a)
        out += join_partial({**streams, "main": part}, b - a, take, plan, a, cur) if is_code else part
    return bytes(out)
