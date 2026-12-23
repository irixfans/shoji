#!/usr/bin/env python3
"""The Indy's or Indigo2's one-image flash: SGI's PROM (big-endian, for IRIX) and the little-endian PROM with the NT layer (for NT) in 512 KiB.

    ip22dual.py image [--board indigo2] BE_IMAGE LE_ELF LAYER UNPACK_ELF OUT [--functions F] [--early F] [--express DIR]
    ip22dual.py check [--board indigo2] FLASH BE_IMAGE LE_ELF LAYER UNPACK_ELF [--functions F] [--early F] [--express DIR]
    ip22dual.py unpack-at | le-env                      the numbers the builds are linked with

BE_IMAGE is SGI's 512 KiB IP24 5.3 Rev B10 image (the one ip22/prom/functions.txt describes) or, for the Indigo2, the IP22 5.3 Rev E image
(functions-reve.txt, early-reve.txt). LE_ELF the little-endian PROM built for the
flash offset LE_AT (`LE_AT=0x20000 LE_ROOM=0x8000 FEATURES=dual-image ip22/prom/build.sh --order le`), LAYER devarc's `ip22chain` layer and
UNPACK_ELF `ip22/prom/unpack`'s build for UNPACK_AT.

The CPU's first fetch is the reset vector, and a word of the PROM is the same instruction to a CPU of either byte order (chips
platforms/ip22/dual-boot.md), so the first words of the vector table test Config.BE, as SGI's reset routine does, and send the CPU to its
own PROM. The four exception vectors at 0x200, 0x280, 0x300 and 0x380 do the same (they use k0, which SGI's default handler loads before it
uses it). The big-endian half is SGI's flash with the code that runs after main RAM is usable compressed (`ip22reloc.py`): the raw code, the
data past the code and a few veneers stay where they are, the unpacker sits at UNPACK_AT and SGI's `j 0x2000` into the main routine lands on a
veneer to it. SGI's automatic boot is not touched: it loads the program `OSLoader` names, and `nt` there is `chainload/ip22`'s boot program, which flips the CPU
to the little-endian half. The little-endian half is `mkflash.py`'s: PROM, slot table and the layer in pieces, every word byte-reversed as the chip is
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
PROBS_PHYS = R.RAM_PHYS + 0x50000      # the decoder's model, past the code in the 640 KiB the PROM now owns (the Indigo2's code is longer: its own)
LZMA = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": 1, "lp": 2, "pb": 2, "dict_size": 1 << 20}]
MAGIC = b"IP22"
VECTORS = (0x000, 0x200, 0x280, 0x300, 0x380)
DISPATCH = 9 * 4
ROOT = HERE.parents[1] / "ip22" / "prom"
# The Express board's four files (console HQ2 and GE7 images, 60 and 72 Hz timing) are a second slot, its table right after the layer's:
# a head of four big-endian lengths, then the files in that order. The PROM copies them to where the HAL reads them (ip22/prom, le.rs).
EXPRESS_FILES = ("gr2hq2", "gr2ge7", "gr2t60", "gr2t72")
EXPRESS_TABLE_AT = TABLE_AT + layerslot.TABLE_BYTES
EXPRESS_SIZES = (0x1000, 0x3000, 0x1000, 0x1000)


class PackError(Exception):
    pass


class Board:
    """What differs between the Indy's image and the Indigo2's: the function lists, where the code ends and the sites the move patches."""

    def __init__(self, name, image, functions, early, code_end, range_luis, retype, main, probs_phys, le_at=LE_AT, stream_end=UNPACK_AT):
        self.name, self.image, self.functions, self.early = name, image, functions, early
        self.code_end, self.range_luis, self.retype, self.main, self.probs_phys = code_end, range_luis, retype, main, probs_phys
        self.le_at, self.stream_end = le_at, stream_end


INDY = Board("indy", "IP24 5.3 Rev B10", "functions.txt", "early.txt", R.CODE_END, R.RANGE_BOUND_LUIS, R.RETYPE, MAIN, PROBS_PHYS)
# The Indigo2's compressed code is 125,892 bytes, which only the free run 0x1a650..0x40470 holds (an inline text block follows at 0x4047c),
# so its stream ends there and the little-endian PROM sits above it.
INDIGO2 = Board("indigo2", "IP22 5.3 Rev E", "functions-reve.txt", "early-reve.txt", R.CODE_END_REVE, R.RANGE_BOUND_LUIS_REVE, R.RETYPE_REVE, 0x21A0,
                R.RAM_PHYS + 0x54000, le_at=0x41000, stream_end=0x40470)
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


def express_blob(files):
    """The Express slot's contents for the four files, in EXPRESS_FILES order."""
    if len(files) != 4 or any(not 0 < len(f) <= room for f, room in zip(files, EXPRESS_SIZES)):
        raise PackError("the Express files are not four files of 1 to %s bytes" % "/".join(str(r) for r in EXPRESS_SIZES))
    return struct.pack(">4I", *(len(f) for f in files)) + b"".join(files)


def read_express(directory):
    """The user's four Express files from `directory`, in EXPRESS_FILES order."""
    try:
        return [(Path(directory) / n).read_bytes() for n in EXPRESS_FILES]
    except OSError as e:
        raise PackError("the Express files: %s" % e)


