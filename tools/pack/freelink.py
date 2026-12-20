#!/usr/bin/env python3
"""The free link of a CPU PROM: our code anywhere, SGI's data where SGI had it.

    freelink.py pinned PORT ELF > fixed.txt        the functions that stay at SGI's flash offsets
    freelink.py layout PORT ELF OUT                where each of the ELF's code sections goes (build.rs reads it)
    freelink.py image  PORT PAYLOAD ELF OUT MAP    the image: SGI's data, our code, every code pointer rewritten
    freelink.py check  PORT PAYLOAD IMAGE MAP ELF  fails unless the image and its map hold together
    freelink.py elf    PORT ELF                    fails unless the ELF's placement holds alone

A little-endian ELF gives a little-endian image: SGI's data as SGI stores it (big-endian), our code in little-endian order, and the
monitor's gzip stream (which that image does not carry) free for code, apart from `le_reserve`, which the flash maker fills with the
ARC layer. How the flash lays those bytes out for a little-endian CPU is the maker's (tools/pack/ip27le.py).

PORT is ip27 or ip35 (the files of `<port>/prom` are read from this checkout; `--root DIR` names another). PAYLOAD is
the user's unpacked CPU PROM. ELF is a build with `PROM_LAYOUT=free` (build.rs): each `.text[.k1|.ovf].fn_<offset>`
section is one function of SGI's list, linked wherever the layout put it.

The data stays at SGI's offsets, so every data pointer and the `$gp` value stay valid, and data.txt (tools/pack/datamap.py)
says which bytes are data and which words are code pointers. The image is `datamap.build` with each pointer resolved
through the placement, our sections written over the cleared code, and the vector table's `j` words rewritten. A table
of pointers into the middle of functions that our code never reads (`dead`) is left as SGI's bytes. The address map
beside the image is the file `tools/compare` reads (SPEC.md, "Free link"): one line per placed section,
`fn_<SGI offset> <our offset> <length> [span=<SGI's bytes> | piece] [label=<offset in the section> ...]`.

fixed.txt lists the functions that cannot move: the vector area and the reset code (the hardware and a second processor
enter there), every function linked at the reset-vector alias (`.text.k1`), every function the source calls through
`k1_fn_<offset>`, everything the stock PROM runs before it copies itself (pre_copy.txt), and the IP35's cache-line walk,
which depends on its own position. The vector area, the reset code and the walk never move; the others stay while their
rebuilt code fits SGI's span (a function that outgrew it cannot stay and run into its neighbour). `pinned` writes the list
from those sources; `check` fails when the file lacks one. `check` also fails when a pinned section moved without cause, a code pointer or `j` word is not its target's address in the map, a
code entry has no section, sections overlap or run over data, or code that runs after the copy lies outside the copied
range (code only pre_copy.txt runs may sit anywhere in the flash). Where a port sets `stale_check`, `check` also fails when our code builds
an address of SGI's for a function that moved: the address must come from the function's symbol, or a label inside it.

adjacent.txt (optional, `LO HI [reason]` per line, offsets in hex) names code that depends on its neighbours' positions: a
function or a label inside one that falls through into the next function, a computed jump into a run of equal-sized
functions, or a branch that reaches only 128 KiB. Every function that starts in [LO, HI) stays at SGI's offset (class
`adjacent`, hard).
"""
import hashlib
import re
import struct
import sys
from collections import namedtuple
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import datamap  # noqa: E402
import overlay  # noqa: E402

MAPPED = 0xC000_0000_1FC0_0000
KSEG1 = 0xFFFF_FFFF_BFC0_0000
ALIGN = 4
STUB = 8        # the differential harness writes a `jr ra; nop` over every function's first 8 bytes
TEXT = re.compile(r"\.text\.(k1\.|ovf\.)?fn_([0-9a-f]+)(?:\.(\w+))?")
HELPERS = ".text.helpers"   # build.rs gathers the compiler-made functions (`_R...` names) here; the layout places it
RODATA = re.compile(r"\.rodata\.at_([0-9a-f]+)")
LABEL = re.compile(r"rb_fn_([0-9a-f]+)_at_([0-9a-f]+)")
K1_USE = re.compile(r"\bk1_fn_([0-9a-f]+)")
CLASSES = ("vector", "reset", "k1", "k1alias", "precopy", "cachewalk", "adjacent")
# What the hardware or the code's own position fixes cannot move. The other classes stay at SGI's offset while the rebuilt
# function fits SGI's span, and move once it outgrows it: no function can stay and run into its neighbour.
HARD = {"vector", "reset", "cachewalk", "adjacent"}

