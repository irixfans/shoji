#!/usr/bin/env python3
"""Find, unpack and re-embed the base I/O (IO6) PROM monitor, which comes as a promgen container with one gzip segment.

    baseio.py info PAYLOAD                 where the container is, what is in it, and whether gzip -6 reproduces it
    baseio.py extract PAYLOAD OUT.elf      write the monitor's image
    baseio.py embed [--codec gzip6|gzip7|gzip9|zlib9|gzip7p|gzip9p|zlib9p | --deflated FILE] PAYLOAD NEW.elf OUT
                                           PAYLOAD with its monitor replaced by NEW.elf, compressed the way SGI's was, or
                                           with FILE's raw deflate data of NEW.elf
    baseio.py card-info IMG                the same for io6prom.img, the image on the Origin 2000's base I/O card
    baseio.py card-extract IMG OUT.elf
    baseio.py card-embed IMG NEW.elf OUT

PAYLOAD is promkit's `segments/ip27prom.bin` of the 6.156 image. It carries the monitor as a whole copy of the io6prom.img
format: a 4 KiB header (magic `JFKSWCSM` at 0x40, one 0x80-byte segment record at 0x80: offset, entry, load address, length,
stored length, the byte sum of the body, the byte sum of the stored stream, memory size, each a doubleword from +0x10) and the
gzip stream after it. The CPU PROM inflates the stream to RAM at "Loading BASEIO prom" when no base I/O card answers, then
checks the byte sum of the result against the header's, so a rebuilt monitor needs the header's length and sums rewritten.

GNU gzip at level 6 reproduces SGI's deflate data and trailer byte for byte, so only the ten-byte header (its modification
time) is taken from the stock stream. Rebuilt code compresses a little worse than SGI's and the bytes after the nested stream
are data, so a stream that gzip -6 makes too long is made again with gzip -9 and then zlib's level 9, which is about 0.6
percent smaller; any valid gzip stream will do for the inflater. One longer than all of those is refused. The card image has
room and always gets gzip -6.

The CPU PROM sums its image when it copies itself and stops unless the sum is zero modulo 256, so `embed` sets one byte
of the stream's leftover room to keep it (a stream of exactly SGI's length leaves none). The IP27 sums the length its
address words give, the IP35 the whole flash. The report's `free` range is the rest of that room, which holds zeros.
"""
import hashlib
import struct
import subprocess
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import overlay  # noqa: E402

MAGIC = b"JFKSWCSM"
SEG = 0x80              # the segment record, relative to the header
SEG_FIELDS = ">9Q"      # flags, offset, entry, load, length, stored length, body sum, stored sum, memory size
FLAGS, OFFSET, ENTRY, LOAD, LENGTH, STORED, BODY_SUM, STORED_SUM, MEMSIZE = range(9)


def header_at(buf):
    """The offset of the one promgen header in `buf`: the magic also appears as a string the CPU PROM compares with, so
    a header is a magic whose segment record points at a gzip stream."""
    found, i = [], buf.find(MAGIC)
    while i >= 0:
        h = i - 0x40
        if h >= 0 and h + SEG + 0x20 <= len(buf):
            at = h + struct.unpack_from(">Q", buf, h + SEG + 0x18)[0]
            if buf[at:at + 3] == b"\x1f\x8b\x08":
                found.append(h)
        i = buf.find(MAGIC, i + 1)
    if len(found) != 1:
        raise SystemExit("baseio: expected exactly one promgen header, found %d" % len(found))
    return found[0]


def segment(buf, h=0):
    """(record fields, stream offset, stream, ELF) of the one segment of the container whose header is at `h`."""
    if struct.unpack_from(">I", buf, h + 0x7C)[0] != 1:
        raise SystemExit("baseio: not a one-segment promgen container")
    f = list(struct.unpack_from(SEG_FIELDS, buf, h + SEG + 0x10))
    at = h + f[OFFSET]
    stream = buf[at:at + f[STORED]]
    elf = zlib.decompress(stream, 31)
    if len(elf) != f[LENGTH] or sum(elf) & 0xFFFFFFFF != f[BODY_SUM] or sum(stream) & 0xFFFFFFFF != f[STORED_SUM]:
        raise SystemExit("baseio: the segment's length or sums do not match its stream")
    return f, at, stream, elf


def gzip6(data):
    """`gzip -6 -n` of `data`: ten-byte header, deflate data, crc32 and length."""
    return subprocess.run(["gzip", "-6", "-n", "-c"], input=data, capture_output=True, check=True).stdout


