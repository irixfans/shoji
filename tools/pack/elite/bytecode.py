"""A compact, byte-order-neutral encoding of the MIPS integer subset, and the reference decoder for it.

An op is an opcode byte and the operands of its shape, bit-packed from the top and padded to a byte. A shape is a
mnemonic, how each register field is spelled (explicit, zero, sp, ra, or equal to the field before it), an immediate
width and, for a branch or jump, whether its delay slot was a nop and so has no op. Any other delay slot is the op that
follows. Branch offsets count bytes of bytecode from the end of the branch op. A `jal` or `j` names an entry of the call
table. The shape table maps an opcode byte to its shape, so an interpreter decodes by table.
"""
import heapq
from collections import Counter, defaultdict, namedtuple

import mips

SP, RA = 29, 31
CLASSES = [  # (mnemonics, register fields in operand order, has an immediate field)
    (mips.R3, ("rd", "rs", "rt"), False),
    (mips.SHV, ("rd", "rt", "rs"), False),
    (mips.SH, ("rd", "rt"), True),                # the immediate is the shift amount
    (mips.MD, ("rs", "rt"), False),
    (mips.MF, ("rd",), False),
    (mips.MT, ("rs",), False),
    (mips.IMMS + mips.IMMU + list(mips.MEMSIZE), ("rt", "rs"), True),
    (["lui"], ("rt",), True),
    (mips.BR2, ("rs", "rt"), True),
    (mips.BR1, ("rs",), True),
    (mips.JUMPS, (), True),
    (["jr"], (), False),
    (["jalr"], ("rd", "rs"), False),
]
MEM_ORDER = "lb lbu sb lh lhu sh lw lwu sw lwl lwr swl swr ld sd ldl ldr sdl sdr".split()
MNEMONICS = []
for _k, (_ms, _f, _i) in enumerate(CLASSES):
    MNEMONICS += mips.IMMS + mips.IMMU + MEM_ORDER if _k == 6 else _ms
CLASS_OF = {m: k for k, (ms, _, _) in enumerate(CLASSES) for m in ms}
REGS = {m: CLASSES[CLASS_OF[m]][1] for m in MNEMONICS}
HAS_IMM = {m: CLASSES[CLASS_OF[m]][2] for m in MNEMONICS}
MODES = "x0saq"                                 # explicit, zero, sp, ra, same as the previous register field
IMPLICIT = {"0": 0, "s": SP, "a": RA}
Op = namedtuple("Op", "ins nslot label")        # label: index of the op a branch goes to, else None
Shape = namedtuple("Shape", "mn modes w nslot")
Image = namedtuple("Image", "blob table calls starts")   # starts: [(address, offset in blob)]


class Unsupported(Exception):
    pass


def widths(pack):
    return (0, 3, 4, 6, 8, 11, 12, 14, 16) if pack == "bits" else (0, 8, 16)


def to_ops(words, base):
    """The ops of one function loaded at `base`: delay-slot nops folded into their branch, other nops dropped."""
    n = len(words)
    ops, at, i, fix = [], [None] * (n + 1), 0, []
    while i < n:
        w = words[i]
        ins = mips.decode(w)
        if ins is None:
            raise Unsupported("word")
        at[i] = len(ops)
        if w == 0:
            i += 1
            continue
        if ins.mn not in mips.CTRL:
            ops.append(Op(ins, False, None))
            i += 1
            continue
        if ins.mn == "jr" and ins.rs != RA:
            raise Unsupported("jr")
        slot = words[i + 1] if i + 1 < n else None
        sins = None if slot is None else mips.decode(slot)
        if sins is None or sins.mn in mips.CTRL:
            raise Unsupported("slot")
        label = None
        if ins.mn in mips.BRANCHES:
            label = i + 1 + ins.imm
        elif ins.mn == "j":
            t = ((base & 0xF0000000 | ins.imm << 2) - base) // 4
            if 0 <= t < n:
                label, ins = t, mips.Ins("beq", 0, 0, 0, 0, 0)
        if label is not None:
            if not 0 <= label < n:
                raise Unsupported("branch out")
            fix.append(len(ops))
        ops.append(Op(ins, slot == 0, label))
        at[i + 1] = len(ops)
        if slot != 0:
            ops.append(Op(sins, False, None))
        i += 2
    at[n] = len(ops)
    if not ops:
        raise Unsupported("empty")
    for k in fix:
        ops[k] = ops[k]._replace(label=at[ops[k].label])
    return ops


def enc(v, w, signed):
    if w == 0:
        return 0 if v == 0 else None
    if signed:
        return v & ((1 << w) - 1) if -(1 << (w - 1)) <= v < (1 << (w - 1)) else None
    return v if 0 <= v < (1 << w) else None


def is_signed(mn):
    return mn in mips.BRANCHES or not (mn in mips.JUMPS or mn in mips.IMMU or mn in mips.SH or mn == "lui")