# vector_end: functions that start below it are the vector area; reset: the reset code; walk: the IP35's cache-line walk
# and the code it jumps into; words/window: the words that give the IP27's copy end, else the whole payload up to `window`;
# windows: {overflow piece name: (lo, hi)}, the flash a piece must lie in (the IP35's way back rewrites sector 0 and reads its credit there);
# gp_cpu_order: a little-endian image stores the gp table in the CPU's order, because the port's code loads it with a plain `ld`;
# stale_check: `check` fails on an address of SGI's that our code builds for a function that moved (the IP27 rebuild has 8 left: fn_05840 and fn_05884 +0x28, fn_32728, fn_57844).
PORTS = {
    "ip27": dict(vector_end=0x800, reset=0x800, walk=(), words=(0xDD700, 0xDD708), window=None, profile="ip27", sum_byte=None, le_reserve=(0xB2000, 0xCA000), windows={}, gp_cpu_order=True, stale_check=False),
    "ip35": dict(vector_end=0x420, reset=0x400, walk=(0x4980, 0x4E80, 0x4E8C), words=None, window=0x200000, profile="ip35", sum_byte=0xFF, le_reserve=None, windows={"oscredit": (0, 0x10000)}, gp_cpu_order=True, stale_check=True),
}


Entry = namedtuple("Entry", "sgi ours length labels span piece")


class Sec:
    """One placed section of the ELF."""

    def __init__(self, name, addr, data, align):
        self.name, self.addr, self.data, self.align = name, addr, data, align
        m = TEXT.fullmatch(name)
        self.kind = None if not m else {None: "text", "k1.": "k1", "ovf.": "ovf"}[m.group(1)]
        self.fn = int(m.group(2), 16) if m else None
        self.piece = m.group(3) if m else None
        m = RODATA.fullmatch(name)
        self.at = int(m.group(1), 16) if m else None

    @property
    def off(self):
        return overlay.flash_offset(self.addr) if self.addr else None

    @property
    def end(self):
        return self.off + len(self.data)