def regzip(stock_stream, elf):
    """A stream for `elf` with the stock stream's header and gzip -6's deflate data and trailer."""
    return stock_stream[:10] + gzip6(elf)[10:]


def gzip9(stock_stream, elf):
    return stock_stream[:10] + subprocess.run(["gzip", "-9", "-n", "-c"], input=elf, capture_output=True, check=True).stdout[10:]


def gzip7(stock_stream, elf):
    return stock_stream[:10] + subprocess.run(["gzip", "-7", "-n", "-c"], input=elf, capture_output=True, check=True).stdout[10:]


def zlib9(stock_stream, elf):
    z = zlib.compressobj(9, zlib.DEFLATED, -15)
    return stock_stream[:10] + z.compress(elf) + z.flush() + struct.pack("<II", zlib.crc32(elf), len(elf) & 0xFFFFFFFF)


def padded(make):
    """The same stream, zero-padded to SGI's stored length: the loader's per-byte work then equals stock's."""
    return lambda stock_stream, elf: make(stock_stream, elf).ljust(len(stock_stream), b"\0")


CODECS = {"gzip6": (regzip, "gzip -6"), "gzip7": (gzip7, "gzip -7"), "gzip9": (gzip9, "gzip -9"), "zlib9": (zlib9, "zlib 9"),
          "gzip7p": (padded(gzip7), "gzip -7, padded"), "gzip9p": (padded(gzip9), "gzip -9, padded"), "zlib9p": (padded(zlib9), "zlib 9, padded")}


def smallest_stream(stock_stream, elf, codec=None):
    """(stream, codec): the named codec's stream, or gzip -6's when it fits SGI's room, else the first of gzip -9 and zlib
    level 9 that does, else the smallest of them."""
    if codec:
        make, name = CODECS[codec]
        return make(stock_stream, elf), name
    out = [(regzip(stock_stream, elf), "gzip -6")]
    if len(out[0][0]) > len(stock_stream):
        out += [(make(stock_stream, elf), name) for make, name in (CODECS["gzip9"], CODECS["zlib9"])]
    fits = [o for o in out if len(o[0]) <= len(stock_stream)]
    return fits[0] if fits else min(out, key=lambda o: len(o[0]))


def elf_facts(elf):
    """Entry, load address, file and memory size of a one-segment big-endian ELF64 (the monitor's image)."""
    if elf[:6] != b"\x7fELF\x02\x02":
        raise SystemExit("baseio: not a big-endian ELF64")
    entry, phoff = struct.unpack_from(">QQ", elf, 0x18)[0], struct.unpack_from(">Q", elf, 0x20)[0]
    phentsize, phnum = struct.unpack_from(">HH", elf, 0x36)
    loads = []
    for i in range(phnum):
        typ, flags, off, vaddr, _, filesz, memsz, _ = struct.unpack_from(">IIQQQQQQ", elf, phoff + i * phentsize)
        if typ == 1:
            loads.append((off, vaddr, filesz, memsz))
    if len(loads) != 1:
        raise SystemExit("baseio: expected one PT_LOAD, found %d" % len(loads))
    off, vaddr, filesz, memsz = loads[0]
    return dict(entry=entry, load=vaddr, offset=off, filesz=filesz, memsz=memsz)


def rewrite_header(out, h, f, elf, stream):
    f[LENGTH], f[STORED], f[BODY_SUM], f[STORED_SUM] = len(elf), len(stream), sum(elf) & 0xFFFFFFFF, sum(stream) & 0xFFFFFFFF
    struct.pack_into(SEG_FIELDS, out, h + SEG + 0x10, *f)


def given(stock_stream, elf, deflated):
    """A stream for `elf` around deflate data compressed elsewhere."""
    stream = stock_stream[:10] + deflated + struct.pack("<II", zlib.crc32(elf), len(elf) & 0xFFFFFFFF)
    try:
        if zlib.decompress(stream, 31) != elf:
            raise zlib.error("other data")
    except zlib.error as e:
        raise SystemExit("baseio: the given deflate data does not inflate to the image: %s" % e)
    return stream


