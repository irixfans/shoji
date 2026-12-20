#!/usr/bin/env python3
"""Classify the bytes of a CPU PROM payload that are not our code, and list the code pointers among them.

    datamap.py generate PAYLOAD FUNCTIONS.txt [SUBSYSTEMS.tsv] [--elf ELF --gp OFFSET [--indexed[=BASE,...]]] > data.txt
    datamap.py check PAYLOAD data.txt [ELF]      the map covers the payload and rebuilds every non-code byte of it; with
                                                 our ELF, each table is `dead` (unread by our code) or `live` (every
                                                 label it needs is a symbol of the ELF)
    datamap.py build PAYLOAD data.txt OUT [--drop KIND,...]
                                                 the data at SGI's layout, relocations resolved to SGI's addresses
    datamap.py report data.txt                   counts per kind and per relocation class

PAYLOAD is promkit's unpacked CPU PROM segment (IP27 6.156 or IP35 6.210) and FUNCTIONS.txt the rebuild's function
list. The map holds only offsets, kinds and lengths, so it carries no SGI bytes; `build` reads the bytes from the
user's payload. It depends on the payload and the function list, not on how much is rebuilt: a function SGI's list has
is code whether or not a rebuild replaces it yet. Every byte of the payload gets one kind:

  code     a function of the list; a free link places ours, so these bytes are not data
  hdr      the base I/O monitor's 4 KiB container header
  gzip     the monitor's gzip stream
  ptr      a table of 64-bit pointers (high half 0xc0000000), null entries included
  str      NUL-terminated text
  zero     zero fill
  tab      the rest: records and numeric tables

A `jump OFFSET TARGET` line marks a `j` word in the vector area (below `VECTOR_AREA`, in a non-code span) whose target is a
function: the vector table's words are instructions, which no pointer scan sees, and a free link rewrites each from its
target's new address.

A code pointer is a pointer into a function's range. A free link places code anywhere, so each one is a
`reloc OFFSET WIDTH TARGET` line: WIDTH 8 for a 64-bit pointer and 4 for a 32-bit flash address, TARGET `fn_<offset>`
with a `+0xN` addend when it points inside the function (a switch label: our rebuilt code has no such label).
A code pointer inside a function is a switch label or a callback entry our rebuilt code may not have. The pointers at
consecutive doublewords into one function (or, when the run comes back to a function of the table after a short
excursion, several) form a `table`. `generate --elf` reads our ELF and marks each table `live` when our code, a gp slot
it loads or our data can address any byte of it or the first pointer of the run of consecutive code pointers holding it (an
operations vector, such as a console's), else `dead`: a dead table is never read, so a free link leaves it as
SGI's bytes. A live table needs a symbol `rb_fn_<offset>_at_<addend in hex>` in our code for each inner pointer
(`rb_fn_3ab78_at_c` for `fn_3ab78+0xc`), which the link relocates the pointer to. `--gp` is the flash offset the PROM's
global pointer holds, so a load through it resolves to the slot's value. `--indexed[=BASE,...]` (a `scan indexed [BASE ...]` line in the map)
also counts the span a bounded index can reach from a constant base, from the named bases (flash offsets in hex) or all.
`build` writes 64-bit pointers as 0xc0000000 and the flash window address, as SGI's data holds them, in SGI's byte order.
"""
import bisect
import hashlib
import re
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import baseio  # noqa: E402

WINDOW = 0x1FC00000             # the flash through the boot window; a pointer's low half is WINDOW plus the offset
PTR_HI = 0xC0000000
KINDS = ("code", "hdr", "gzip", "ptr", "str", "zero", "tab")
ZERO_RUN = 16                   # a shorter run of zeros belongs to the table or text before it
TEXT = set(range(0x20, 0x7F)) | {7, 8, 9, 10, 13, 27}
MIN_TEXT = 4
# the SPECIAL functions with no register result (jr, syscall, break, sync, mthi, mtlo, mult, div, traps), and the opcodes
# that write none (REGIMM, j, branches, stores, cache, FP loads and stores, cop1x)
VECTOR_AREA = {"ip27": 0x800, "ip35": 0x420}   # where a `j` word of the vector table can sit
EXCURSION = 20                # the most pointers of another function that a table absorbs between two runs of its own (the IP35's code-character table has 19 defaults in a row)
NO_DEST = {0x08, 0x0C, 0x0D, 0x0F, 0x11, 0x13, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x36}
NO_DEST_OPS = {0x01, 0x02, 0x04, 0x05, 0x06, 0x07, 0x14, 0x15, 0x16, 0x17, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F,
               0x31, 0x35, 0x39, 0x3D, 0x13}


