#!/usr/bin/env python3
"""The Indy's or Indigo2's one-image flash: SGI's PROM (big-endian, for IRIX) and the little-endian PROM with the NT layer (for NT) in 512 KiB.

    ip22dual.py image [--board indigo2] BE_IMAGE LE_ELF LAYER UNPACK_ELF [HOOK_ELF] OUT [--functions F] [--early F]
    ip22dual.py check [--board indigo2] FLASH BE_IMAGE LE_ELF LAYER UNPACK_ELF [HOOK_ELF] [--functions F] [--early F]
    ip22dual.py unpack-at | le-env | hook-env           the numbers the builds are linked with

BE_IMAGE is SGI's 512 KiB IP24 5.3 Rev B10 image (the one ip22/prom/functions.txt describes) or, for the Indigo2, the IP22 5.3 Rev E image
(functions-reve.txt, early-reve.txt; each board has its own HOOK_ELF). LE_ELF the little-endian PROM built for the
flash offset LE_AT (`LE_AT=0x20000 LE_ROOM=0x8000 FEATURES=dual-image ip22/prom/build.sh --order le`), LAYER devarc's `ip22chain` layer and
UNPACK_ELF `ip22/prom/unpack`'s build for UNPACK_AT, HOOK_ELF `ip22/prom/hook`'s build for HOOK_AT (`ip22dual.py hook-env --board B` prints HOOK_AT and PRINTF_AT).

The CPU's first fetch is the reset vector, and a word of the PROM is the same instruction to a CPU of either byte order (chips
platforms/ip22/dual-boot.md), so the first words of the vector table test Config.BE, as SGI's reset routine does, and send the CPU to its
own PROM. The four exception vectors at 0x200, 0x280, 0x300 and 0x380 do the same (they use k0, which SGI's default handler loads before it
uses it). The big-endian half is SGI's flash with the code that runs after main RAM is usable compressed (`ip22reloc.py`): the raw code, the
data past the code and a few veneers stay where they are, the unpacker sits at UNPACK_AT and SGI's `j 0x2000` into the main routine lands on a
veneer to it. The os_type hook is the one place SGI's code is changed: the call from the board bring-up to the automatic boot goes to a veneer in
a hole of the RAM image, which calls the hook (BE code in the flash, `ostype.rs`) and then jumps on to the automatic boot. The little-endian half is `mkflash.py`'s: PROM, slot table and the layer in pieces, every word byte-reversed as the chip is
read (`flash_order`). SGI's data stays as SGI stored it, so the little-endian PROM reads its Newport tables with the lanes swapped.
"""
import argparse
import hashlib
import lzma
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[1] / "ip22" / "prom" / "tools"))
import ip22reloc as R  # noqa: E402
import layerslot  # noqa: E402
import mkflash  # noqa: E402

FLASH_BYTES = R.FLASH_BYTES
FLASH_BASE = 0xBFC00000
TABLE_AT = layerslot.TABLE["ip22"]
LE_AT = 0x20000                 # the little-endian PROM's reset path; its vectors follow at +0x200, +0x280, +0x300 and +0x380
LE_ROOM = 0x8000
UNPACK_AT = 0x49000             # the descriptor; the code is 0x40 on
UNPACK_ROOM = 0x1840
MAIN = 0x2000                   # SGI's main routine, where the reset routine's last jump lands
HOOK_AT = 0x28000               # the Indy's os_type hook, behind the little-endian PROM's room; its first word is the entry
HOOK_ROOM = 0x1800
BOARD_INIT = (0x1FF4, 0x2230)   # the Indy's board bring-up, whose call to the automatic boot is the hook's site
AUTOLOAD = 0xFB10               # the automatic boot: reads AutoLoad, prints the press-Esc hint, boots
PRINTF = 0x3CAC0                # SGI's printf, which the hook prints with
PROBS_PHYS = R.RAM_PHYS + 0x50000      # the decoder's model, past the code in the 640 KiB the PROM now owns (the Indigo2's code is longer: its own)
LZMA = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": 1, "lp": 2, "pb": 2, "dict_size": 1 << 20}]
MAGIC = b"IP22"
VECTORS = (0x000, 0x200, 0x280, 0x300, 0x380)
DISPATCH = 9 * 4
ROOT = HERE.parents[1] / "ip22" / "prom"


class PackError(Exception):
    pass