def embed(payload, new_elf, codec=None, deflated=None):
    """The payload with the monitor replaced, and a report line."""
    h = header_at(payload)
    f, at, stream, _ = segment(payload, h)
    new, codec = (given(stream, new_elf, deflated), "given") if deflated is not None else smallest_stream(stream, new_elf, codec)
    if len(new) > len(stream):
        raise SystemExit("baseio: the new stream is %d bytes (%s), SGI's room is %d" % (len(new), codec, len(stream)))
    out = bytearray(payload)
    out[at:at + len(stream)] = new + bytes(len(stream) - len(new))
    rewrite_header(out, h, f, new_elf, new)
    fix = None
    if len(new) == len(stream) and new[-1:] == b"\0":
        # a padded stream has no free tail: its last byte makes the sum come out, and the header's sum of the stream follows it
        for b in range(256):
            out[at + len(new) - 1] = b
            rewrite_header(out, h, f, new_elf, bytes(out[at:at + len(new)]))
            if overlay.sums_to_zero(out, payload):
                fix = at + len(new) - 1
                break
        else:
            raise SystemExit("baseio: no last byte of the padded stream makes the image sum to zero")
    elif bytes(out) != payload:
        # the header's own bytes changed too: it is inside the sum, so the fix byte makes up for all of it
        fix = overlay.keep_checksum(out, payload, [(at + len(new), at + len(stream))], [(at, at + len(new))])
        # the IP35 has no address words and sums the whole flash
        if fix is None and not sum(payload) & 0xFF and sum(out) & 0xFF:
            if len(new) == len(stream):
                raise SystemExit("baseio: no byte left after the stream to keep the sum")
            fix = at + len(stream) - 1
            out[fix] = -sum(out) & 0xFF
    said = "" if fix is None else ", checksum byte at %#x" % fix
    # zeros the stream no longer needs, which recomp-link may put flash code in
    lo, hi = at + len(new) + 15 & ~15, at + len(stream)
    if fix is not None and lo <= fix < hi:
        hi = fix & ~3
    if lo < hi:
        said += ", free %#x-%#x" % (lo, hi)
    return bytes(out), "stream %d of %d bytes (%s)%s" % (len(new), len(stream), codec, said)


def card_embed(img, new_elf):
    f, at, stream, _ = segment(img)
    new = regzip(stream, new_elf)
    out = bytearray(img[:at]) + new
    out += bytes(-len(out) % 8)    # QEMU refuses more than 7 bytes past the stream
    rewrite_header(out, 0, f, new_elf, new)
    struct.pack_into(">Q", out, 0x50, len(out))       # the header's declared end of the file
    return bytes(out)


def describe(buf, h):
    f, at, stream, elf = segment(buf, h)
    facts = elf_facts(elf)
    print("container   header %#x, stream %#x-%#x, %d bytes, gzip header %s" % (h, at, at + len(stream), len(stream), stream[:10].hex()))
    print("image       %d bytes, sha256 %s" % (len(elf), hashlib.sha256(elf).hexdigest()))
    print("segment     load %#x, entry %#x, file %#x, memory %#x" % (facts["load"], facts["entry"], facts["filesz"], facts["memsz"]))
    print("sums        body %#x, stored %#x (the header's, checked)" % (f[BODY_SUM], f[STORED_SUM]))
    print("gzip -6     %s" % ("reproduces the stream byte for byte" if regzip(stream, elf) == stream else "DIFFERS from the stream"))


def main(argv):
    cmd = argv[1] if len(argv) > 1 else ""
    if cmd == "info" and len(argv) == 3:
        buf = Path(argv[2]).read_bytes()
        describe(buf, header_at(buf))
    elif cmd == "extract" and len(argv) == 4:
        buf = Path(argv[2]).read_bytes()
        Path(argv[3]).write_bytes(segment(buf, header_at(buf))[3])
    elif cmd == "embed" and len(argv) in (5, 7) and (len(argv) == 5 or argv[2] == "--codec" and argv[3] in CODECS
                                                    or argv[2] == "--deflated"):
        codec = deflated = None
        if len(argv) == 7:
            codec, deflated = (argv[3], None) if argv[2] == "--codec" else (None, Path(argv[3]).read_bytes())
        args = argv[-3:]
        out, report = embed(Path(args[0]).read_bytes(), Path(args[1]).read_bytes(), codec, deflated)
        Path(args[2]).write_bytes(out)
        print("baseio: " + report)
    elif cmd == "card-info" and len(argv) == 3:
        buf = Path(argv[2]).read_bytes()
        describe(buf, 0)
        print("rebuilt     %s" % ("the file byte for byte" if card_embed(buf, segment(buf)[3]) == buf else "DIFFERS from the file"))
    elif cmd == "card-extract" and len(argv) == 4:
        Path(argv[3]).write_bytes(segment(Path(argv[2]).read_bytes())[3])
    elif cmd == "card-embed" and len(argv) == 5:
        Path(argv[4]).write_bytes(card_embed(Path(argv[2]).read_bytes(), Path(argv[3]).read_bytes()))
    else:
        raise SystemExit(__doc__)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
