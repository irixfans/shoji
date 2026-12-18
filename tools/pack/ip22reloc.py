#!/usr/bin/env python3
"""Move the Indy or Indigo2 PROM's code to RAM, so the flash holds it compressed (one-image layout, docs/designs/dual-boot-image.md 2.7).

    ip22reloc.py census IMAGE FUNCTIONS EARLY       what the move touches, by class
    ip22reloc.py check  IMAGE FUNCTIONS EARLY       relocate, undo and compare, then look for a reference left behind

IMAGE is the 512 KiB IP24 5.3 Rev B10 image (SGI's, or the rebuild laid over it by overlay.py) or, with the Rev E constants below, the IP22
5.3 Rev E image, FUNCTIONS its function list and EARLY the offsets of the functions that stay in flash (`ip22/prom/early.txt`, `early-reve.txt`). The data past CODE_END stays in flash where it is, so
every address the code builds for it keeps working; only code addresses change. Code runs at RAM_PHYS + its flash offset (a linear
map), so every code address moves by one constant: a flash alias (0x9fc..., cached, or 0xbfc..., uncached) becomes the same alias of
RAM (0x886a..., 0xa86a...), and the low 16 bits of a constant never change. What is rewritten:

  jal, j        in moved code: the 26-bit target, whether it lands in moved code or in a raw function (the RAM image holds a
                trampoline at each raw function's offset that jumps to the flash original). In raw code a target in moved
                code keeps its address and the flash there holds a veneer into RAM.
  lui           the high half of a constant that names moved code, in moved or raw code, found by following the constant through
                addiu, ori, or, addu and the loads and stores that use it (a lui whose uses disagree is refused)
  data words    every aligned word of the flash past CODE_END that is a flash alias of moved code (function tables, jump tables)

`relocate` returns the RAM image, the flash image with the moved code cleared, and every edit with the original word, so
`undo` rebuilds SGI's image from the two and `check` compares. `dangling` then scans the result for a reference to flash code that
was cleared, which is the failure that would otherwise show only when a guest takes that path.
"""
import bisect
import struct
import sys
from pathlib import Path

CODE_END = 0x4A8A0              # the IP24 image's code ends here; strings, tables and records follow
FLASH_BYTES = 0x80000
RAM_PHYS = 0x086A0000           # where the moved code runs: below the PROM's own 768 KiB at 0x08740000, which it already owns
FLASH_PHYS = 0x1FC00000
K0, K1 = 0x80000000, 0xA0000000
ALIASES = (0x9FC00000, 0xBFC00000)
DELTA_HI = ((K0 | RAM_PHYS) - ALIASES[0]) >> 16 & 0xFFFF   # the same for both aliases, mod 2^16
TRAMPOLINE = 16
VENEER = 16

# Sites of the hand patches the move needs. The PROM's test "was I called from inside the PROM" (the monitor entry at 0x624) compares the
# caller's address with the flash's start and the end of its code: both bounds become the RAM image's, whose callers it now tests.
RANGE_BOUND_LUIS = {0x0062C: "start of the PROM", 0x00630: "end of the PROM's code"}

# The PROM retypes [0x08740000, +768 KiB) as its own (firmware temporary) memory in fn_02808, so the OS does not take it. The code now
# also lives below that, down to RAM_PHYS: the call's address and its length in pages follow. {offset: (original word, new word)}.
RETYPE = {0x2810: (0x3C040874, 0x3C040000 | RAM_PHYS >> 16), 0x2814: (0x240500C0, 0x24050000 | (0x08800000 - RAM_PHYS) >> 12)}


# The IP22 5.3 Rev E image has the same code with other offsets: its code ends at 0x52B70, the range test is at 0x640 and 0x644 and the
# retype is at 0x2AB4 (the same two words).
CODE_END_REVE = 0x52B70
RANGE_BOUND_LUIS_REVE = {0x00640: "start of the PROM", 0x00644: "end of the PROM's code"}
RETYPE_REVE = {0x2AB4: RETYPE[0x2810], 0x2AB8: RETYPE[0x2814]}