class Board:
    """What differs between the Indy's image and the Indigo2's: the function lists, where the code ends, the sites the move patches and
    whether SGI's half carries the os_type hook."""

    def __init__(self, name, image, functions, early, code_end, range_luis, retype, main, probs_phys, hook, le_at=LE_AT, stream_end=UNPACK_AT,
                 hook_range=BOARD_INIT, autoload=AUTOLOAD, printf=PRINTF, hook_at=HOOK_AT):
        self.name, self.image, self.functions, self.early = name, image, functions, early
        self.code_end, self.range_luis, self.retype, self.main, self.probs_phys, self.hook = code_end, range_luis, retype, main, probs_phys, hook
        self.le_at, self.stream_end = le_at, stream_end
        self.hook_range, self.autoload, self.printf, self.hook_at = hook_range, autoload, printf, hook_at


INDY = Board("indy", "IP24 5.3 Rev B10", "functions.txt", "early.txt", R.CODE_END, R.RANGE_BOUND_LUIS, R.RETYPE, MAIN, PROBS_PHYS, True)
# The Indigo2's compressed code is 125,892 bytes, which only the free run 0x1a650..0x40470 holds (an inline text block follows at 0x4047c),
# so its stream ends there and the little-endian PROM sits above it. Its main routine (0x21a0 to 0x24a8) calls the automatic boot (0x10240) twice: after
# a failed power-on test with diagmode=dc (0x2424), and at the end of the normal case (0x2490), which is the hook's site. Its printf is at 0x44d40, and the
# hook sits in free flash at 0x5000 (the Indy's 0x28000 is inside the Indigo2's stream).
INDIGO2 = Board("indigo2", "IP22 5.3 Rev E", "functions-reve.txt", "early-reve.txt", R.CODE_END_REVE, R.RANGE_BOUND_LUIS_REVE, R.RETYPE_REVE, 0x21A0,
                R.RAM_PHYS + 0x54000, True, le_at=0x41000, stream_end=0x40470, hook_range=(0x2468, 0x24A8), autoload=0x10240, printf=0x44D40, hook_at=0x5000)
BOARDS = {b.name: b for b in (INDY, INDIGO2)}


def be(buf, at):
    return struct.unpack_from(">I", buf, at)[0]


def put(buf, at, word):
    struct.pack_into(">I", buf, at, word)


def mfc0_config(rt):
    return 0x40000000 | rt << 16 | 16 << 11


def andi(rt, rs, imm):
    return 0x30000000 | rs << 21 | rt << 16 | imm


def j(off):
    return 0x08000000 | (FLASH_BASE + off) >> 2 & 0x3FFFFFF


def dispatcher(stock, le_entry):
    """The nine words that replace a vector: a CPU with Config.BE set takes SGI's jump (`stock`), one without it the little-endian
    PROM's `le_entry` (a flash offset)."""
    return [mfc0_config(26), 0, andi(26, 26, 0x8000), 0x13400003, 0, stock, 0, j(le_entry), 0]


def jal(target):
    return 0x0C000000 | target >> 2 & 0x3FFFFFF


def hook_site(image, board=INDY):
    """The offset and word of the one `jal` to the automatic boot in the board bring-up."""
    sites = [(o, be(image, o)) for o in range(*board.hook_range, 4) if be(image, o) == jal(FLASH_BASE + board.autoload)]
    if len(sites) != 1:
        raise PackError("the board bring-up calls the automatic boot %d times, not once" % len(sites))
    return sites[0]


def veneer_words(at, board=INDY):
    """The veneer for the hook's site: calls the hook in flash from a frame of its own, restores `ra` (which the board bring-up's call
    set) and jumps, in the caller's own 256 MiB region, to the automatic boot. `at` is the veneer's RAM offset."""
    entry = FLASH_BASE + board.hook_at
    return [0x27BDFFE8, 0xAFBF0010, R.lui(R.AT, entry >> 16), R.ori(R.AT, R.AT, entry), 0x0020F809, 0,
            0x8FBF0010, 0x27BD0018, 0x08000000 | (R.RAM_PHYS + board.autoload) >> 2 & 0x03FFFFFF, 0]


def relocated(be_image, layout, board=INDY):
    """SGI's code in RAM form with the hook: the retype patch and the call to the veneer in the relocation, the veneer in the first
    hole of the RAM image that no moved function and no trampoline fills. A board without the hook is the plain relocation (hole None)."""
    if not board.hook:
        return R.relocate(be_image, layout, patches=board.retype), None
    probe = R.relocate(be_image, layout, patches=board.retype)
    need = 4 * len(veneer_words(0, board))
    hole = next((o for o in range(0x1000, layout.code_end - need, 16)
                 if probe.ram[o:o + need] == bytes(need) and not any(layout.moved(o + k) for k in range(0, need, 4))), None)
    if hole is None:
        raise PackError("no hole of %d bytes in the RAM image for the hook's veneer" % need)
    site, old = hook_site(be_image, board)
    rel = R.relocate(be_image, layout, patches={**board.retype, site: (old, jal(R.RAM_PHYS + hole))})
    ram = bytearray(rel.ram)
    for k, w in enumerate(veneer_words(hole, board)):
        put(ram, hole + 4 * k, w)
    return R.Result(bytes(ram), rel.flash, rel.edits, rel.plan), hole