def read_functions(path):
    """[(offset, size, name)] of functions.txt."""
    out = []
    for line in Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, name = line.split()
            out.append((int(off, 16), int(size, 16), name))
    return sorted(out)


def data_functions(funcs, tsv=""):
    """Offsets of the function-list entries that are data: `data_` names, and rows of subsystems.tsv that say so."""
    out = {off for off, _, name in funcs if name.startswith("data_")}
    for line in tsv.splitlines():
        f = line.split("\t")
        if len(f) >= 4 and not line.startswith("#") and "data and not code" in f[3]:
            out.add(int(f[0], 16))
    return out


def monitor(payload):
    """(header offset, stream offset, stream length) of the base I/O container, or None when the payload has none."""
    try:
        h = baseio.header_at(payload)
    except SystemExit:
        return None
    _, at, stream, _ = baseio.segment(payload, h)
    return h, at, len(stream)


def classify(payload, funcs, datafns, mon, vector_end=0):
    """(spans, relocs, jumps): spans are (offset, length, kind) covering the payload, relocs (offset, width, function,
    addend), jumps (offset, function, addend) of the `j` words below `vector_end` in non-code bytes."""
    n = len(payload)
    lab = bytearray(n)
    starts = [f[0] for f in funcs]
    for off, size, _ in funcs:
        if off not in datafns:
            lab[off:off + size] = b"c" * size
    if mon:
        h, at, ln = mon
        lab[h:at] = b"h" * (at - h)
        lab[at:at + ln] = b"g" * ln

    def target(value):
        t = value - WINDOW
        i = bisect.bisect_right(starts, t) - 1
        if 0 <= t < n and i >= 0 and funcs[i][0] not in datafns and t < funcs[i][0] + funcs[i][1]:
            return funcs[i][2], t - funcs[i][0]

    relocs = []
    for o in range(0, n - 7, 8):
        hi, lo = struct.unpack_from(">II", payload, o)
        if hi == PTR_HI and lab[o:o + 8] == bytes(8):
            lab[o:o + 8] = b"p" * 8
            if t := target(lo):
                relocs.append((o, 8, *t))
    i = 0
    while i < n:
        if lab[i] or payload[i] not in TEXT:
            i += 1
            continue
        j = i
        while j < n and not lab[j] and payload[j] in TEXT:
            j += 1
        if j - i >= MIN_TEXT and j < n and not lab[j] and payload[j] == 0:
            j += 1
            lab[i:j] = b"s" * (j - i)
        i = j
    # a 32-bit flash address in a record: whole word kept in one span so a reloc never straddles two
    for o in range(0, n - 3, 4):
        if lab[o:o + 4] == bytes(4) and (t := target(struct.unpack_from(">I", payload, o)[0])):
            lab[o:o + 4] = b"t" * 4
            relocs.append((o, 4, *t))
    for o in range(n):
        if not lab[o]:
            lab[o] = ord("z") if payload[o] == 0 else ord("t")
    jumps = []
    for o in range(0, min(vector_end, n - 3), 4):
        w = struct.unpack_from(">I", payload, o)[0]
        if w >> 26 == 2 and lab[o] != ord("c") and (t := target(WINDOW - (WINDOW & 0x0FFFFFFF) + ((w & 0x3FFFFFF) << 2))):
            jumps.append((o, *t))
    return merge(runs(lab, n)), sorted(relocs), jumps


def runs(lab, n):
    out, i = [], 0
    while i < n:
        j = i
        while j < n and lab[j] == lab[i]:
            j += 1
        out.append([i, j - i, chr(lab[i])])
        i = j
    return out