def imm_field(ins, w, disp):
    """What a shape of width `w` stores for the immediate of `ins`, or None when it does not fit."""
    mn = ins.mn
    if mn in mips.SH:
        return ins.sa
    v = disp if mn in mips.BRANCHES else ins.imm
    if w == 16 and mn not in mips.BRANCHES:
        return v & 0xFFFF
    if mn in mips.MEMSIZE:
        if v % mips.MEMSIZE[mn]:
            return None
        v //= mips.MEMSIZE[mn]
    return enc(v, w, is_signed(mn))


def dec_imm(mn, w, f):
    """The value a stored field means: the inverse of imm_field."""
    if w == 0:
        return 0
    if mn in mips.SH:
        return f
    if w == 16 and mn not in mips.BRANCHES:
        return mips.sx16(f) if is_signed(mn) else f
    if is_signed(mn) and f >> (w - 1):
        f -= 1 << w
    return f * mips.MEMSIZE[mn] if mn in mips.MEMSIZE else f


def candidates(op, disp, mode):
    """Every (shape, immediate field) that spells `op`, with `disp` bytes for a branch."""
    ins = op.ins
    spell, prev = [], None
    for f in REGS[ins.mn]:
        v = getattr(ins, f)
        spell.append(["x"] + [m for m, iv in IMPLICIT.items() if iv == v] + (["q"] if prev == v and prev is not None else []))
        prev = v
    combos = [()]
    for ms in spell:
        combos = [c + (m,) for c in combos for m in ms]
    ws = (5,) if ins.mn in mips.SH else widths(mode) if HAS_IMM[ins.mn] else (0,)
    out = []
    for c in combos:
        for w in ws:
            iv = imm_field(ins, w, disp) if HAS_IMM[ins.mn] else 0
            if iv is not None:
                out.append((Shape(ins.mn, c, w, op.nslot), iv))
    return out


def size_bytes(sh):
    return 1 + (5 * sum(m == "x" for m in sh.modes) + sh.w + 7) // 8


def general(sh):
    return all(m == "x" for m in sh.modes) and sh.w == (5 if sh.mn in mips.SH else 16 if HAS_IMM[sh.mn] else 0)


def pick_table(allcands, limit=255):
    """The shapes to give opcodes: the general form of every mnemonic in use, then greedily the shapes that save the most bytes."""
    keep = {s for cands in allcands for s, _ in cands if general(s)}
    by, cur = defaultdict(list), []
    for k, cands in enumerate(allcands):
        cur.append(min(size_bytes(s) for s, _ in cands if s in keep))
        for s, _ in cands:
            by[s].append(k)

    def gain(s):
        c = size_bytes(s)
        return sum(max(0, cur[k] - c) for k in by[s])
    heap = [(-gain(s), n, s) for n, s in enumerate(sorted(s for s in by if s not in keep))]
    heapq.heapify(heap)
    while len(keep) < limit and heap:
        _, n, s = heapq.heappop(heap)
        g = gain(s)
        if g <= 0:
            continue
        if heap and g < -heap[0][0]:
            heapq.heappush(heap, (-g, n, s))
            continue
        keep.add(s)
        for k in by[s]:
            cur[k] = min(cur[k], size_bytes(s))
    return sorted(keep, key=lambda s: (MNEMONICS.index(s.mn), s.nslot, s.modes, s.w))