def flash_order(buf):
    return mkflash.flash_order(bytes(buf))


class Flash:
    """The image being laid out: which flash is free to use, and which ranges hold little-endian data."""

    def __init__(self, relocated, layout):
        self.buf = bytearray(relocated.flash)
        self.layout = layout
        self.claimed = []
        self.little = []
        self.veneer_bytes = {v + k for v in relocated.plan.veneers for k in range(0, R.VENEER, 4)}

    def free(self, lo, hi):
        return (all(self.layout.moved(o) and o not in self.veneer_bytes for o in range(lo, hi, 4))
                and not any(a < hi and lo < b for a, b, _ in self.claimed))

    def write(self, at, data, what, little=False):
        data = bytes(data)
        end = (at + len(data) + 3) & ~3
        self.claim(at, end, what, little)
        self.buf[at:at + len(data)] = data

    def claim(self, lo, hi, what, little=False):
        if not self.free(lo, hi):
            raise PackError("%s at %#x..%#x is not free flash" % (what, lo, hi))
        self.claimed.append((lo, hi, what))
        if little:
            self.little.append((lo, hi))

    def runs(self, lo):
        """[(start, end)] of the free flash from `lo` on, in 16-byte steps."""
        out, start = [], None
        for o in range(lo, self.layout.code_end, 16):
            if self.free(o, o + 16):
                start = o if start is None else start
            elif start is not None:
                out.append((start, o))
                start = None
        if start is not None:
            out.append((start, self.layout.code_end))
        return out


def unpacker(elf):
    """(flash offset, code) from a big-endian ELF32's executable segment."""
    if elf[:4] != b"\x7fELF" or elf[4] != 1 or elf[5] != 2:
        raise PackError("the unpacker is not a big-endian ELF32")
    phoff, = struct.unpack_from(">I", elf, 0x1C)
    phentsize, phnum = struct.unpack_from(">HH", elf, 0x2A)
    for i in range(phnum):
        p_type, offset, vaddr, _, filesz, _, flags, _ = struct.unpack_from(">8I", elf, phoff + i * phentsize)
        if p_type == 1 and flags & 1 and filesz:
            return vaddr - FLASH_BASE, elf[offset:offset + filesz]
    raise PackError("the unpacker has no executable segment")


def le_code(elf, board=INDY):
    """[(flash offset, bytes)] of the little-endian PROM, which must sit in le_at..le_at+LE_ROOM on whole words."""
    out = [(v - FLASH_BASE, d) for v, d in mkflash.segments(elf)]
    if not out or any(o % 4 for o, _ in out) or min(o for o, _ in out) != board.le_at or max(o + len(d) for o, d in out) > board.le_at + LE_ROOM:
        raise PackError("the little-endian PROM is not linked at %#x within %#x bytes (LE_AT, LE_ROOM: ip22dual.py le-env)" % (board.le_at, LE_ROOM))
    return out


def load(root=ROOT, functions=None, early=None, board=INDY):
    return R.Layout(R.load_functions(functions or root / board.functions), R.load_early(early or root / board.early), board.code_end, board.range_luis)


def encode(ram):
    return lzma.compress(ram, format=lzma.FORMAT_RAW, filters=LZMA)


def decode(stream, size):
    return lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=LZMA).decompress(stream, max_length=size)


def hook_code(elf, board=INDY):
    """The hook's code from a big-endian ELF32 linked at HOOK_AT, with its entry at the start."""
    at, code = unpacker(elf)
    if at != board.hook_at or len(code) > HOOK_ROOM or struct.unpack_from(">I", elf, 0x18)[0] != FLASH_BASE + board.hook_at:
        raise PackError("the hook is at %#x with %d bytes and entry %#x; the packer has room for %#x.. and %d, entered at its start" % (
            at, len(code), struct.unpack_from(">I", elf, 0x18)[0], board.hook_at, HOOK_ROOM))
    return code