class RelocError(Exception):
    pass


def be(image, at):
    return struct.unpack_from(">I", image, at)[0]


def put(image, at, word):
    struct.pack_into(">I", image, at, word)


# ---- the function list and the raw set -------------------------------------------------------------------------------------

def load_functions(path):
    """[(offset, size, name)] from functions.txt."""
    out = []
    for line in Path(path).read_text().splitlines():
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        out.append((int(off, 16), int(size, 16), name))
    return out


def load_early(path):
    """The offsets in early.txt (`0xOFFSET  reason`)."""
    return {int(line.split()[0], 16) for line in Path(path).read_text().splitlines() if line.strip() and not line.startswith("#")}


class Layout:
    """Which bytes of the code stay in flash (raw) and which move."""

    def __init__(self, functions, early, code_end=CODE_END, range_luis=RANGE_BOUND_LUIS):
        self.code_end = code_end
        self.range_luis = range_luis
        self.funcs = [f for f in functions if f[0] < code_end]
        starts = {f[0] for f in self.funcs}
        missing = sorted(set(early) - starts)
        if missing:
            raise RelocError("early.txt names %s, which are not function starts" % ", ".join("%#x" % m for m in missing))
        self.early = set(early)
        self.raw = bytearray(code_end)
        self.raw_funcs = []
        self.moved_funcs = []
        for off, size, name in self.funcs:
            if name.startswith("data_") or off in self.early:
                self.raw[off:off + size] = b"\1" * size
                if not name.startswith("data_"):
                    self.raw_funcs.append((off, size))
            else:
                self.moved_funcs.append((off, size))
        self.raw_size = dict(self.raw_funcs)
        self.starts = sorted(starts)

    def moved(self, off):
        return 0 <= off < self.code_end and not self.raw[off]

    def function_at(self, off):
        i = bisect.bisect_right(self.starts, off) - 1
        return self.starts[i]

    def function_range(self, start):
        for off, size, _ in self.funcs:
            if off == start:
                return off, off + size
        raise KeyError(start)


# ---- MIPS: the few encodings the scan needs ---------------------------------------------------------------------------------

def lui(rt, imm):
    return 0x3C000000 | rt << 16 | imm & 0xFFFF


def ori(rt, rs, imm):
    return 0x34000000 | rs << 21 | rt << 16 | imm & 0xFFFF


JR_AT = 0x00200008
AT = 1


def sext16(v):
    v &= 0xFFFF
    return v - 0x10000 if v & 0x8000 else v


def dest(w):
    """The general register an instruction writes, or None."""
    op = w >> 26
    rs, rt, rd, funct = w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 63
    if op == 0:
        if funct in (0x08, 0x0C, 0x0D, 0x0F, 0x11, 0x13, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F) or funct >= 0x30:
            return None
        return rd
    if op == 1:
        return 31 if rt in (0x10, 0x11, 0x12, 0x13) else None
    if op == 3:
        return 31
    if op in (2, 4, 5, 6, 7, 0x14, 0x15, 0x16, 0x17):
        return None
    if op in (0x10, 0x11, 0x12, 0x13):
        return rt if rs in (0, 1, 2, 3) and not (op == 0x10 and w & 0x02000000) else None
    if 0x28 <= op <= 0x2F or op in (0x31, 0x35, 0x39, 0x3D, 0x3E, 0x3F):
        return None
    return rt


def is_call(w):
    op, funct = w >> 26, w & 63
    return op == 3 or (op == 0 and funct == 9) or (op == 1 and w >> 16 & 31 in (0x10, 0x11))


def address_use(w):
    """(base register, offset) when a load or store forms an address from a register."""
    op = w >> 26
    if 0x20 <= op <= 0x2F or 0x30 <= op <= 0x3F or op in (0x1A, 0x1B):
        return w >> 21 & 31, sext16(w)
    return None


# A call keeps the saved registers, the stack, the global pointer and the frame pointer; the rest is the callee's.
CALL_CLOBBER = tuple(r for r in range(1, 32) if r not in (16, 17, 18, 19, 20, 21, 22, 23, 28, 29, 30))


