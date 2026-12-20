#!/usr/bin/env python3
"""Pack an IP27 PROM's two halves, big-endian and little-endian, into one flash image.

    ip27dual.py image HYBRID.bin UNPACK.elf PINNED.txt LE_IMAGE.bin SWAP.txt LE_MONITOR LE_START OUT [--layer LAYER.bin]
    ip27dual.py check FLASH HYBRID.bin LE_IMAGE.bin SWAP.txt LE_MONITOR LE_START

HYBRID.bin, UNPACK.elf and PINNED.txt are `ip27pack.py`'s inputs: the big-endian half is that image, packed as it packs it, with
the start-up block of `startblock.py` in front. LE_IMAGE.bin is what the little-endian PROM holds in RAM (the same
`0xdde00` bytes, our code in little-endian order, SGI's data where SGI had it). Both halves ride the two LZMA streams: the
little-endian bytes are appended to each stream, with every instruction word of the spans in SWAP.txt (`LO HI` hex flash
offsets, the code) byte-reversed first, so the coder finds the big-endian code again in them. The big-endian unpacker decodes
only each region's own length and never reads the tails. LE_MONITOR (the little-endian base I/O monitor, which replaces the
gzip stream SGI's image carries between `g0` and `g1`) rides the second tail. LE_START is the little-endian start code the
start-up block jumps to (encoded for the flash lane, `startblock.neutral`).

The record at flash `0x5b080` tells a little-endian unpacker where the tails are: `UNL1`, the two tails' lengths, the monitor's
length, `g0`, `g1` and the start code's flash offset (big-endian words). Tail A opens with the swapped spans: a count and `LO HI` words.
`check` unpacks both halves from the flash with a reference decoder and compares them with the inputs. It also checks the sector 0 record
(`0x60`..`0xb0`, with the big-endian mode bit) against the hybrid's and both halves' byte sums, which the PROM tests at start.
"""
import argparse
import hashlib
import lzma
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip27pack  # noqa: E402
import startblock  # noqa: E402

REC = ip27pack.DESC + 0x80      # the 48 bytes between the descriptor's six records and the chunk table
REC_MAGIC = b"UNL1"
REC_LEN = 4 + 6 * 4


def swap32(data):
    return b"".join(data[i:i + 4][::-1] for i in range(0, len(data), 4))


def swap_spans(le, spans):
    out = bytearray(le)
    for lo, hi in spans:
        if (hi - lo) % 4 or lo % 4:
            raise SystemExit("ip27dual: the swap span %#x..%#x is not whole words" % (lo, hi))
        out[lo:hi] = swap32(le[lo:hi])
    return bytes(out)


def tails(le, spans, monitor, g0, g1):
    """(tail A, tail B): the swapped spans and the little-endian bytes below the gzip hole, and the ones above it and the monitor."""
    if any(lo < g1 and hi > g0 for lo, hi in spans):
        raise SystemExit("ip27dual: a swap span runs into the monitor's gzip range %#x..%#x" % (g0, g1))
    if not monitor:
        raise SystemExit("ip27dual: no little-endian monitor: the little-endian half carries one, like the big-endian half")
    sw = swap_spans(le, spans)
    table = struct.pack(">I", len(spans)) + b"".join(struct.pack(">II", *s) for s in spans)
    return table + sw[:g0], sw[g1:ip27pack.COPY_LEN] + monitor


