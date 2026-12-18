#!/usr/bin/env python3
"""Pack an IP27 PROM image so the PROM unpacks itself to RAM instead of copying itself.

    ip27pack.py HYBRID.bin UNPACK.elf PINNED.txt OUT.bin [--map OUT.map] [--layer LAYER.bin]

HYBRID.bin is the image `freelink.py image` writes (SGI's PROM with our functions laid over it; `overlay.py` for the SGI-address layout); UNPACK.elf is
`ip27/prom/unpack`'s build. The PROM's own routine at flash 0x5668 copies the first COPY_LEN bytes of flash
to RAM; OUT.bin replaces it with a jump to the unpacker, which rebuilds the same COPY_LEN bytes in RAM from three
raw pieces (the code that runs before the copy, the base I/O PROM's gzip stream, the flash tail) and two LZMA
streams (the rest). The streams, the unpacker and its descriptor sit in flash that the copy would have left
idle, around the ranges PINNED.txt lists: flash the PROM runs or reads as data.
OUT.map lists the flash ranges the packing rewrote, one `LO HI` pair per line.
--layer puts the ARC layer and its record page in the flash the streams leave idle, in at most eight pieces, and writes the table
that names them (layerslot.py) at SLOT_TABLE, for the little-endian PROM's own hand-over to NT (ip27/prom/src/handover.rs).
"""
import lzma
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import layerslot  # noqa: E402
import overlay  # noqa: E402

COPY_LEN = 0xDDE00      # what the PROM's copy moves: the image length rounded up to 64 bytes
COPY_FN = 0x5668        # SGI's copy routine
DESC = 0x5B000          # the descriptor; the unpacker's code follows at DESC + 0x200
CODE = DESC + 0x200
CHUNK_TABLE = DESC + 0xB0   # count, then (flash offset, length) of each chunk the streams are stored in
PATCH = DESC + 0x140        # SGI's copy routine, 0x78 bytes, which the stub replaces
MAX_CHUNKS = 16
RAW_HEAD = DESC         # flash below this runs before the copy and stays raw
RAW_TAIL = 0xDD000      # the PROM's address words and data above this stay raw too
SLOT_TABLE = layerslot.TABLE["ip27"]   # the 72 bytes between the patch and the unpacker's code
assert PATCH + 0x78 <= SLOT_TABLE and SLOT_TABLE + layerslot.TABLE_BYTES <= CODE
FILL = 0xFF
KIND_RAW, KIND_LZMA = 1, 2
FILTERS = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": 3, "lp": 0, "pb": 2, "dict_size": 1 << 20}]


def gzip_range(image):
    """(start, end) of the one gzip stream in the image: the nested base I/O PROM."""
    start = image.find(b"\x1f\x8b\x08")
    if start < 0 or image.find(b"\x1f\x8b\x08", start + 1) >= 0:
        raise SystemExit("ip27pack: expected exactly one gzip stream in the image")
    d = zlib.decompressobj(31)
    d.decompress(image[start:])
    return start, len(image) - len(d.unused_data)


def lzma_stream(data):
    out = lzma.compress(data, format=lzma.FORMAT_RAW, filters=FILTERS)
    if out[0] != 0 or lzma.decompress(out, format=lzma.FORMAT_RAW, filters=FILTERS) != data:
        raise SystemExit("ip27pack: LZMA stream does not round trip")
    return out


def free_spans(lo, hi, blocked, least=64):
    """The runs of [lo, hi) outside the blocked (start, end) ranges, at least `least` bytes long."""
    out, pos = [], lo
    for b0, b1 in sorted(blocked) + [(hi, hi)]:
        if b0 > pos:
            out.append((pos, min(b0, hi)))
        pos = max(pos, b1)
    return [(a, b) for a, b in out if b - a >= least and a < hi]


def slot_pieces(spans, need):
    """The largest of `spans` that hold `need` bytes together, as (offset, length) pieces in flash order; the last one taken may be cut."""
    take, got = [], 0
    for a, b in sorted(spans, key=lambda s: s[0] - s[1]):
        if got >= need:
            break
        take.append((a, min(b - a, need - got)))
        got += take[-1][1]
    if got < need or len(take) > layerslot.MAX_PIECES:
        raise SystemExit("ip27pack: the layer (%d bytes with its record page) does not fit in %d pieces of the idle flash" % (need, layerslot.MAX_PIECES))
    return sorted(take)