def build(be_image, layout, le_elf, layer, unpack_elf, hook_elf, board=INDY):
    """(flash image, report) for SGI's image, the little-endian PROM, the layer, the unpacker and the os_type hook (None on a board
    without it)."""
    if (hook_elf is None) == board.hook:
        raise PackError("the %s one-image flash %s an os_type hook" % (board.name, "needs" if board.hook else "has no"))
    rel, hole = relocated(be_image, layout, board)
    f = Flash(rel, layout)
    if board.hook:
        f.write(board.hook_at, hook_code(hook_elf, board), "the os_type hook")

    # SGI's jump into the main routine lands on a veneer; make it the unpacker's
    at, code = unpacker(unpack_elf)
    if at != UNPACK_AT + 0x40 or len(code) + 0x40 > UNPACK_ROOM:
        raise PackError("the unpacker is at %#x with %d bytes; the packer has room for %#x.. and %d" % (at, len(code), UNPACK_AT + 0x40, UNPACK_ROOM - 0x40))
    if board.main not in rel.plan.veneers:
        raise PackError("no raw code jumps to the main routine at %#x" % board.main)
    entry = FLASH_BASE + at
    for k, w in enumerate([R.lui(R.AT, entry >> 16), R.ori(R.AT, R.AT, entry), R.JR_AT, 0]):
        put(f.buf, board.main + 4 * k, w)

    stream = encode(rel.ram)
    stream_at = (board.stream_end - len(stream)) & ~15
    desc = MAGIC + struct.pack(">6I", stream_at, R.RAM_PHYS, layout.code_end, board.probs_phys, R.RAM_PHYS + board.main, len(stream))
    f.write(UNPACK_AT, desc, "the unpacker's descriptor")
    f.write(at, code, "the unpacker")
    f.write(stream_at, stream, "the compressed code")

    segs = le_code(le_elf, board)
    f.claim(board.le_at, board.le_at + LE_ROOM, "the little-endian PROM's room")
    for off, data in segs:
        f.buf[off:off + len(data)] = data
    f.little.append((board.le_at, max(o + len(d) for o, d in segs) + 3 & ~3))

    # the layer goes behind the slot table, in whatever flash is free, in order
    data = layerslot.blob("ip22", layer)
    f.claim(TABLE_AT, TABLE_AT + layerslot.TABLE_BYTES, "the slot table", little=True)
    pieces, left = [], len(data)
    for a, b in f.runs(TABLE_AT + layerslot.TABLE_BYTES):
        n = min(b - a, left)
        pieces.append((a, n))
        left -= n
        if not left:
            break
    if left:
        raise PackError("the layer does not fit: %d bytes of it have no flash" % left)
    taken = 0
    for a, n in pieces:
        f.write(a, data[taken:taken + n], "the layer", little=True)
        taken += n
    table = layerslot.table(pieces)
    f.buf[TABLE_AT:TABLE_AT + len(table)] = table

    for v in VECTORS:
        first = be(be_image, v)
        if first >> 26 != 2 or any(not layout.raw[v + k] for k in range(0, 4 * len(dispatcher(0, 0)), 4)):
            raise PackError("the word at %#x is not SGI's jump in raw code" % v)
        for k, w in enumerate(dispatcher(first, board.le_at + v)):
            put(f.buf, v + 4 * k, w)

    out = bytearray(f.buf)
    for a, b in f.little:
        out[a:b] = flash_order(out[a:b])
    free = sum(b - a for a, b in f.runs(0))
    return bytes(out), {"stream": len(stream), "stream_at": stream_at, "pieces": pieces, "free": free, "relocated": rel, "little": f.little, "hole": hole}