def pack_dual(hybrid, elf, pinned, le_image, spans, monitor, le_start, layer=None, regenerate=True):
    """(flash image, bytes idle in the copy's flash after the streams and the layer, bytes free after the start code)."""
    if len(le_image) != ip27pack.COPY_LEN:
        raise SystemExit("ip27dual: the little-endian image is %d bytes, the copy is %d" % (len(le_image), ip27pack.COPY_LEN))
    be = hybrid + bytes([ip27pack.FILL]) * (ip27pack.COPY_LEN - len(hybrid))
    g0, g1 = ip27pack.gzip_range(be)
    flash, le_entry = startblock.apply("ip27", be, le_start)
    ta, tb = tails(le_image, spans, monitor, g0, g1)
    packed, idle, _ = ip27pack.pack(flash[:ip27pack.COPY_LEN], elf, pinned, layer, (ta, tb), regenerate)
    if any(b != ip27pack.FILL for b in packed[REC:REC + REC_LEN]):
        raise SystemExit("ip27dual: the flash for the little-endian record is in use")
    out = bytearray(packed) + flash[ip27pack.COPY_LEN:]
    out[REC:REC + REC_LEN] = REC_MAGIC + struct.pack(">6I", len(ta), len(tb) - len(monitor), len(monitor), g0, g1, le_entry)
    return bytes(out), idle, len(out) - le_entry - len(le_start)


def chunk_ranges(flash):
    """[(start, end)] of the flash chunks that hold the streams, as the chunk table lists them."""
    n, = struct.unpack(">I", flash[ip27pack.CHUNK_TABLE:ip27pack.CHUNK_TABLE + 4])
    at = ip27pack.CHUNK_TABLE + 4
    return [(a, a + k) for a, k in (struct.unpack(">II", flash[at + 8 * i:at + 8 * i + 8]) for i in range(n))]


def chunk_string(flash):
    """The bytes of the streams, the chunks joined."""
    return b"".join(flash[a:b] for a, b in chunk_ranges(flash))


def decode(stream, n, dict_size=1 << 20):
    f = [{"id": lzma.FILTER_LZMA1, "lc": 3, "lp": 0, "pb": 2, "dict_size": dict_size}]
    try:
        out = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=f).decompress(stream, max_length=n)
    except lzma.LZMAError as e:
        raise SystemExit("ip27dual: a stream does not decode: %s" % e)
    if len(out) != n:
        raise SystemExit("ip27dual: a stream gives %d bytes, %d wanted" % (len(out), n))
    return out


def unpack_halves(flash):
    """(big-endian image, little-endian image with a zero gap where the gzip range is, the monitor, the record's start offset)
    as a little-endian unpacker would rebuild them, from the flash alone."""
    if flash[REC:REC + 4] != REC_MAGIC:
        raise SystemExit("ip27dual: the flash has no little-endian record")
    la, lb, lm, g0, g1, entry = struct.unpack(">6I", flash[REC + 4:REC + REC_LEN])
    n, = struct.unpack(">I", flash[ip27pack.DESC + 4:ip27pack.DESC + 8])
    segs = [struct.unpack(">5I", flash[ip27pack.DESC + 8 + 20 * k:ip27pack.DESC + 28 + 20 * k]) for k in range(n)]
    be = bytearray(ip27pack.COPY_LEN)
    chunks = chunk_string(flash)
    tail = {}
    for kind, doff, olen, ioff, plen in segs:
        if kind == ip27pack.KIND_RAW:
            be[doff:doff + olen] = flash[ioff:ioff + olen]
        elif kind == ip27pack.KIND_GZIP:     # what the unpacker rebuilds: the header from the flash, then gzip -6's deflate data and trailer
            stream = flash[doff:doff + ip27pack.GZIP_HEADER] + ip27pack.gzip6(decode(chunks[ioff:], olen, 1 << 17))[ip27pack.GZIP_HEADER:]
            if len(stream) != plen:
                raise SystemExit("ip27dual: the rebuilt gzip stream is %d bytes, the descriptor says %d" % (len(stream), plen))
            be[doff:doff + plen] = stream
    lzs = [s for s in segs if s[0] == ip27pack.KIND_LZMA]
    for (kind, doff, olen, ioff, _), extra in zip(lzs, (la, lb + lm)):
        raw = decode(chunks[ioff:], olen + extra)
        be[doff:doff + olen] = raw[:olen]
        tail[doff] = raw[olen:]
    ta, tb = tail[lzs[0][1]], tail[lzs[1][1]]
    cnt, = struct.unpack(">I", ta[:4])
    spans = [struct.unpack(">II", ta[4 + 8 * i:12 + 8 * i]) for i in range(cnt)]
    le = bytearray(ip27pack.COPY_LEN)
    le[:g0] = ta[4 + 8 * cnt:]
    le[g1:] = tb[:lb]
    return bytes(be), swap_spans(bytes(le), spans), tb[lb:], entry, (g0, g1)