def elf_sections(elf):
    """([Sec] of the allocated PROGBITS sections with contents, {symbol: address}) of a 64-bit ELF of either order."""
    order, _, _, syms = datamap.elf_image(elf)
    shoff, = struct.unpack_from(order + "Q", elf, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from(order + "HHH", elf, 0x3A)
    hdrs = [struct.unpack_from(order + "IIQQQQIIQQ", elf, shoff + i * shentsize) for i in range(shnum)]
    stroff = hdrs[shstrndx][4]
    out = []
    for name, typ, flags, addr, off, size, _, _, align, _ in hdrs:
        if typ == 1 and flags & 2 and size:
            out.append(Sec(elf[stroff + name:elf.index(b"\0", stroff + name)].decode(), addr, elf[off:off + size], align))
    return out, syms, order


def read_fixed(text):
    """{function offset: classes} of fixed.txt: `fn_<offset> class[,class] [reason]` lines."""
    out = {}
    for n, line in enumerate(text.splitlines(), 1):
        f = line.split("#")[0].split()
        if not f:
            continue
        m = re.fullmatch(r"fn_([0-9a-f]+)", f[0])
        if not m or len(f) < 2 or not set(f[1].split(",")) <= set(CLASSES):
            raise SystemExit("freelink: fixed.txt line %d: want `fn_<offset> class[,class] [reason]`, got %r" % (n, line))
        out[int(m.group(1), 16)] = f[1].split(",")
    return out


def read_names(text):
    """The function offsets of a pre_copy.txt: `0xOFFSET fn_OFFSET` lines."""
    return {int(l.split()[0], 16) for l in text.splitlines() if l.strip() and not l.startswith("#") and len(l.split()) == 2
            and l.split()[1].startswith("fn_")}


def read_ranges(text):
    """[(lo, hi)] of an adjacent.txt: `LO HI [reason]` lines of hex offsets."""
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        f = line.split("#")[0].split()
        if not f:
            continue
        try:
            lo, hi = int(f[0], 16), int(f[1], 16)
        except (ValueError, IndexError):
            raise SystemExit("freelink: adjacent.txt line %d: want `LO HI [reason]`, got %r" % (n, line))
        out.append((lo, hi))
    return out


class World:
    """What one port's free link reads besides the ELF: its function list, data map, pinned set and pre-copy list."""

    def __init__(self, port, root):
        self.port, self.prof, self.root = port, PORTS[port], Path(root)
        self.funcs = datamap.read_functions(self.root / "functions.txt")
        tsv = self.root / "subsystems.tsv"
        self.data_fns = datamap.data_functions(self.funcs, tsv.read_text() if tsv.exists() else "")
        self.sizes = {off: size for off, size, _ in self.funcs}
        self.code_fns = [off for off, _, _ in self.funcs if off not in self.data_fns]
        text = (self.root / "data.txt").read_text()
        self.map_text = text
        self.length, self.sha, self.spans, self.relocs = datamap.loads(text)
        self.jumps = datamap.load_jumps(text)
        self.gp, self.states = datamap.load_tables(text)
        fixed = self.root / "fixed.txt"
        self.fixed = read_fixed(fixed.read_text()) if fixed.exists() else {}
        pre = self.root / "pre_copy.txt"
        self.pre_copy = read_names(pre.read_text()) if pre.exists() else set()
        adj = self.root / "adjacent.txt"
        self.adjacent = read_ranges(adj.read_text()) if adj.exists() else []
        self.code_spans = [(o, o + n) for o, n, k in self.spans if k == "code"]
        self.gzip_spans = [(o, o + n) for o, n, k in self.spans if k == "gzip"]
        self.dead = self.dead_offsets()

    def spans_for(self, order):
        """The flash the code may use: the code spans, and for a little-endian image the monitor's gzip range less `le_reserve`."""
        if order != "<":
            return list(self.code_spans)
        out = list(self.code_spans)
        cut = self.prof.get("le_reserve")
        for lo, hi in self.gzip_spans:
            if cut and lo < cut[1] and cut[0] < hi:
                out += [r for r in ((lo, max(lo, cut[0])), (min(hi, cut[1]), hi)) if r[1] > r[0]]
            else:
                out.append((lo, hi))
        return out

    def cpu_order_window(self, order):
        """(lo, hi) of the gp table a `<` image stores in the CPU's order, which `ld $x, N($gp)` reaches (N is 16 bits), else None."""
        if order != "<" or not self.prof["gp_cpu_order"] or self.gp is None:
            return None
        return max(0, self.gp - 0x8000), min(self.length, self.gp + 0x8000)

    def dead_offsets(self):
        """Offsets of the pointers in `dead` tables: nothing reads them, so they stay as SGI's bytes."""
        dead = set()
        for (lo, n, state), run in zip(self.states, datamap.tables(self.relocs)):
            if state == "dead":
                dead |= {r[0] for r in run}
        return dead

    def copy_end(self, image, order=">"):
        """The first flash offset the PROM's copy to RAM leaves out. Its end and start words sit in the gp table, so a `<` image holds them in the CPU's order."""
        if self.prof["words"]:
            fmt = "<Q" if self.cpu_order_window(order) else ">Q"
            end, start = (struct.unpack_from(fmt, image, o)[0] for o in self.prof["words"])
            return end - start
        return min(len(image), self.prof["window"])


def text_sections(secs):
    return [s for s in secs if s.kind]


def main_sections(secs):
    """{function offset: Sec} of the sections that start a function (not an overflow piece)."""
    return {s.fn: s for s in text_sections(secs) if s.piece is None}


def unplaceable(secs):
    """The sections this link has no rule for: compiler-made helpers and data our code carries."""
    return [s.name for s in secs if not s.kind and s.at is None]


def required_pins(world, secs, src=None):
    """{function offset: [class]} of everything that must stay at SGI's offset, from the sources the classes name."""
    out = {}

    def add(off, cls):
        out.setdefault(off, [])
        if cls not in out[off]:
            out[off].append(cls)
    p = world.prof
    for off in world.code_fns:
        if off < p["vector_end"]:
            add(off, "vector")
    add(p["reset"], "reset")
    for s in text_sections(secs):
        if s.kind == "k1" and s.piece is None:
            add(s.fn, "k1")
    for fn in sorted(set().union(*[set(map(lambda m: int(m, 16), K1_USE.findall(t))) for t in (src or [])])):
        if fn in world.sizes:
            add(fn, "k1alias")
    for off in sorted(world.pre_copy):
        add(off, "precopy")
    for off in p["walk"]:
        add(off, "cachewalk")
    for off in world.code_fns:
        if any(lo <= off < hi for lo, hi in world.adjacent):
            add(off, "adjacent")
    return {k: sorted(v, key=CLASSES.index) for k, v in sorted(out.items())}


def source_texts(root):
    return [p.read_text() for p in sorted((Path(root) / "src").rglob("*.rs"))] if (Path(root) / "src").is_dir() else []


def gaps(code_spans, occupied):
    """The parts of the code spans that no occupied range covers, as sorted (lo, hi)."""
    out = []
    for lo, hi in code_spans:
        at = lo
        for a, b in sorted(x for x in occupied if x[1] > lo and x[0] < hi):
            if a > at:
                out.append((at, a))
            at = max(at, b)
        if at < hi:
            out.append((at, hi))
    return out


def outside_window(world, secs):
    """The names of the sections that carry a window (PORTS) and lie outside it."""
    windows = world.prof.get("windows", {})
    return [s.name for s in text_sections(secs) if s.piece in windows and not (windows[s.piece][0] <= s.off and s.end <= windows[s.piece][1])]


def stays(world, s):
    """Whether the pinned section `s` is at SGI's offset: always for a hard class, while it fits SGI's span for the rest."""
    classes = world.fixed.get(s.fn)
    if not classes or s.piece is not None:
        return False
    if len(s.data) <= world.sizes[s.fn]:
        return True
    if HARD & set(classes):
        raise SystemExit("freelink: fn_%05x (%s) cannot move but its code is %d bytes, SGI's span %d" % (s.fn, ",".join(classes), len(s.data), world.sizes[s.fn]))
    return False


def layout(world, secs, order=">"):
    """{section name: flash offset} for every code section: pinned ones at SGI's offset, the rest best-fit, largest
    first, into the code spans' gaps (little-endian code also into the monitor's gzip stream, which that image lacks).
    Raises SystemExit when a pinned section does not fit or the rest do not."""
    spans = world.spans_for(order)
    if bad := [n for n in unplaceable(secs) if n != HELPERS]:
        raise SystemExit("freelink: the ELF has sections the link cannot place: " + " ".join(bad[:6]))
    pins, movable, offs = world.fixed, [], {}
    for s in text_sections(secs):
        if s.piece is None and stays(world, s):
            offs[s.name] = s.fn
        else:
            movable.append(s)
    movable += [s for s in secs if s.name == HELPERS]
    missing = sorted(set(pins) - {s.fn for s in text_sections(secs) if s.piece is None})
    if missing:
        raise SystemExit("freelink: fixed.txt names functions with no section: " + " ".join("fn_%05x" % m for m in missing[:8]))
    # A pinned section keeps its SGI span: a 4-byte function must not reserve the 8 bytes of a stub over its neighbour.
    occupied = sorted([(offs[s.name], offs[s.name] + max(len(s.data), min(STUB, world.sizes[s.fn]))) for s in text_sections(secs) if s.name in offs]
                      + [(s.off, s.end) for s in secs if s.at is not None])
    for (a, b), (c, d) in zip(occupied, occupied[1:]):
        if b > c:
            raise SystemExit("freelink: pinned sections at %#x and %#x overlap" % (a, c))
    free = gaps(spans, occupied)
    for a, b in occupied:
        if not any(lo <= a and b <= hi for lo, hi in spans):
            raise SystemExit("freelink: the pinned section at %#x runs outside the code spans" % a)
    free = sorted(free)
    windows = world.prof.get("windows", {})
    # A piece with a window goes first: the large ones would otherwise take the gaps inside it.
    for s in sorted(movable, key=lambda s: (s.piece not in windows, -len(s.data), s.name)):
        need = max(len(s.data), STUB)
        wlo, whi = windows.get(s.piece, (0, 1 << 62))
        best = None
        for i, (lo, hi) in enumerate(free):
            at = -(-max(lo, wlo) // ALIGN) * ALIGN
            if at + need <= min(hi, whi) and (best is None or hi - lo < free[best][1] - free[best][0]):
                best = i
        if best is None:
            left = sum(len(x.data) for x in movable if x.name not in offs)
            raise SystemExit("freelink: no gap holds %s (%d bytes); %d bytes of code are still unplaced, %d bytes of gaps are left"
                             % (s.name, need, left, sum(hi - lo for lo, hi in free)))
        lo, hi = free.pop(best)
        at = -(-max(lo, wlo) // ALIGN) * ALIGN
        offs[s.name] = at
        free += [r for r in ((lo, at), (at + need, hi)) if r[1] > r[0]]
        free.sort()
    return offs


def map_text(secs, syms, sizes):
    """The address map: one line per placed code section. A function's section carries the bytes SGI's function had
    (`span`, from `sizes`), and an overflow piece repeats its function's offset with `piece`."""
    lines = ["# free link address map: fn_<SGI offset> <our offset> <length> [span=<SGI's bytes> | piece] [label=<offset in the section> ...]"]
    labels = {}
    for name, addr in syms.items():
        if LABEL.fullmatch(name):
            labels[name] = addr
    for s in sorted(text_sections(secs), key=lambda s: s.off):
        inside = sorted((a - s.addr, n) for n, a in labels.items() if 0 <= a - s.addr <= len(s.data) and int(LABEL.fullmatch(n).group(1), 16) == s.fn)
        mark = " piece" if s.piece is not None else " span=0x%x" % sizes[s.fn] if s.fn in sizes else ""
        lines.append("fn_%05x 0x%x 0x%x%s%s" % (s.fn, s.off, len(s.data), mark, "".join(" %s=0x%x" % (n, o) for o, n in inside)))
    return "\n".join(lines) + "\n"


def read_map(text):
    """[Entry] of an address map, refusing a bad line."""
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        f = line.split("#")[0].split()
        if not f:
            continue
        try:
            if len(f) < 3 or not f[0].startswith("fn_"):
                raise ValueError
            keys = [x for x in f[3:] if x != "piece"]
            span = [int(x[5:], 16) for x in keys if x.startswith("span=")]
            labels = {k: int(v, 16) for k, v in (x.split("=", 1) for x in keys if not x.startswith("span="))}
            out.append(Entry(int(f[0][3:], 16), int(f[1], 16), int(f[2], 16), labels, span[0] if span else None, "piece" in f[3:]))
        except ValueError:
            raise SystemExit("freelink: map line %d is not `fn_<SGI offset> OURS LENGTH [span=BYTES | piece] [label=OFFSET ...]`: %r" % (n, line))
    return out


def resolver(entries):
    """resolve(function, addend) for datamap.build: a function's section start plus the addend, or the address of the label
    our code exports for an address inside it (in the function's section or in one of its overflow pieces). A function the
    map lacks (data) stays where SGI had it."""
    start = {e.sgi: e.ours for e in entries if not e.piece}
    where = {}
    for e in entries:
        for name, off in e.labels.items():
            where[name] = e.ours + off

    def resolve(function, addend):
        fn = int(function.split("_")[1], 16)
        if fn not in start:
            return fn + addend
        if addend and datamap.label_name(function, addend) in where:
            return where[datamap.label_name(function, addend)]
        return start[fn] + addend
    return resolve


def build_image(world, payload, elf):
    """(image bytes, map text) for the free link of `elf` over the user's `payload`. A little-endian ELF gives the image the
    little-endian PROM holds in RAM: the monitor's gzip stream is not in it, and its range is free for code."""
    secs, syms, order = elf_sections(elf)
    if bad := [n for n in unplaceable(secs) if n != HELPERS]:
        raise SystemExit("freelink: the ELF has sections the link cannot place: " + " ".join(bad[:6]))
    mt = map_text(secs, syms, world.sizes)
    relocs = [r for r in world.relocs if r[0] not in world.dead]
    le = order == "<"
    image = datamap.build(payload, world.spans, relocs, resolver(read_map(mt)), drop=("gzip",) if le else (), jumps=world.jumps, jump_order=order,
                          cpu_order=world.cpu_order_window(order))
    spans = world.spans_for(order)
    written = []
    for s in secs:
        if s.kind or s.name == HELPERS:
            if not any(lo <= s.off and s.end <= hi for lo, hi in spans):
                raise SystemExit("freelink: %s at %#x..%#x is not inside the code spans" % (s.name, s.off, s.end))
            image[s.off:s.end] = s.data
            written.append((s.off, s.end))
        elif s.at is not None:
            if s.at != s.off:
                raise SystemExit("freelink: %s is not at its own offset" % s.name)
            image[s.off:s.end] = s.data
    overlay.set_profile(world.prof["profile"])
    overlay.keep_checksum(image, payload, spans, written)
    return bytes(image), mt


FLASH = 0x1FC0_0000
CALLER_SAVED = (*range(2, 16), 24, 25, 31)
M64 = (1 << 64) - 1


def s32(v):
    return ((v & 0xFFFFFFFF) ^ 0x80000000) - 0x80000000


def flash_constants(text, order, rom):
    """{address: offset in `text`} of the flash addresses (0x1fc..., 0x9fc..., 0xbfc..., alone or in SGI's mapped alias) that code builds in
    a register with lui, ori, addiu, daddiu, dsll, dsll32 and adds. Constants are followed along the instructions: a register is forgotten when
    anything else writes it, and the caller-saved ones after a call. A bare lui and a value with the low 16 bits clear are not code addresses."""
    regs, out, call = {0: 0}, {}, False
    adds = {0x20: lambda a, b: s32(a + b), 0x21: lambda a, b: s32(a + b), 0x2C: lambda a, b: a + b, 0x2D: lambda a, b: a + b, 0x25: lambda a, b: a | b}
    for i in range(0, len(text) - 3, 4):
        x = struct.unpack_from(order + "I", text, i)[0]
        op, rs, rt, rd, sa, fn, imm = x >> 26, x >> 21 & 31, x >> 16 & 31, x >> 11 & 31, x >> 6 & 31, x & 63, x & 0xFFFF
        simm = imm - 0x10000 if imm & 0x8000 else imm
        dest, val = None, None
        if op == 0x0F:
            dest, val = rt, s32(imm << 16)
        elif op == 0x0D and rs in regs:
            dest, val = rt, regs[rs] | imm
        elif op in (0x09, 0x19) and rs in regs:
            dest, val = rt, s32(regs[rs] + simm) if op == 0x09 else regs[rs] + simm
        elif op == 0 and fn in adds and rs in regs and rt in regs:
            dest, val = rd, adds[fn](regs[rs], regs[rt])
        elif op == 0 and fn in (0x38, 0x3C) and rt in regs:
            dest, val = rd, regs[rt] << (sa + 32 * (fn == 0x3C))
        elif op == 0:
            dest = rd
        elif 8 <= op <= 0x13 or op in (0x18, 0x19, 0x1C, 0x30, 0x34, 0x37) or 0x20 <= op <= 0x27:
            dest = rt
        if dest is not None:
            if val is None:
                regs.pop(dest, None)
            else:
                regs[dest] = val & M64
                lo, hi = val & 0xFFFFFFFF, val >> 32 & 0xFFFFFFFF
                if (op != 0x0F and lo & 0xFFFF and lo >> 29 in (0, 4, 5) and hi in (0, 0xC0000000, 0xFFFFFFFF)
                        and FLASH <= lo & 0x1FFFFFFF < FLASH + rom):
                    out.setdefault(lo, i)
        regs[0] = 0
        if call:
            for r in CALLER_SAVED:
                regs.pop(r, None)
        call = op == 3 or op == 0 and fn == 9       # the delay slot still sees the registers
    return out


def stale_addresses(world, secs, entries, order, payload):
    """What is wrong with the flash addresses our code builds. One that SGI's own function builds too is SGI's address, which names the same
    code only while that function stayed at its offset; a free link moves most, so it lands in whatever the layout put there. Our own
    placement of a function reaches the code through its symbol, so its address is not one of SGI's constants (unless the layout puts the
    function exactly where it was)."""
    moved = {e.sgi: e.ours for e in entries if not e.piece and e.ours != e.sgi}
    code = {o: n for o, n, _ in world.funcs if o in world.code_fns}
    starts = sorted(code)
    sgi_builds, errs = {}, []
    for s in text_sections(secs):
        if s.fn not in sgi_builds:
            sgi_builds[s.fn] = flash_constants(payload[s.fn:s.fn + world.sizes.get(s.fn, 0)], ">", len(payload))
        for v, at in flash_constants(s.data, order, len(payload)).items():
            t = (v & 0x1FFFFFFF) - FLASH
            fn = max((o for o in starts if o <= t), default=None)
            if v in sgi_builds[s.fn] and fn in moved and t < fn + code[fn]:
                errs.append("%s +%#x builds SGI's flash address %#x (fn_%05x +%#x), but fn_%05x moved to %#x" % (s.name, at, v, fn, t - fn, fn, moved[fn]))
    return errs


def check(world, payload, image, mt, elf, src=None):
    """The list of what is wrong with `image` and its address map `mt`; empty when they hold together."""
    errs = []
    secs, _, order = elf_sections(elf)
    entries = read_map(mt)
    if len(image) != len(payload):
        errs.append("the image is %d bytes, the payload %d" % (len(image), len(payload)))
        return errs
    by_sgi = {}
    for e in entries:
        if (e.ours, e.length) in [(x.ours, x.length) for x in by_sgi.get(e.sgi, [])]:
            errs.append("the map lists fn_%05x twice" % e.sgi)
        by_sgi.setdefault(e.sgi, []).append(e)
        if not e.piece and e.span != world.sizes.get(e.sgi):
            errs.append("the map gives fn_%05x a span of %s, SGI's function is %s bytes" % (e.sgi, e.span, world.sizes.get(e.sgi)))
    for fn in world.code_fns:
        if fn not in by_sgi:
            errs.append("code entry fn_%05x has no section in the map" % fn)
    # the map is the ELF's: same places, same lengths, same bytes in the image
    placed = sorted((s.off, s.end, s.name) for s in text_sections(secs))
    if sorted((e.ours, e.ours + e.length) for e in entries) != [(a, b) for a, b, _ in placed]:
        errs.append("the map and the ELF place different sections")
    fix = world.prof["sum_byte"]       # the one byte the checksum fix-up may change inside a rebuilt function's padding
    for s in text_sections(secs):
        got = bytearray(image[s.off:s.end])
        if fix is not None and s.off <= fix < s.end:
            got[fix - s.off] = s.data[fix - s.off]
        if got != s.data:
            errs.append("the image holds other bytes than %s at %#x" % (s.name, s.off))
    for s in secs:
        if s.name == HELPERS:
            placed.append((s.off, s.end, s.name))
            if image[s.off:s.end] != s.data:
                errs.append("the image holds other bytes than %s at %#x" % (s.name, s.off))
    every = sorted(placed + [(s.off, s.end, s.name) for s in secs if s.at is not None])
    for (a, b, na), (c, d, nc) in zip(every, every[1:]):
        if b > c:
            errs.append("%s and %s overlap" % (na, nc))
    for a, b, name in placed:
        if not any(lo <= a and b <= hi for lo, hi in world.spans_for(order)):
            errs.append("%s at %#x..%#x runs over data" % (name, a, b))
    errs += ["%s is outside its window of flash" % n for n in outside_window(world, secs)]
    # pinned set: stays put, and is everything the classes name
    need = required_pins(world, secs, src)
    for fn, cls in need.items():
        if fn not in world.fixed:
            errs.append("fn_%05x (%s) must stay at SGI's offset but fixed.txt does not list it" % (fn, ",".join(cls)))
    main = main_sections(secs)
    for fn, classes in world.fixed.items():
        for e in by_sgi.get(fn, []):
            fits = fn in main and len(main[fn].data) <= world.sizes[fn]
            if not e.piece and e.ours != fn and (fits or HARD & set(classes)):
                errs.append("pinned fn_%05x (%s) moved to %#x" % (fn, ",".join(classes), e.ours))
        if fn not in by_sgi:
            errs.append("pinned fn_%05x has no section" % fn)
    # code pointers and j words
    resolve = resolver(entries)
    expect = datamap.build(payload, world.spans, [r for r in world.relocs if r[0] not in world.dead], resolve, drop=("gzip",) if order == "<" else (),
                           jumps=world.jumps, jump_order=order, cpu_order=world.cpu_order_window(order))
    for off, width, fn, addend in world.relocs:
        if off in world.dead:
            continue
        if image[off:off + width] != expect[off:off + width]:
            errs.append("the pointer at %#x is not fn_%s%s as the map places it" % (off, fn[3:], "+%#x" % addend if addend else ""))
    for off, fn, addend in world.jumps:
        if image[off:off + 4] != expect[off:off + 4]:
            errs.append("the j word at %#x is not fn_%s%s as the map places it" % (off, fn[3:], "+%#x" % addend if addend else ""))
    for off, size, kind in world.spans:
        if kind != "code" and not (kind == "gzip" and order == "<") and not any(off < s.end and s.off < off + size for s in secs if s.at is not None) and image[off:off + size] != expect[off:off + size]:
            bad = next(i for i in range(off, off + size) if image[i] != expect[i])
            errs.append("byte %#x of the %s span at %#x is neither SGI's nor a rewritten pointer" % (bad, kind, off))
    if world.prof.get("stale_check"):
        errs += stale_addresses(world, secs, entries, order, payload)
    # the copy
    end = world.copy_end(image, order)
    for s in text_sections(secs):
        if s.end > end and s.fn not in world.pre_copy:
            errs.append("%s ends at %#x, past the copied range (%#x), and the stock run executes fn_%05x after the copy" % (s.name, s.end, end, s.fn))
    overlay.set_profile(world.prof["profile"])
    n = end if world.prof["words"] else len(image)
    if sum(payload[:n]) & 0xFF == 0 and sum(image[:n]) & 0xFF:
        errs.append("the image's bytes do not sum to zero over the copy, as SGI's do, so the PROM stops at its check")
    return errs


def elf_check(world, secs, order):
    """What is wrong with the placement of an ELF with no image: sections that overlap or leave the spans, a pinned function
    that moved, a code entry without a section, a section the link has no rule for. Empty when it holds."""
    errs = []
    spans = world.spans_for(order)
    placed = sorted((s.off, s.end, s.name) for s in secs if s.kind or s.name == HELPERS)
    every = sorted(placed + [(s.off, s.end, s.name) for s in secs if s.at is not None])
    for (a, b, na), (c, d, nc) in zip(every, every[1:]):
        if b > c:
            errs.append("%s and %s overlap" % (na, nc))
    for a, b, name in placed:
        if not any(lo <= a and b <= hi for lo, hi in spans):
            errs.append("%s at %#x..%#x runs over data" % (name, a, b))
    main = main_sections(secs)
    for fn in world.code_fns:
        if fn not in main:
            errs.append("code entry fn_%05x has no section" % fn)
    for fn, classes in world.fixed.items():
        if fn in main and main[fn].off != fn and (len(main[fn].data) <= world.sizes[fn] or HARD & set(classes)):
            errs.append("pinned fn_%05x (%s) moved to %#x" % (fn, ",".join(classes), main[fn].off))
    errs += ["%s is outside its window of flash" % n for n in outside_window(world, secs)]
    errs += ["%s is a section the link cannot place" % n for n in unplaceable(secs) if n != HELPERS]
    return errs


def port_args(argv):
    argv = list(argv)
    root = None
    if "--root" in argv:
        i = argv.index("--root")
        root = argv[i + 1]
        del argv[i:i + 2]
    port = argv.pop(0)
    if port not in PORTS:
        raise SystemExit("freelink: PORT is ip27 or ip35")
    return port, Path(root) if root else HERE.parents[1] / port / "prom", argv


def main(argv):
    if len(argv) < 3 or argv[0] not in ("pinned", "layout", "image", "check", "elf"):
        raise SystemExit(__doc__)
    cmd = argv[0]
    port, root, a = port_args(argv[1:])
    world = World(port, root)
    if cmd == "pinned" and len(a) == 1:
        secs, _, _ = elf_sections(Path(a[0]).read_bytes())
        need = required_pins(world, secs, source_texts(root))
        print("# Functions the free link keeps at SGI's flash offsets (tools/pack/freelink.py pinned writes this; `check` fails when it lacks one).")
        for fn, cls in need.items():
            print("fn_%05x %s" % (fn, ",".join(cls)))
        return 0
    if cmd == "layout" and len(a) == 2:
        secs, _, order = elf_sections(Path(a[0]).read_bytes())
        offs = layout(world, secs, order)
        Path(a[1]).write_text("".join("%s 0x%x\n" % (n, o) for n, o in sorted(offs.items(), key=lambda x: x[1])))
        return 0
    if cmd == "elf" and len(a) == 1:
        secs, _, order = elf_sections(Path(a[0]).read_bytes())
        errs = elf_check(world, secs, order)
        for e in errs[:40]:
            print("freelink: " + e, file=sys.stderr)
        if errs:
            print("freelink: %d problems" % len(errs), file=sys.stderr)
            return 1
        print("freelink: ok, %d sections placed, %d pinned functions" % (len(text_sections(secs)), len(world.fixed)))
        return 0
    if cmd == "image" and len(a) == 4:
        payload = Path(a[0]).read_bytes()
        if len(payload) != world.length or world.sha != hashlib.sha256(payload).hexdigest():
            raise SystemExit("freelink: the data map is for another payload")
        image, mt = build_image(world, payload, Path(a[1]).read_bytes())
        Path(a[2]).write_bytes(image)
        Path(a[3]).write_text(mt)
        print("freelink: %d bytes, %d sections placed" % (len(image), mt.count("\nfn_")))
        return 0
    if cmd == "check" and len(a) == 4:
        payload = Path(a[0]).read_bytes()
        errs = check(world, payload, Path(a[1]).read_bytes(), Path(a[2]).read_text(), Path(a[3]).read_bytes(), source_texts(root))
        for e in errs[:40]:
            print("freelink: " + e, file=sys.stderr)
        if errs:
            print("freelink: %d problems" % len(errs), file=sys.stderr)
            return 1
        print("freelink: ok, %d relocations, %d j words, %d pinned functions" % (len(world.relocs) - len(world.dead), len(world.jumps), len(world.fixed)))
        return 0
    raise SystemExit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