class Known:
    """What the forward pass holds of a register: a 32-bit constant and the lui words it came from."""
    __slots__ = ("value", "origins")

    def __init__(self, value, origins):
        self.value = value & 0xFFFFFFFF
        self.origins = origins


def alias_offset(value):
    """The flash offset when `value` is a flash alias (cached or uncached), else None."""
    for a in ALIASES:
        if a <= value < a + FLASH_BYTES:
            return value - a
    return None


def merge(states):
    """The registers that every state holds as one constant, with the origins of all of them."""
    states = [s for s in states if s is not None]
    if not states:
        return {}
    out = {}
    for r, k in states[0].items():
        same = [s[r] for s in states if r in s and s[r].value == k.value]
        if len(same) == len(states):
            out[r] = Known(k.value, frozenset().union(*(x.origins for x in same)))
    return out


def branch_target(w, at):
    """(target, unconditional) of a PC-relative branch at `at`, else None."""
    op = w >> 26
    if op in (4, 5, 6, 7, 0x14, 0x15, 0x16, 0x17) or (op == 1 and w >> 16 & 31 in (0, 1, 2, 3, 0x10, 0x11, 0x12, 0x13)):
        return at + 4 + sext16(w) * 4, op == 4 and w >> 21 & 31 == 0 and w >> 16 & 31 == 0
    return None


def scan_luis(image, lo, hi):
    """{lui offset: set of constants it forms through the instructions that follow, in this function}. The pass follows the
    function's forward branches, so a lui in a branch's delay slot reaches the code at the branch's target."""
    regs = {}
    uses = {}
    pending = {}
    clobber_after = False
    ends_path = False       # the instruction before this one's delay slot ended the path: only a label reaches what follows
    delay_of = None         # (target, unconditional) of the branch whose delay slot is this instruction
    jump_next = False       # the previous instruction was j or jr
    note = lambda k, v: [uses.setdefault(o, set()).add(v) for o in k.origins]
    at = lo
    while at < hi:
        if at in pending:
            regs = merge([regs if not ends_path else None] + pending.pop(at))
            ends_path = False
        elif ends_path:
            regs, ends_path = {}, False
        w = be(image, at)
        in_jump_slot, jump_next = jump_next, False
        op, rs, rt, rd = w >> 26, w >> 21 & 31, w >> 16 & 31, w >> 11 & 31
        known = lambda r: regs.get(r) if r else Known(0, frozenset())
        if op == 0x0F:
            regs[rt] = Known(w << 16, frozenset((at,)))
        elif op in (8, 9, 0x19, 0x0D, 0x0C, 0x0E) and known(rs):
            a, imm = known(rs), w & 0xFFFF
            v = {8: a.value + sext16(imm), 9: a.value + sext16(imm), 0x19: a.value + sext16(imm), 0x0D: a.value | imm, 0x0C: a.value & imm,
                 0x0E: a.value ^ imm}[op] & 0xFFFFFFFF
            regs[rt] = Known(v, a.origins)
            note(a, v)
        elif op == 0 and w & 63 in (0x21, 0x25, 0x23, 0x24, 0x26, 0x2D, 0x2F) and known(rs) and known(rt):
            a, b = known(rs), known(rt)
            f = w & 63
            v = {0x21: a.value + b.value, 0x25: a.value | b.value, 0x23: a.value - b.value, 0x24: a.value & b.value, 0x26: a.value ^ b.value,
                 0x2D: a.value | b.value, 0x2F: a.value - b.value}[f] & 0xFFFFFFFF
            regs[rd] = Known(v, a.origins | b.origins)
            note(a, v)
            note(b, v)
        else:
            use = address_use(w)
            if use and known(use[0]):
                note(known(use[0]), (known(use[0]).value + use[1]) & 0xFFFFFFFF)
            d = dest(w)
            if d is not None:
                regs.pop(d, None)
        regs.pop(0, None)
        if delay_of is not None:                      # this was a delay slot: the branch's target gets the state it leaves
            target, uncond = delay_of
            if lo <= target < hi:
                pending.setdefault(target, []).append(dict(regs))
            ends_path = uncond or ends_path
            delay_of = None
        ends_path = ends_path or in_jump_slot
        if clobber_after:
            for r in CALL_CLOBBER:
                regs.pop(r, None)
            clobber_after = False
        bt = branch_target(w, at)
        if bt:
            delay_of = bt
        elif w >> 26 == 2 or (w >> 26 == 0 and w & 63 == 8):
            jump_next = True                           # j and jr: nothing falls through, after the delay slot
        if is_call(w):
            clobber_after = True
        at += 4
    return uses