def check(flash, be_image, layout, le_elf, layer, unpack_elf, hook_elf, board=INDY):
    """[(what, ok, detail)] for `flash` against the parts it is made from."""
    res = []
    rel, hole = relocated(be_image, layout, board)
    if len(flash) != FLASH_BYTES:
        return [("the image is %d bytes" % len(flash), False, "not %d" % FLASH_BYTES)]
    d = bytes(flash[UNPACK_AT:UNPACK_AT + 0x40])
    stream, out, size, probs, entry, slen = struct.unpack(">6I", d[4:28])
    ok = d[:4] == MAGIC and (out, size, probs, entry) == (R.RAM_PHYS, layout.code_end, board.probs_phys, R.RAM_PHYS + board.main)
    res.append(("the unpacker's descriptor", ok, "stream %d bytes at %#x" % (slen, stream)))
    try:
        ram = decode(bytes(flash[stream:stream + slen]), size)
    except lzma.LZMAError:
        ram = b""
    res.append(("the stream decodes to the relocated code", ram == rel.ram, "%d bytes" % len(ram)))
    # SGI's image from the flash and the decoded code, but for the vector windows (checked below) and the veneer the unpacker took
    home = bytearray(flash)
    window = 4 * len(dispatcher(0, 0))
    for v in VECTORS:
        home[v:v + window] = be_image[v:v + window]
    got = R.Result(ram, bytes(home), rel.edits, rel.plan)
    try:
        back = R.undo(got, layout)
    except R.RelocError as e:
        back, detail = b"", str(e)
    else:
        detail = "code, raw code and data"
    res.append(("SGI's image from the flash", back == be_image, detail))
    vectors = all(bytes(flash[v:v + window]) == b"".join(struct.pack(">I", w) for w in dispatcher(be(be_image, v), board.le_at + v)) for v in VECTORS)
    res.append(("the vectors dispatch on Config.BE", vectors, "%d vectors" % len(VECTORS)))
    hook = [R.lui(R.AT, (FLASH_BASE + UNPACK_AT + 0x40) >> 16), R.ori(R.AT, R.AT, FLASH_BASE + UNPACK_AT + 0x40), R.JR_AT, 0]
    res.append(("the main routine's veneer enters the unpacker", [be(flash, board.main + 4 * k) for k in range(4)] == hook, "at %#x" % board.main))
    if board.hook:
        code = hook_code(hook_elf, board)
        res.append(("the os_type hook", bytes(flash[board.hook_at:board.hook_at + len(code)]) == code, "%d bytes at %#x, called from a veneer at RAM offset %#x" % (len(code), board.hook_at, hole)))
    le = flash_order(flash)
    res.append(("the little-endian PROM", all(le[o:o + len(c)] == c for o, c in le_code(le_elf, board)), "at %#x" % board.le_at))
    res.append(("the layer through the slot table", layerslot.read(le, TABLE_AT) == layerslot.blob("ip22", layer), "%d bytes" % (len(layer) + layerslot.SLOT_PAGE)))
    return res


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("unpack-at")
    p = sub.add_parser("le-env")
    p.add_argument("--board", choices=sorted(BOARDS), default="indy")
    p = sub.add_parser("hook-env")
    p.add_argument("--board", choices=sorted(BOARDS), default="indy")
    for name in ("image", "check"):
        p = sub.add_parser(name)
        p.add_argument("--board", choices=sorted(BOARDS), default="indy")
        p.add_argument("paths", type=Path, nargs="+")
        p.add_argument("--functions", type=Path)
        p.add_argument("--early", type=Path)
    a = ap.parse_args(argv[1:])
    if a.cmd == "unpack-at":
        print("%#x" % UNPACK_AT)
        return 0
    if a.cmd == "le-env":
        print("LE_AT=%#x LE_ROOM=%#x" % (BOARDS[a.board].le_at, LE_ROOM))
        return 0
    if a.cmd == "hook-env":
        print("HOOK_AT=%#x PRINTF_AT=%#x" % (BOARDS[a.board].hook_at, 0xA0000000 | R.RAM_PHYS + BOARDS[a.board].printf))
        return 0
    board = BOARDS[a.board]
    names = (["flash"] if a.cmd == "check" else []) + ["be", "le", "layer", "unpack"] + (["hook"] if board.hook else []) + (["out"] if a.cmd == "image" else [])
    if len(a.paths) != len(names):
        ap.error("%s on the %s takes %s, not %d paths" % (a.cmd, board.name, " ".join(n.upper() for n in names), len(a.paths)))
    given = dict(zip(names, a.paths))
    layout = load(functions=a.functions, early=a.early, board=board)
    parts = [given[n].read_bytes() for n in ("be", "le", "layer", "unpack")] + [given["hook"].read_bytes() if board.hook else None]
    try:
        if a.cmd == "image":
            img, rep = build(parts[0], layout, *parts[1:], board=board)
            given["out"].write_bytes(img)
            print("%s  %s  (code %d bytes compressed to %d, layer in %d pieces, %d bytes free)" % (
                hashlib.sha256(img).hexdigest(), given["out"], layout.code_end, rep["stream"], len(rep["pieces"]), rep["free"]))
            return 0
        res = check(given["flash"].read_bytes(), parts[0], layout, *parts[1:], board=board)
    except (PackError, R.RelocError) as e:
        print("ip22dual: %s" % e, file=sys.stderr)
        return 1
    for what, ok, detail in res:
        print("%-46s %s  %s" % (what, "ok" if ok else "FAIL", detail))
    return 0 if all(ok for _, ok, _ in res) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