def pack(image, elf, pinned=(), layer=None, tails=(b"", b"")):
    """(packed image, bytes left idle, ranges rewritten). `pinned` is the flash the PROM runs or reads as data: it stays.
    `layer` is the ARC layer; its slot (record page, layer and the table that names the pieces) goes in the flash the streams leave idle.
    `tails` go on the end of the two streams: the unpacker decodes only each region's length, so a half this unpacker does not know rides there."""
    image = bytes(image)
    if len(image) < COPY_LEN - 63:
        raise SystemExit("ip27pack: image shorter than the copy")
    image += bytes([FILL]) * (COPY_LEN - len(image))   # a free-linked hybrid ends with the payload; the copy reads erased flash past it
    g0, g1 = gzip_range(image)
    if not RAW_HEAD < g0 < g1 < RAW_TAIL or g1 - g0 < 15980:
        raise SystemExit("ip27pack: the gzip stream is not where the layout expects it")
    text = [(a, b) for n, a, b in overlay.sections(elf) if n == ".text"]
    if len(text) != 1 or text[0][0] & 0xFFFFF != CODE:
        raise SystemExit("ip27pack: the unpacker must be one .text at flash %#x" % CODE)
    code = text[0][1]
    regions = [(RAW_HEAD, g0), (g1, RAW_TAIL)]
    out = bytearray(image)
    for lo, hi in regions:
        out[lo:hi] = bytes([FILL]) * (hi - lo)
        for p0, p1 in pinned:
            p0, p1 = max(p0, lo), min(p1, hi)
            if p0 < p1:
                out[p0:p1] = image[p0:p1]
    out[CODE:CODE + len(code)] = code
    streams = [lzma_stream(image[lo:hi] + t) for (lo, hi), t in zip(regions, tails)]
    blocked = list(pinned) + [(DESC, CODE + len(code))]
    spans = [s for lo, hi in regions for s in free_spans(lo, hi, blocked)]
    chunks, need = [], sum(len(s) for s in streams)
    for a, b in spans:
        if need <= 0:
            break
        n = min(b - a, need)
        chunks.append((a, n))
        need -= n
    if need > 0 or len(chunks) > MAX_CHUNKS:
        raise SystemExit("ip27pack: the streams do not fit in %d chunks of the idle flash" % MAX_CHUNKS)
    data = b"".join(streams)
    pos = 0
    for a, n in chunks:
        out[a:a + n] = data[pos:pos + n]
        pos += n
    idle = sum(b - a for a, b in spans) - sum(n for _, n in chunks)
    slot = []
    if layer is not None:
        data = layerslot.blob("ip27", layer)
        used = dict(chunks)
        pieces = slot_pieces([(a + used.get(a, 0), b) for a, b in spans if b - a - used.get(a, 0) >= 64], len(data))
        pos = 0
        for a, n in pieces:
            out[a:a + n] = data[pos:pos + n]
            pos += n
        out[SLOT_TABLE:SLOT_TABLE + layerslot.TABLE_BYTES] = bytes([FILL]) * layerslot.TABLE_BYTES
        t = layerslot.table(pieces)
        out[SLOT_TABLE:SLOT_TABLE + len(t)] = t
        slot = [(SLOT_TABLE, SLOT_TABLE + len(t))] + [(a, a + n) for a, n in pieces]
        idle -= len(data)
    segs, voff = [], 0
    for (lo, hi), s in zip(regions, streams):
        segs.append((KIND_LZMA, lo, hi - lo, voff, g0))
        voff += len(s)
    # The stub overwrites SGI's copy routine in flash, and the RAM image still needs its bytes. Both streams use
    # the model in RAM where the gzip stream will go, so the raw copies come last.
    out[PATCH:PATCH + 0x78] = image[COPY_FN:COPY_FN + 0x78]
    segs += [(KIND_RAW, 0, RAW_HEAD, 0, 0), (KIND_RAW, COPY_FN, 0x78, PATCH, 0), (KIND_RAW, g0, g1 - g0, g0, 0),
             (KIND_RAW, RAW_TAIL, COPY_LEN - RAW_TAIL, RAW_TAIL, 0)]
    desc = struct.pack(">II", 0x554E5031, len(segs)) + b"".join(struct.pack(">5I", *s) for s in segs)
    out[DESC:DESC + len(desc)] = desc
    table = struct.pack(">I", len(chunks)) + b"".join(struct.pack(">II", *c) for c in chunks)
    out[CHUNK_TABLE:CHUNK_TABLE + len(table)] = table
    out[COPY_FN:COPY_FN + 8] = struct.pack(">II", (2 << 26) | (((0x1FC00000 + CODE) & 0x0FFFFFFF) >> 2), 0)
    out[COPY_FN + 8:COPY_FN + 0x78] = bytes(0x70)
    return bytes(out), idle, [(COPY_FN, COPY_FN + 0x78)] + [(lo, hi) for lo, hi in regions] + slot


def read_pinned(path):
    return [tuple(int(x, 16) for x in l.split()) for l in Path(path).read_text().splitlines() if l.strip() and not l.startswith("#")]


def main(argv):
    argv = list(argv)
    mp = argv.pop(argv.index("--map") + 1) if "--map" in argv else None
    lf = argv.pop(argv.index("--layer") + 1) if "--layer" in argv else None
    args = [a for a in argv[1:] if a not in ("--map", "--layer")]
    if len(args) != 4:
        raise SystemExit(__doc__)
    image = Path(args[0]).read_bytes()
    packed, idle, ranges = pack(image, Path(args[1]).read_bytes(), read_pinned(args[2]), Path(lf).read_bytes() if lf else None)
    Path(args[3]).write_bytes(packed)
    if mp:
        Path(mp).write_text("".join("%#x %#x\n" % r for r in ranges))
    print("ip27pack: %d bytes of the code sectors are idle (the stock image has %d free)" % (idle, COPY_LEN - 0xDDDD0 + 0xE0000 - COPY_LEN))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