# ---- the plan ---------------------------------------------------------------------------------------------------------------

class Plan:
    """What relocating an image edits, before any byte is written."""

    def __init__(self, image, layout):
        self.image = image
        self.layout = layout
        self.code_jumps = []        # (at, kind, target offset) in moved code
        self.raw_to_moved = []      # (at, kind, target offset) in raw code
        self.luis = {}              # lui offset -> 'shift'
        self.raw_luis = []          # luis in raw code that name moved code
        self.unresolved = []        # (lui offset, constants)
        self.words = []             # (at, target offset) data words
        self.leaves = []            # (at, target): a branch or jump that leaves its function across the raw/moved line
        self.veneers = set()
        self.scan()

    def target_class(self, off):
        if off is None:
            return "other"
        if off >= self.layout.code_end:
            return "data"
        return "moved" if self.layout.moved(off) else "raw"

    def scan(self):
        image, layout = self.image, self.layout
        for off, size, name in layout.funcs:
            if name.startswith("data_"):
                continue
            src_raw = off in layout.early
            for at in range(off, off + size, 4):
                w = be(image, at)
                op = w >> 26
                if op in (2, 3):
                    t = ((w & 0x3FFFFFF) << 2) & 0x0FFFFFFF
                    toff = t - (ALIASES[0] & 0x0FFFFFFF)
                    if not 0 <= toff < FLASH_BYTES:
                        continue
                    (self.raw_to_moved if src_raw else self.code_jumps).append((at, "jal" if op == 3 else "j", toff))
                elif op in (4, 5, 6, 7, 0x14, 0x15, 0x16, 0x17) or (op == 1 and (w >> 16 & 31) in (0, 1, 2, 3, 0x10, 0x11, 0x12, 0x13)):
                    t = at + 4 + sext16(w) * 4
                    if not off <= t < off + size and 0 <= t < layout.code_end and layout.raw[t] != layout.raw[at]:
                        self.leaves.append((at, t))
            uses = scan_luis(image, off, off + size)
            for lui_at, vals in uses.items():
                hi = be(image, lui_at) & 0xFFFF
                if not (0x9FC0 <= hi <= 0x9FC8 or 0xBFC0 <= hi <= 0xBFC8):
                    continue
                classes = {self.target_class(alias_offset(v)) for v in vals if alias_offset(v) is not None}
                if lui_at in layout.range_luis:
                    self.luis[lui_at] = "range"
                elif classes == {"moved"}:
                    self.luis[lui_at] = "shift"
                    if src_raw:
                        self.raw_luis.append(lui_at)
                elif "moved" in classes:
                    self.unresolved.append((lui_at, sorted(vals)))
        if self.raw_to_moved:
            self.veneers = {t for _, _, t in self.raw_to_moved if layout.moved(t)}
        for at in range(layout.code_end, FLASH_BYTES, 4):
            w = be(image, at)
            toff = alias_offset(w)
            if toff is not None and layout.moved(toff):
                self.words.append((at, toff))

    def census(self):
        c = {}
        L = self.layout
        for at, kind, toff in self.code_jumps:
            k = ("jal/j in moved code", "to " + self.target_class(toff))
            c[k] = c.get(k, 0) + 1
        for at, kind, toff in self.raw_to_moved:
            k = ("jal/j in raw code", "to " + self.target_class(toff))
            c[k] = c.get(k, 0) + 1
        c[("lui constants naming moved code", "in moved code")] = sum(1 for v in self.luis.values() if v == "shift") - len(self.raw_luis)
        c[("lui constants naming moved code", "in raw code")] = len(self.raw_luis)
        c[("lui range bounds", "")] = sum(1 for v in self.luis.values() if v == "range")
        c[("lui constants that disagree", "")] = len(self.unresolved)
        c[("data words naming moved code", "")] = len(self.words)
        c[("branches across the raw/moved line", "")] = len(self.leaves)
        c[("veneers in flash", "")] = len(self.veneers)
        c[("bytes in flash", "raw code")] = sum(s for _, s in L.raw_funcs)
        c[("bytes in flash", "moved to RAM")] = sum(s for _, s in L.moved_funcs)
        return c