def place(f, data, start, what):
    """Writes `data` into the free flash from `start` on, in order, and returns the pieces."""
    pieces, left = [], len(data)
    for a, b in f.runs(start):
        n = min(b - a, left)
        pieces.append((a, n))
        left -= n
        if not left:
            break
    if left:
        raise PackError("%s does not fit: %d bytes of it have no flash" % (what, left))
    taken = 0
    for a, n in pieces:
        f.write(a, data[taken:taken + n], what, little=True)
        taken += n
    return pieces


def build(be_image, layout, le_elf, layer, unpack_elf, board=INDY, express=None):
    """(flash image, report) for SGI's image, the little-endian PROM, the layer and the unpacker. `express` is the user's four files, if any."""
    rel = R.relocate(be_image, layout, patches=board.retype)
    f = Flash(rel, layout)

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

    # the layer goes behind the slot table, in whatever flash is free, in order; the Express files, when there are any, have a table of their own after it
    data = layerslot.blob("ip22", layer)
    f.claim(TABLE_AT, TABLE_AT + layerslot.TABLE_BYTES, "the slot table", little=True)
    start = TABLE_AT + layerslot.TABLE_BYTES
    if express:
        f.claim(EXPRESS_TABLE_AT, EXPRESS_TABLE_AT + layerslot.TABLE_BYTES, "the Express slot table", little=True)
        start = EXPRESS_TABLE_AT + layerslot.TABLE_BYTES
    pieces = place(f, data, start, "the layer")
    table = layerslot.table(pieces)
    f.buf[TABLE_AT:TABLE_AT + len(table)] = table
    if express:
        xdata = express_blob(express)
        xpieces = place(f, xdata, start, "the Express files")
        xtable = layerslot.table(xpieces)
        f.buf[EXPRESS_TABLE_AT:EXPRESS_TABLE_AT + len(xtable)] = xtable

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
    return bytes(out), {"stream": len(stream), "stream_at": stream_at, "pieces": pieces, "free": free, "relocated": rel, "little": f.little}


def check(flash, be_image, layout, le_elf, layer, unpack_elf, board=INDY, express=None):
    """[(what, ok, detail)] for `flash` against the parts it is made from."""
    res = []
    rel = R.relocate(be_image, layout, patches=board.retype)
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
    enter = [R.lui(R.AT, (FLASH_BASE + UNPACK_AT + 0x40) >> 16), R.ori(R.AT, R.AT, FLASH_BASE + UNPACK_AT + 0x40), R.JR_AT, 0]
    res.append(("the main routine's veneer enters the unpacker", [be(flash, board.main + 4 * k) for k in range(4)] == enter, "at %#x" % board.main))
    le = flash_order(flash)
    res.append(("the little-endian PROM", all(le[o:o + len(c)] == c for o, c in le_code(le_elf, board)), "at %#x" % board.le_at))
    res.append(("the layer through the slot table", layerslot.read(le, TABLE_AT) == layerslot.blob("ip22", layer), "%d bytes" % (len(layer) + layerslot.SLOT_PAGE)))
    if express:
        res.append(("the Express files through their slot table", layerslot.read(le, EXPRESS_TABLE_AT) == express_blob(express), "%d bytes" % (16 + sum(len(x) for x in express))))
    return res


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("unpack-at")
    p = sub.add_parser("le-env")
    p.add_argument("--board", choices=sorted(BOARDS), default="indy")
    for name in ("image", "check"):
        p = sub.add_parser(name)
        p.add_argument("--board", choices=sorted(BOARDS), default="indy")
        p.add_argument("paths", type=Path, nargs="+")
        p.add_argument("--functions", type=Path)
        p.add_argument("--early", type=Path)
        p.add_argument("--express", type=Path, help="the directory of the user's gr2hq2, gr2ge7, gr2t60 and gr2t72 (an Express board's files)")
    a = ap.parse_args(argv[1:])
    if a.cmd == "unpack-at":
        print("%#x" % UNPACK_AT)
        return 0
    if a.cmd == "le-env":
        print("LE_AT=%#x LE_ROOM=%#x" % (BOARDS[a.board].le_at, LE_ROOM))
        return 0
    board = BOARDS[a.board]
    names = (["flash"] if a.cmd == "check" else []) + ["be", "le", "layer", "unpack"] + (["out"] if a.cmd == "image" else [])
    if len(a.paths) != len(names):
        ap.error("%s on the %s takes %s, not %d paths" % (a.cmd, board.name, " ".join(n.upper() for n in names), len(a.paths)))
    given = dict(zip(names, a.paths))
    layout = load(functions=a.functions, early=a.early, board=board)
    parts = [given[n].read_bytes() for n in ("be", "le", "layer", "unpack")]
    try:
        express = read_express(a.express) if a.express else None
        if a.cmd == "image":
            img, rep = build(parts[0], layout, *parts[1:], board=board, express=express)
            given["out"].write_bytes(img)
            print("%s  %s  (code %d bytes compressed to %d, layer in %d pieces, %d bytes free)" % (
                hashlib.sha256(img).hexdigest(), given["out"], layout.code_end, rep["stream"], len(rep["pieces"]), rep["free"]))
            return 0
        res = check(given["flash"].read_bytes(), parts[0], layout, *parts[1:], board=board, express=express)
    except (PackError, R.RelocError) as e:
        print("ip22dual: %s" % e, file=sys.stderr)
        return 1
    for what, ok, detail in res:
        print("%-46s %s  %s" % (what, "ok" if ok else "FAIL", detail))
    return 0 if all(ok for _, ok, _ in res) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