def merge(rs):
    """Fold short zero runs into the table or text before them, join equal neighbours, and name the kinds."""
    names = {"c": "code", "h": "hdr", "g": "gzip", "p": "ptr", "s": "str", "z": "zero", "t": "tab"}
    out = []
    for off, ln, k in rs:
        if k == "z" and ln < ZERO_RUN and out and out[-1][2] in "spt":
            k = out[-1][2]
        if out and out[-1][2] == k:
            out[-1][1] += ln
        else:
            out.append([off, ln, k])
    return [(off, ln, names[k]) for off, ln, k in out]


def tables(relocs):
    """[[reloc, ...]] the switch tables among the 8-byte pointers, each holding at least one pointer inside a function.
    A run is consecutive doublewords into one function; a run of up to EXCURSION pointers into another function between
    two runs of a table's functions belongs to the table (SGI's error dispatcher keeps its cases and its default in two functions)."""
    runs = []
    for r in sorted(relocs):
        if r[1] == 8 and runs and runs[-1][-1][1] == 8 and r[0] == runs[-1][-1][0] + 8 and r[2] == runs[-1][-1][2]:
            runs[-1].append(r)
        else:
            runs.append([r])
    out, i = [], 0
    while i < len(runs):
        t = list(runs[i])
        i += 1
        while i + 1 < len(runs) and all(x[0][1] == 8 for x in runs[i - 1:i + 2]) and runs[i][0][0] == t[-1][0] + 8 \
                and runs[i + 1][0][0] == runs[i][-1][0] + 8 and runs[i + 1][0][2] in {r[2] for r in t} \
                and len(runs[i]) <= EXCURSION:
            t += runs[i] + runs[i + 1]
            i += 2
        if any(r[3] for r in t):
            out.append(t)
    return out


def label_name(function, addend):
    """The symbol our code gives a label `addend` bytes into SGI's function."""
    return "rb_%s_at_%x" % (function, addend)