# ---- relocate and undo ------------------------------------------------------------------------------------------------------

def shift_alias(value):
    off = alias_offset(value)
    base = value - off
    return (K0 if base == ALIASES[0] else K1) | RAM_PHYS + off


def trampoline(off):
    """Words that jump to the flash original of a raw function at `off` (the cached alias)."""
    target = ALIASES[0] + off
    return [lui(AT, target >> 16), ori(AT, AT, target), JR_AT, 0]


def veneer(off):
    """Words that jump to the RAM copy of the moved code at `off` (the uncached alias, like the reset path that reaches them)."""
    target = K1 | RAM_PHYS + off
    return [lui(AT, target >> 16), ori(AT, AT, target), JR_AT, 0]


class Result:
    def __init__(self, ram, flash, edits, plan):
        self.ram, self.flash, self.edits, self.plan = ram, flash, edits, plan


def relocate(image, layout, plan=None, patches=None):
    """The RAM image (CODE_END bytes at RAM_PHYS), the flash with the moved code erased, and the edits as
    (where, offset, original word, new word), where is "ram", "flash" or "veneer". `patches` is {offset: (word, new word)} for
    moved code (RETYPE for the real image); a word that is not the one named refuses the image."""
    if len(image) != FLASH_BYTES:
        raise RelocError("the image is %d bytes, not %d" % (len(image), FLASH_BYTES))
    plan = plan or Plan(image, layout)
    if plan.unresolved:
        raise RelocError("a lui forms constants that disagree about moved code: " + "; ".join(
            "%#x -> %s" % (a, " ".join("%#x" % v for v in vs)) for a, vs in plan.unresolved))
    # A moved function that calls or branches to a raw one lands on a trampoline in RAM at the raw function's offset.
    tramps = set()
    for at, kind, toff in plan.code_jumps:
        if toff < layout.code_end and not layout.moved(toff):
            tramps.add(toff)
    for at, t in plan.leaves:
        if layout.moved(at) and not layout.moved(t):
            tramps.add(t)
        elif not layout.moved(at):
            raise RelocError("raw code at %#x branches into moved code at %#x" % (at, t))
    for t in tramps:
        if layout.raw_size.get(t, 0) < TRAMPOLINE:
            raise RelocError("moved code reaches %#x, which is not a raw function of %d bytes or more" % (t, TRAMPOLINE))
    ram = bytearray(layout.code_end)
    flash = bytearray(image)
    edits = []
    for off, size in layout.moved_funcs:
        ram[off:off + size] = image[off:off + size]
        flash[off:off + size] = b"\xff" * size
    for off in sorted(tramps):
        for i, w in enumerate(trampoline(off)):
            put(ram, off + 4 * i, w)

    def edit(where, buf, at, new):
        old = be(buf, at)
        put(buf, at, new)
        edits.append((where, at, old, new))

    for at, kind, toff in plan.code_jumps:
        if toff < layout.code_end:
            edit("ram", ram, at, be(image, at) & 0xFC000000 | (RAM_PHYS + toff) >> 2 & 0x3FFFFFF)
    for lui_at in plan.luis:
        w = be(image, lui_at)
        new = w & 0xFFFF0000 | (w + DELTA_HI) & 0xFFFF
        if layout.moved(lui_at):
            edit("ram", ram, lui_at, new)
        else:
            edit("flash", flash, lui_at, new)
    for at, toff in plan.words:
        edit("flash", flash, at, shift_alias(be(image, at)))
    for at, (old, new) in sorted((patches or {}).items()):
        if not layout.moved(at) or be(image, at) != old:
            raise RelocError("the word at %#x is not %#x in moved code: this is not the image the patch is for" % (at, old))
        edit("ram", ram, at, new)
    for toff in sorted(plan.veneers):
        if not all(layout.moved(o) for o in range(toff, toff + VENEER, 4)):
            raise RelocError("no room for a veneer at %#x" % toff)
        for i, w in enumerate(veneer(toff)):
            put(flash, toff + 4 * i, w)
        edits.append(("veneer", toff, 0, be(flash, toff)))
    return Result(bytes(ram), bytes(flash), edits, plan)