RECORD = (0x60, 0xB0)       # sector 0's configuration record: the mode word at 0x64 and the balance byte at 0x97 are in it
MODE_WORD = 0x64
MODE_BIG_ENDIAN = 1 << 15


def check(flash, hybrid, le_image, spans, monitor, le_start):
    """[(what, ok, detail)] for a finished image against the halves it was made from."""
    be, le, mon, entry, (g0, g1) = unpack_halves(flash)
    want = startblock.apply("ip27", hybrid + bytes([ip27pack.FILL]) * (ip27pack.COPY_LEN - len(hybrid)), le_start)[0][:ip27pack.COPY_LEN]
    ok_be = be == want
    ok_le = le[:g0] == le_image[:g0] and le[g1:] == le_image[g1:]
    n = startblock.PORTS["ip27"]["payload_len"]
    mode, = struct.unpack_from(">I", flash, MODE_WORD)
    return [("size", len(flash) <= startblock.PORTS["ip27"]["flash_end"], "%d bytes of %d" % (len(flash), startblock.PORTS["ip27"]["flash_end"])),
            ("big-endian half", ok_be, "streams decode to the hybrid"),
            ("little-endian half", ok_le, "tails decode to the little-endian image"),
            ("little-endian monitor", mon == monitor, "%d bytes" % len(mon)),
            ("little-endian start code", flash[entry:entry + len(le_start)] == le_start, "at %#x" % entry),
            # sector 0 is what a big-endian start reads before anything unpacks: the record as the hybrid has it, big-endian mode
            ("sector 0 record", flash[RECORD[0]:RECORD[1]] == want[RECORD[0]:RECORD[1]] and bool(mode & MODE_BIG_ENDIAN), "mode word %#x" % mode),
            # the PROM sums the image its unpacker rebuilds in RAM, so each half's own image must come to zero
            ("big-endian byte sum", sum(be[:n]) & 0xFF == 0, "%#x over the first %#x bytes" % (sum(be[:n]) & 0xFF, n)),
            ("little-endian byte sum", sum(le_image[:n]) & 0xFF == 0, "%#x over the first %#x bytes" % (sum(le_image[:n]) & 0xFF, n))]


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    i = sub.add_parser("image")
    for n in ("hybrid", "elf", "pinned", "le_image", "swap", "monitor", "le_start", "out"):
        i.add_argument(n, type=Path)
    i.add_argument("--layer", type=Path)
    c = sub.add_parser("check")
    for n in ("flash", "hybrid", "le_image", "swap", "monitor", "le_start"):
        c.add_argument(n, type=Path)
    a = ap.parse_args(argv[1:])
    spans = ip27pack.read_pinned(a.swap)
    if a.cmd == "image":
        flash, idle, free = pack_dual(a.hybrid.read_bytes(), a.elf.read_bytes(), ip27pack.read_pinned(a.pinned), a.le_image.read_bytes(), spans,
                                a.monitor.read_bytes(), a.le_start.read_bytes(), a.layer.read_bytes() if a.layer else None)
        a.out.write_bytes(flash)
        print("%s  %s  (%d bytes idle in the copy, %d free after the start code)" % (hashlib.sha256(flash).hexdigest(), a.out, idle, free))
        return 0
    res = check(a.flash.read_bytes(), a.hybrid.read_bytes(), a.le_image.read_bytes(), spans, a.monitor.read_bytes(), a.le_start.read_bytes())
    for what, ok, detail in res:
        print("%-26s %s  %s" % (what, "ok" if ok else "FAIL", detail))
    return 0 if all(ok for _, ok, _ in res) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