def elf_image(elf):
    """(byte order, [(address, bytes)] of executable sections, [(address, bytes)] of other loaded ones, {symbol: address})."""
    if elf[:4] != b"\x7fELF" or elf[4] != 2 or elf[5] not in (1, 2):
        raise SystemExit("datamap: not a 64-bit ELF file")
    o = "<" if elf[5] == 1 else ">"
    shoff, = struct.unpack_from(o + "Q", elf, 0x28)
    shentsize, shnum = struct.unpack_from(o + "HH", elf, 0x3A)
    hdrs = [struct.unpack_from(o + "IIQQQQI", elf, shoff + i * shentsize) for i in range(shnum)]
    code, data, syms = [], [], {}
    for _, typ, flags, addr, off, size, link in hdrs:
        if typ == 1 and flags & 2 and size:
            (code if flags & 4 else data).append((addr, elf[off:off + size]))
        elif typ == 2:
            stroff = hdrs[link][4]
            for i in range(size // 24):
                name, _, _, _, value, _ = struct.unpack_from(o + "IBBHQQ", elf, off + i * 24)
                syms.setdefault(elf[stroff + name:elf.index(b"\0", stroff + name)].decode(), value)
    return o, code, data, syms


def code_refs(image, payload, gp_offset, indexed=False):
    """The flash offsets inside the payload that our ELF can address: a constant a register holds (built with lui, ori,
    addiu, daddiu, shifts, or, and, addu, daddu, add and dadd), the address of a load or store through such a register or $gp, the value a
    `ld` from SGI's data reads (a gp slot), and the address words in our own data. One linear scan with no state kept
    across a branch: it sees a constant where it is made, not where it is used. With `indexed`, a constant added to an
    index that a `sltiu` bounded (shifted left to a byte offset) addresses the whole span: a switch whose other entries are
    function starts holds its only inside pointer away from the table's base, which is the address the code loads.
    `indexed` is True (every base) or the flash offsets of the bases it applies to."""
    order, code, data, _ = image
    n = len(payload)
    mask = (1 << 64) - 1
    refs = set()

    def flash(v):
        hi, lo = (v & mask) >> 32, v & 0xFFFFFFFF
        t = lo - WINDOW if hi == PTR_HI else (lo & 0x1FFFFFFF) - WINDOW if hi in (0, 0xFFFFFFFF) else -1
        return t if 0 <= t < n else -1

    def note(v):
        if flash(v) >= 0:
            refs.add(flash(v))

    def sx(v, bits):
        return v - (1 << bits) if v >> (bits - 1) & 1 else v

    for base, text in code:
        regs = {28: PTR_HI << 32 | (WINDOW + gp_offset)}
        span = {}       # with `indexed`: register -> the bytes an index in it can span

        def put(r, v):
            if r:
                if v is None:
                    regs.pop(r, None)
                else:
                    regs[r] = v & mask
                    note(v)

        for i in range(0, len(text) - 3, 4):
            w = struct.unpack_from(order + "I", text, i)[0]
            op, rs, rt, imm, rd, sa, fn = w >> 26, w >> 21 & 31, w >> 16 & 31, w & 0xFFFF, w >> 11 & 31, w >> 6 & 31, w & 63
            a = 0 if rs == 0 else regs.get(rs)
            if op == 0x0F:
                put(rt, sx(imm << 16, 32))
            elif op == 0x0B and imm < 0x8000 and indexed:
                span[rs] = imm
                regs.pop(rt, None)
            elif op in (0x09, 0x19, 0x0D, 0x0C, 0x0E):
                put(rt, None if a is None else {0x09: sx((a + sx(imm, 16)) & 0xFFFFFFFF, 32), 0x19: a + sx(imm, 16),
                                                0x0D: a | imm, 0x0C: a & imm, 0x0E: a ^ imm}[op])
            elif op == 0 and fn in (0x00, 0x38, 0x3C, 0x3A, 0x3E):
                t = regs.get(rt)
                if fn in (0x00, 0x38) and rt in span:
                    span[rd] = span[rt] << sa
                put(rd, None if t is None else {0x00: sx((t << sa) & 0xFFFFFFFF, 32), 0x38: t << sa, 0x3C: t << (sa + 32),
                                                0x3A: t >> sa, 0x3E: t >> (sa + 32)}[fn])
            elif op == 0 and fn in (0x25, 0x2D, 0x2C, 0x21, 0x20, 0x24):
                b = 0 if rt == 0 else regs.get(rt)
                for base_, idx in ((a, rt), (b, rs)):
                    if fn in (0x2D, 0x2C, 0x21, 0x20) and base_ is not None and idx in span and (indexed is True or flash(base_) in indexed):
                        for k in range(0, span[idx], 4):
                            note(base_ + k)
                put(rd, None if a is None or b is None else
                    {0x25: a | b, 0x2D: a + b, 0x2C: a + b, 0x21: sx((a + b) & 0xFFFFFFFF, 32),
                     0x20: sx((a + b) & 0xFFFFFFFF, 32), 0x24: a & b}[fn])
            elif op in (0x20, 0x21, 0x23, 0x24, 0x25, 0x27, 0x37, 0x28, 0x29, 0x2B, 0x3F, 0x31, 0x35, 0x39, 0x3D):
                slot = None
                if a is not None:
                    ea = (a + sx(imm, 16)) & mask
                    note(ea)
                    at = (ea & 0xFFFFFFFF) - WINDOW
                    if op == 0x37 and ea >> 32 == PTR_HI and 0 <= at <= n - 8:
                        slot = struct.unpack_from(">Q", payload, at)[0]
                if op in (0x20, 0x21, 0x23, 0x24, 0x25, 0x27, 0x37):
                    put(rt, slot)
            elif op == 0x03:
                regs.pop(31, None)
                span.clear()
            elif op == 0:
                if fn not in NO_DEST:
                    regs.pop(rd, None)
            elif op in (0x10, 0x11, 0x12):
                if rs < 4:
                    regs.pop(rt, None)          # mfc0, dmfc0, mfc1, dmfc1, cfc1, mfc2 and the like
            elif op == 0x1C:
                regs.pop(rd, None)
            elif op not in NO_DEST_OPS:
                regs.pop(rt, None)              # every other instruction that writes rt
    for _, blob in data:
        for i in range(0, len(blob) - 7, 4):
            lo, hi = struct.unpack_from(order + "II", blob, i)[::1 if order == "<" else -1]
            note(hi << 32 | lo)
    return refs


def vector_bases(relocs):
    """{offset: the first offset of the run of consecutive 8-byte code pointers holding it}."""
    out, start, prev = {}, None, None
    for off, width, _, _ in sorted(relocs):
        if width != 8:
            prev = None
            continue
        start = start if prev is not None and off == prev + 8 else off
        out[off], prev = start, off
    return out


def table_reads(t, refs, bases):
    """Whether our code can read table `t`: a reference lands on it, or on the base of the pointer vector holding it (an
    operations vector, which code indexes from a base it keeps elsewhere, such as in a register)."""
    lo, hi = t[0][0], t[-1][0] + t[-1][1]
    return any(lo <= x < hi for x in refs) or bases.get(lo, lo) != lo and bases[lo] in refs


def table_states(tabs, refs, relocs=()):
    """[(offset, count, 'live' or 'dead')]: a table is live when our code can read it (table_reads)."""
    bases = vector_bases(relocs)
    return [(t[0][0], len(t), "live" if table_reads(t, refs, bases) else "dead") for t in tabs]


def dumps(payload, spans, relocs, name, gp=None, states=(), jumps=(), indexed=False):
    out = ["# %s CPU PROM data map: every byte of the payload by kind, and the code pointers a free link relocates." % name,
           "# Offsets, kinds and lengths only, no SGI bytes (tools/pack/datamap.py; its docstring defines the kinds).",
           "payload %d sha256 %s" % (len(payload), hashlib.sha256(payload).hexdigest()),
           "# offset length kind"]
    out += ["0x%05x 0x%x %s" % s for s in spans]
    out.append("# reloc offset width target")
    out += ["reloc 0x%05x %d %s%s" % (o, w, f, "+0x%x" % a if a else "") for o, w, f, a in relocs]
    if jumps:
        out.append("# jump offset target: a `j` word of the vector table")
        out += ["jump 0x%05x %s%s" % (o, f, "+0x%x" % a if a else "") for o, f, a in jumps]
    if states:
        out += ["# tables of code pointers inside functions: offset, pointers, whether our code can read them (gp is the PROM's global pointer)",
                "gp 0x%x" % gp]
        if indexed:
            out.append("scan indexed" + ("" if indexed is True else "".join(" 0x%x" % b for b in indexed)))
        out.append("# table offset pointers state")
        out += ["table 0x%05x %d %s" % st for st in states]
    return "\n".join(out) + "\n"


def loads(text):
    """(length, sha256, spans, relocs) of a map, refusing one whose spans do not tile the payload."""
    ln = sha = None
    spans, relocs = [], []
    for line in text.splitlines():
        f = line.split()
        if not f or line.startswith("#"):
            continue
        if f[0] == "payload":
            ln, sha = int(f[1]), f[3]
        elif f[0] == "reloc":
            m = re.fullmatch(r"(fn_[0-9a-f]+)(?:\+0x([0-9a-f]+))?", f[3])
            if not m or f[2] not in ("4", "8"):
                raise SystemExit("datamap: bad line: " + line)
            relocs.append((int(f[1], 16), int(f[2]), m.group(1), int(m.group(2) or "0", 16)))
        elif f[0] in ("gp", "table", "jump", "scan"):
            continue
        elif len(f) == 3 and f[2] in KINDS:
            spans.append((int(f[0], 16), int(f[1], 16), f[2]))
        else:
            raise SystemExit("datamap: bad line: " + line)
    pos = 0
    for off, size, _ in spans:
        if off != pos or size <= 0:
            raise SystemExit("datamap: the spans leave a gap or overlap at %#x" % off)
        pos += size
    if ln is None or pos != ln:
        raise SystemExit("datamap: the spans cover %d bytes, the payload line says %s" % (pos, ln))
    return ln, sha, spans, relocs


def load_jumps(text):
    """[(offset, function, addend)] of a map's `jump` lines."""
    out = []
    for line in text.splitlines():
        f = line.split()
        if f and f[0] == "jump":
            m = re.fullmatch(r"(fn_[0-9a-f]+)(?:\+0x([0-9a-f]+))?", f[2]) if len(f) == 3 else None
            if not m:
                raise SystemExit("datamap: bad line: " + line)
            out.append((int(f[1], 16), m.group(1), int(m.group(2) or "0", 16)))
    return out


def jump_word(flash_offset):
    """The `j` instruction that goes to `flash_offset` through the boot window, as a number."""
    return 2 << 26 | ((WINDOW & 0x0FFFFFFF) + flash_offset) >> 2 & 0x3FFFFFF


def load_indexed(text):
    """True, False, or the base offsets for a map's `scan indexed [BASE ...]` line: the scan that follows bounded indexes."""
    for line in text.splitlines():
        f = line.split()
        if f[:2] == ["scan", "indexed"]:
            return tuple(int(x, 16) for x in f[2:]) or True
    return False


def load_tables(text):
    """(gp offset or None, [(offset, pointers, state)]) of a map."""
    gp, states = None, []
    for line in text.splitlines():
        f = line.split()
        if f and f[0] == "gp" and len(f) == 2:
            gp = int(f[1], 16)
        elif f and f[0] == "table":
            if len(f) != 4 or f[3] not in ("live", "dead"):
                raise SystemExit("datamap: bad line: " + line)
            states.append((int(f[1], 16), int(f[2]), f[3]))
    return gp, states


def check_tables(relocs, text, image, payload):
    """Fails unless the map's table lines are the tables of its pointers, each dead one is unread by our ELF and each
    live one is read and has a symbol for every label it needs."""
    gp, states = load_tables(text)
    tabs = tables(relocs)
    if gp is None or [(t[0][0], len(t)) for t in tabs] != [(o, n) for o, n, _ in states]:
        raise SystemExit("datamap: the table lines are not the tables of the pointers (regenerate the map)")
    refs = code_refs(image, payload, gp, load_indexed(text))
    syms, bases = image[3], vector_bases(relocs)
    for (lo, n, state), t in zip(states, tabs):
        read = table_reads(t, refs, bases)
        if state == "dead" and read:
            raise SystemExit("datamap: the table at %#x is marked dead but our code can read it" % lo)
        if state == "live" and not read:
            raise SystemExit("datamap: the table at %#x is marked live but our code does not read it" % lo)
        if state == "live":
            miss = sorted({label_name(f, a) for _, _, f, a in t if a and label_name(f, a) not in syms})
            if miss:
                raise SystemExit("datamap: the live table at %#x needs %d labels our ELF lacks, the first %s" % (lo, len(miss), miss[0]))
    return states


def sgi_address(function, addend):
    """The flash offset SGI's layout gives a function (its name carries it) and an address inside it."""
    return int(function.split("_")[1], 16) + addend


def reverse64(buf, lo, hi):
    """Each doubleword of `buf[lo:hi]` byte-reversed in place: SGI's big-endian word as a little-endian `ld` reads it."""
    for o in range(lo, hi - 7, 8):
        buf[o:o + 8] = buf[o:o + 8][::-1]


def build(payload, spans, relocs, resolve=sgi_address, drop=(), jumps=(), jump_order=">", cpu_order=None):
    """The payload's length of bytes: each non-code span copied from `payload` (except the kinds in `drop`), and every
    relocation and `j` word written afresh as `resolve(function, addend)`, a flash offset, so a wrong map shows in the result.
    A `j` word is an instruction, so it takes the order of the code (`jump_order`); a pointer is data and stays big-endian,
    except in the `cpu_order` window (lo, hi), whose doublewords are stored as a little-endian CPU's `ld` wants them."""
    out = bytearray(len(payload))
    for off, ln, kind in spans:
        if kind != "code" and kind not in drop:
            out[off:off + ln] = payload[off:off + ln]
    for off, width, function, addend in relocs:
        if any(o <= off < o + ln and k in drop for o, ln, k in spans):
            continue
        at = WINDOW + resolve(function, addend)
        out[off:off + width] = struct.pack(">Q", PTR_HI << 32 | at) if width == 8 else struct.pack(">I", at)
    for off, function, addend in jumps:
        out[off:off + 4] = struct.pack(jump_order + "I", jump_word(resolve(function, addend)))
    if cpu_order:
        reverse64(out, *cpu_order)
    return out


def check(payload, text, elf=None):
    """Counts as a dict, or raises SystemExit when the map does not belong to the payload or does not rebuild it, and
    with our `elf` when a table's state or labels disagree with it."""
    ln, sha, spans, relocs = loads(text)
    if ln != len(payload) or sha != hashlib.sha256(payload).hexdigest():
        raise SystemExit("datamap: the map is for another payload")
    starts = [s[0] for s in spans]
    for off, width, _, _ in relocs:
        so, sl, kind = spans[bisect.bisect_right(starts, off) - 1]
        if kind not in ("ptr", "tab") or off + width > so + sl:
            raise SystemExit("datamap: the relocation at %#x is not inside a pointer or table span" % off)
    out = build(payload, spans, relocs, jumps=load_jumps(text))
    for off, size, kind in spans:
        if kind != "code" and out[off:off + size] != payload[off:off + size]:
            bad = next(i for i in range(off, off + size) if out[i] != payload[i])
            raise SystemExit("datamap: byte %#x of the %s span at %#x differs" % (bad, kind, off))
    r = report(spans, relocs)
    if elf is not None:
        r["tables"] = check_tables(relocs, text, elf_image(elf), payload)
    return r


def report(spans, relocs):
    """{kind: (spans, bytes)} and relocation counts."""
    kinds = {k: [0, 0] for k in KINDS}
    for _, ln, k in spans:
        kinds[k][0] += 1
        kinds[k][1] += ln
    return dict(kinds=kinds, relocs=len(relocs), w8=sum(r[1] == 8 for r in relocs), w4=sum(r[1] == 4 for r in relocs),
                entry=sum(r[3] == 0 for r in relocs), inner=sum(r[3] != 0 for r in relocs),
                functions=len({r[2] for r in relocs}))


def show(r):
    for st in ("live", "dead"):
        if "tables" in r:
            n = [x for x in r["tables"] if x[2] == st]
            print("tables %s %3d (%d pointers)" % (st, len(n), sum(x[1] for x in n)))
    for k, (s, b) in r["kinds"].items():
        print("%-8s %6d spans %9d bytes" % (k, s, b))
    print("relocations %d (%d of 8 bytes, %d of 4): %d to a function's entry, %d inside one; %d functions" %
          (r["relocs"], r["w8"], r["w4"], r["entry"], r["inner"], r["functions"]))


def main(argv):
    if len(argv) >= 3 and argv[0] == "generate":
        payload = Path(argv[1]).read_bytes()
        funcs = read_functions(argv[2])
        rest = argv[3:]
        opts = {}
        indexed = False
        for x in [x for x in rest if x.split("=")[0] == "--indexed"]:
            indexed = tuple(int(b, 16) for b in x.partition("=")[2].split(",") if b) or True
            rest.remove(x)
        while "--elf" in rest or "--gp" in rest:
            i = min(rest.index(k) for k in ("--elf", "--gp") if k in rest)
            opts[rest[i]] = rest[i + 1]
            rest = rest[:i] + rest[i + 2:]
        tsv = Path(rest[0]).read_text() if rest else ""
        name = Path(argv[2]).resolve().parents[1].name
        spans, relocs, jumps = classify(payload, funcs, data_functions(funcs, tsv), monitor(payload), VECTOR_AREA.get(name, 0))
        gp, states = None, ()
        if "--elf" in opts:
            gp = int(opts["--gp"], 16)
            states = table_states(tables(relocs), code_refs(elf_image(Path(opts["--elf"]).read_bytes()), payload, gp, indexed), relocs)
        sys.stdout.write(dumps(payload, spans, relocs, name, gp, states, jumps, indexed))
        return 0
    if len(argv) in (3, 4) and argv[0] == "check":
        show(check(Path(argv[1]).read_bytes(), Path(argv[2]).read_text(), Path(argv[3]).read_bytes() if len(argv) == 4 else None))
        print("datamap: ok, the non-code bytes rebuild byte for byte")
        return 0
    if len(argv) >= 4 and argv[0] == "build":
        text = Path(argv[2]).read_text()
        _, _, spans, relocs = loads(text)
        drop = argv[5].split(",") if len(argv) > 5 and argv[4] == "--drop" else ()
        Path(argv[3]).write_bytes(build(Path(argv[1]).read_bytes(), spans, relocs, drop=drop, jumps=load_jumps(text)))
        return 0
    if len(argv) == 2 and argv[0] == "report":
        _, _, spans, relocs = loads(Path(argv[1]).read_text())
        show(report(spans, relocs))
        return 0
    raise SystemExit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