def undo(result, layout):
    """SGI's image back from the relocated pair: the edits reversed, the moved code copied home, the raw bytes from flash."""
    img = bytearray(result.flash)
    for off, size in layout.moved_funcs:
        img[off:off + size] = result.ram[off:off + size]
    for where, at, old, new in reversed(result.edits):
        if where == "veneer":
            continue
        if be(img, at) != new:
            raise RelocError("%s word at %#x is %#x, the edit says %#x" % (where, at, be(img, at), new))
        put(img, at, old)
    return bytes(img)


def dangling(result, layout):
    """Flash code that something still names although it was cleared: [(where, at, flash offset)] for jumps, data words and constants
    built from a lui. A veneer entry is not dangling."""
    left = []
    veneers = result.plan.veneers
    flash, ram = result.flash, result.ram

    def check(where, at, toff):
        if layout.moved(toff) and toff not in veneers:
            left.append((where, at, toff))

    for buf, where, spans in ((flash, "flash", layout.raw_funcs), (ram, "ram", layout.moved_funcs)):
        for off, size in spans:
            for at in range(off, off + size, 4):
                w = be(buf, at)
                if w >> 26 in (2, 3):
                    t = ((w & 0x3FFFFFF) << 2) & 0x0FFFFFFF
                    if where == "flash" and 0 <= t - 0x0FC00000 < FLASH_BYTES:
                        check(where, at, t - 0x0FC00000)
                    if where == "ram" and not RAM_PHYS <= t < RAM_PHYS + layout.code_end:
                        left.append((where, at, t))
    for at in range(layout.code_end, FLASH_BYTES, 4):
        toff = alias_offset(be(flash, at))
        if toff is not None:
            check("data", at, toff)
    for buf, where, spans in ((flash, "flash", layout.raw_funcs), (ram, "ram", layout.moved_funcs)):
        for off, size in spans:
            for lui_at, values in scan_luis(buf, off, off + size).items():
                for v in values:
                    toff = alias_offset(v)
                    if toff is not None:
                        check(where, lui_at, toff)
    return left


def main(argv):
    if len(argv) != 5 or argv[1] not in ("census", "check"):
        raise SystemExit(__doc__)
    image = Path(argv[2]).read_bytes()
    layout = Layout(load_functions(argv[3]), load_early(argv[4]))
    plan = Plan(image, layout)
    if argv[1] == "census":
        for (what, kind), n in sorted(plan.census().items()):
            print("%-36s %-14s %6d" % (what, kind, n))
        for at, vals in plan.unresolved:
            print("disagree %#x: %s" % (at, " ".join("%#x" % v for v in vals)))
        return 0
    result = relocate(image, layout, plan, RETYPE)
    if undo(result, layout) != image:
        raise SystemExit("ip22reloc: undoing the relocation does not give the image back")
    left = dangling(result, layout)
    for item in left:
        print("dangling %s %#x -> flash %#x" % item)
    print("ip22reloc: %d edits, undone to the original image; %d references left to cleared flash" % (len(result.edits), len(left)))
    return 1 if left else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