def pack_op(sh, opcode, vals, iv):
    """Opcode byte then the explicit fields, then the immediate, packed from the top."""
    v, n = opcode, 8
    for f, m in zip(REGS[sh.mn], sh.modes):
        if m == "x":
            v, n = (v << 5) | vals[f], n + 5
    if sh.w:
        v, n = (v << sh.w) | iv, n + sh.w
    pad = -n % 8
    return (v << pad).to_bytes((n + pad) // 8, "big")


def encode_functions(funcs, mode="bits"):
    """Encode [(base address, [words])]. Returns (Image of the functions that convert, [(index, reason)] of the others,
    the indexes that converted, in the image's order)."""
    done, skipped = [], []
    for k, (base, words) in enumerate(funcs):
        try:
            done.append((k, base, to_ops(words, base)))
        except Unsupported as e:
            skipped.append((k, str(e)))
    freq = Counter(o.ins.imm for _, _, ops in done for o in ops if o.ins.mn in mips.JUMPS)
    calls = [t for t, _ in sorted(freq.items(), key=lambda kv: (-kv[1], kv[0]))]
    cidx = {t: i for i, t in enumerate(calls)}
    flat = []        # (function slot, Op with call targets as call-table indexes)
    first = {}
    for fi, (_, _, ops) in enumerate(done):
        first[fi] = len(flat)
        for o in ops:
            flat.append((fi, o._replace(ins=o.ins._replace(imm=cidx[o.ins.imm])) if o.ins.mn in mips.JUMPS else o))
    sizes = [3] * len(flat)
    minw = [0] * len(flat)
    for _ in range(40):
        offs, at = [], 0
        for s in sizes:
            offs.append(at)
            at += s
        allc = []
        for n, (fi, o) in enumerate(flat):
            disp = offs[first[fi] + o.label] - (offs[n] + sizes[n]) if o.label is not None else 0
            allc.append([c for c in candidates(o, disp, mode) if c[0].w >= minw[n]])
        table = pick_table(allc)
        tset = set(table)
        chosen = [min((c for c in cs if c[0] in tset), key=lambda c: (size_bytes(c[0]), c[0].w)) for cs in allc]
        new = [size_bytes(sh) for sh, _ in chosen]
        offs2, at = [], 0
        for s in new:
            offs2.append(at)
            at += s
        widen = False
        for n, (fi, o) in enumerate(flat):
            if o.label is None:
                continue
            real = offs2[first[fi] + o.label] - (offs2[n] + new[n])
            sh = chosen[n][0]
            if enc(real, sh.w, True) is None:
                minw[n] = min(w for w in widths(mode) if w > sh.w and enc(real, w, True) is not None)
                widen = True
        done_ = not widen and new == sizes
        sizes = new
        if done_:
            break
    else:
        raise RuntimeError("branch offsets did not settle")
    ocode = {s: i for i, s in enumerate(table)}
    out, starts = bytearray(), []
    for n, (fi, o) in enumerate(flat):
        if n == first[fi]:
            starts.append((done[fi][1], len(out)))
        sh, iv = chosen[n]
        if o.label is not None:
            iv = enc(offs2[first[fi] + o.label] - (offs2[n] + sizes[n]), sh.w, True)
        out += pack_op(sh, ocode[sh], {f: getattr(o.ins, f) for f in ("rd", "rs", "rt")}, iv)
    return Image(bytes(out), table, calls, starts), skipped, [d[0] for d in done]


def read_op(img, pos):
    """(shape, register values, immediate field, end of op) of the op at `pos`."""
    sh = img.table[img.blob[pos]]
    v = int.from_bytes(img.blob[pos + 1:pos + 9].ljust(8, b"\0"), "big")
    left, vals, prev = 64, {}, None
    for f, m in zip(REGS[sh.mn], sh.modes):
        if m == "x":
            left -= 5
            x = (v >> left) & 31
        else:
            x = prev if m == "q" else IMPLICIT[m]
        vals[f], prev = x, x
    iv = 0
    if sh.w:
        left -= sh.w
        iv = (v >> left) & ((1 << sh.w) - 1)
    return sh, vals, iv, pos + 1 + (64 - left + 7) // 8


def decode_image(img):
    """[(address, [words])] of every function in the image: nops dropped, every other word as it was."""
    ends = [o for _, o in img.starts[1:]] + [len(img.blob)]
    out = []
    for (addr, off), end in zip(img.starts, ends):
        ops, pos = [], off
        while pos < end:
            sh, vals, iv, nxt = read_op(img, pos)
            ops.append((pos, sh, vals, iv, nxt))
            pos = nxt
        wi, n = {}, 0
        for pos, sh, _, _, _ in ops:
            wi[pos] = n
            n += 2 if sh.nslot else 1
        words = [0] * n
        for pos, sh, vals, iv, nxt in ops:
            mn, f = sh.mn, dec_imm(sh.mn, sh.w, iv)
            ins = mips.Ins(mn, vals.get("rs", RA if mn == "jr" else 0), vals.get("rt", 0), vals.get("rd", 0), 0, 0)
            if mn in mips.SH:
                ins = ins._replace(sa=f)
            elif mn in mips.BRANCHES:
                ins = ins._replace(imm=wi[nxt + f] - (wi[pos] + 1))
            elif mn in mips.JUMPS:
                ins = ins._replace(imm=img.calls[f])
            elif HAS_IMM[mn]:
                ins = ins._replace(imm=f)
            words[wi[pos]] = mips.encode(ins)
        out.append((addr, words))
    return out


def shape_bytes(table):
    """The interpreter's shape table: per opcode, mnemonic, class and nslot, width, modes as a base-5 number."""
    out = bytearray()
    for sh in table:
        code = sum(MODES.index(m) * 5 ** k for k, m in enumerate(sh.modes))
        out += bytes((MNEMONICS.index(sh.mn), CLASS_OF[sh.mn] << 1 | sh.nslot, sh.w, code))
    return bytes(out)


def call_table(img, native):
    """The interpreter's call table: per entry a 32-bit word, bit 31 set and the blob offset when the target is a converted
    function, else the word target of the `jal` as it was. `native` is the address base the word targets are relative to."""
    at = {addr: off for addr, off in img.starts}
    out = []
    for t in img.calls:
        addr = (native & 0xF0000000) | (t << 2)
        out.append(0x80000000 | at[addr] if addr in at else t)
    return out
