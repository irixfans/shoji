#!/usr/bin/env python3
"""Pack the O2's two firmware builds, big-endian and little-endian, into one flash image.

    dualpack.py measure BE_FW LE_FW              the stream's size with each technique on and off
    dualpack.py image LAYOUT OUT --be-fw F --le-fw F --be-sloader F --be-post1 F --le-sloader F --le-post1 F
                      --be-unpack F --le-unpack F --version F [--append NAME=FILE]... [--env NAME=VALUE]...
    dualpack.py check IMAGE --be-fw F --le-fw F [--arcfw F] [--le-sloader F --le-post1 F]
                                                 the image fits the part and both halves unpack to their builds

The firmware segments are built load-map segments (`ip32/prom/firmware`); pack the ship build (SHOJI_VARIANT=ship). Their chunks tile the RAM image the
PROM runs, so both builds are cut to that image: the big-endian one first, then the little-endian one with its
code words swapped, in one LZMA stream (lc 1, lp 2, pb 2). The `firmware` segment of the image is a load map
whose one chunk is stage two: a thunk that branches by byte order, the two unpackers (`ip32/prom/unpack`) and
the stream. SGI's post1 copies it to RAM and jumps to the thunk. The loaders of both orders stay raw in flash,
the first words of the flash route the CPU to its own (see `start_block`).
"""
import argparse
import hashlib
import json
import lzma
import pathlib
import struct
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pack  # noqa: E402

RAM_BASE = 0x81000000
STAGE = 0x81080000
THUNK = 0x48                # the first instruction of stage two, as in SGI's firmware segment
DESC = 0x60
BE_AT, LE_AT, STREAM_AT = 0x44C, 0x1C00, 0x3400
SLOT = STREAM_AT - LE_AT
MAGIC = b"DUAL"
SHIFT = 0x6C000             # the little-endian loaders sit at SGI's offsets plus this, in the part's free tail
LC, LP, PB = 1, 2, 2


def load_map(seg):
    """(RAM image, entry, text length) of a built firmware segment: the load map's chunks laid at their addresses.
    The first chunk is the text, which is where the little-endian build's words are swapped."""
    chunks, rec, at, skip = [], 0x40, 0, 0
    while True:
        addr, n = struct.unpack(">II", seg[rec:rec + 8])
        if n == 0:
            entry = addr
            break
        chunks.append((addr, seg[at + skip:at + skip + n]))
        at, rec, skip = at + skip + n, at + skip + n, 8
    base = chunks[0][0]
    end = 0
    for a, d in chunks:
        if a != base + end:
            raise SystemExit("dualpack: chunks do not tile the RAM image")
        end += len(d)
    return b"".join(d for _, d in chunks), entry, len(chunks[0][1]), base


def swap32(data):
    return b"".join(data[i:i + 4][::-1] for i in range(0, len(data), 4))


def lzma_raw(data, lc=LC, lp=LP, pb=PB):
    f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb,
          "dict_size": max(1 << 16, 1 << (len(data) - 1).bit_length())}]
    out = lzma.compress(data, format=lzma.FORMAT_RAW, filters=f)
    if lzma.decompress(out, format=lzma.FORMAT_RAW, filters=f) != data:
        raise SystemExit("dualpack: LZMA stream does not round trip")
    return out


def le_for_stream(le, text_len, swap=True):
    return (swap32(le[:text_len]) if swap else le[:text_len]) + le[text_len:]


def dual_stream(be, le, text_len, swap=True, **kw):
    return lzma_raw(be + le_for_stream(le, text_len, swap), **kw)


def measure(be_path, le_path):
    be, _, be_text, _ = load_map(pathlib.Path(be_path).read_bytes())
    le, _, le_text, _ = load_map(pathlib.Path(le_path).read_bytes())
    rows = [("big-endian image alone", len(lzma_raw(be))),
            ("little-endian image alone", len(lzma_raw(le))),
            ("both, separate streams", len(lzma_raw(be)) + len(lzma_raw(le))),
            ("both, one stream, code words swapped", len(dual_stream(be, le, le_text))),
            ("both, one stream, not swapped", len(dual_stream(be, le, le_text, swap=False))),
            ("both, one stream, swapped, lc 3 lp 0", len(dual_stream(be, le, le_text, lc=3, lp=0)))]
    for name, v in rows:
        print(f"{name:42} {v}")
    # r: what the little-endian part costs after the big-endian part in one stream, over what it costs alone
    for name, b_part, l_part, swap in (("code (text chunk)", be[:be_text], le[:le_text], True), ("data (the other chunks)", be[be_text:], le[le_text:], False),
                                       ("whole image", be, le, True)):
        alone = len(lzma_raw(l_part))
        after = len(lzma_raw(b_part + (swap32(l_part) if swap and name != "whole image" else le_for_stream(le, le_text) if swap else l_part))) - len(lzma_raw(b_part))
        print(f"r, {name:36} {after / alone:.3f}  ({after} after the big-endian part, {alone} alone)")


def jump_pair(be_target, le_target, at):
    """Two words that run in either order: a big-endian CPU takes the first, which a little-endian one reads as `mfhi $0`
    (the target's low byte is 0), and a little-endian CPU falls through its nop to the byte-reversed branch. `at` is
    the address of the first word, targets are word-aligned addresses in the same 64 KiB window."""
    off = (be_target - (at + 4)) // 4
    if off & 0xFF or not 0 < off < 0x8000:
        raise SystemExit("dualpack: the big-endian target must sit a multiple of 1 KiB past the thunk")
    le_off = (le_target - (at + 12)) // 4
    return struct.pack(">I", 0x10000000 | off) + bytes(4) + struct.pack("<I", 0x10000000 | (le_off & 0xFFFF)) + bytes(4)


def staging(be_unpack, le_unpack, stream, be_len, le_len, text_len, entry):
    """The one chunk of the `firmware` segment, as it lies in RAM from STAGE: header and record (filled in by
    `firmware_segment`), the thunk, the descriptor, the two unpackers and the stream."""
    if len(be_unpack) > SLOT or len(le_unpack) > SLOT or BE_AT + len(be_unpack) > LE_AT:
        raise SystemExit("dualpack: an unpacker outgrew its slot")
    body = bytearray(STREAM_AT + len(stream))
    body[THUNK:THUNK + 16] = jump_pair(STAGE + BE_AT, STAGE + LE_AT, STAGE + THUNK)
    body[DESC:DESC + 24] = MAGIC + struct.pack(">5I", be_len, le_len, text_len, STREAM_AT, entry)
    body[BE_AT:BE_AT + len(be_unpack)] = be_unpack
    body[LE_AT:LE_AT + len(le_unpack)] = le_unpack
    body[STREAM_AT:] = stream
    return bytes(body + bytes(-len(body) % 16))


def firmware_segment(chunk):
    """A load-map segment of one chunk, as post1 reads it: the chunk is the file from its first byte, so the header
    and the record at 0x40 are the chunk's own first bytes, and the entry is the thunk."""
    seg = bytearray(chunk)
    seg[0:8] = struct.pack(">II", 0x10000000 | (THUNK // 4 - 1), 0)   # b thunk, nop
    seg[8:12] = b"SHDR"
    seg[16:20] = bytes([8, 4, 3, 0])
    seg[20:28] = b"firmware"
    seg[0x34:0x37] = b"1.0"
    seg[0x40:0x48] = struct.pack(">II", STAGE, len(chunk))
    seg += struct.pack(">III", STAGE + THUNK, 0, 0)
    seg[12:16] = struct.pack(">I", len(seg))
    return pack.fix_sums(bytes(seg))


def start_block(sloader, le_entry):
    """The big-endian loader with its first words changed so both orders find their own loader: word 0 branches to
    0x44 in either order, where a big-endian CPU jumps to the loader's reset code and a little-endian one reads that
    jump as `movn $30,$0,$1` and takes the byte-reversed jump after it (the byte reading of a flash word, QEMU's;
    docs/designs/chain-load.md)."""
    first, = struct.unpack(">I", sloader[0x48:0x4C])
    if first >> 16 != 0x1000:
        raise SystemExit("dualpack: the loader's word at 0x48 is not the branch to its reset code")
    target = 0x4C + 4 * struct.unpack(">h", sloader[0x4A:0x4C])[0]
    if target & 0x3FF:
        raise SystemExit("dualpack: the reset code is not 1 KiB aligned, so a little-endian CPU would not read its jump as harmless")
    out = bytearray(sloader)
    out[0:8] = struct.pack(">II", 0x10000010, 0)
    out[0x44:0x50] = struct.pack(">I", 0x08000000 | ((0x1FC00000 + target) >> 2 & 0x3FFFFFF)) + bytes(4) + struct.pack("<I", 0x08000000 | ((0x1FC00000 + le_entry) >> 2 & 0x3FFFFFF))
    out[0x50:0x54] = bytes(4)
    return bytes(out)


def pack_layer(body):
    """The NT ARC layer as a lazily decoded overlay: it is only wanted when Start System offers the boot to it, and the
    firmware decodes it into place then (ip32/prom/firmware/src/arcfw.rs)."""
    return b"LZMA" + struct.pack(">I", len(body)) + lzma_raw(body)


def build_image(prom_json, parts, append, env_seeds, env_record, pack_arc=False):
    """The flash: SGI's layout with the big-endian loaders and the dual firmware segment, then the little-endian loaders
    SHIFT up, which each sit where their link address says."""
    be, le = parts["be-fw"], parts["le-fw"]
    be_img, be_entry, be_text, base = load_map(be)
    le_img, le_entry, le_text, le_base = load_map(le)
    if (len(be_img), be_entry, base) != (len(le_img), le_entry, le_base) or be_text != le_text:
        raise SystemExit("dualpack: the two firmware builds do not share a layout")
    stream = dual_stream(be_img, le_img, le_text)
    chunk = staging(parts["be-unpack"], parts["le-unpack"], stream, len(be_img), len(le_img), le_text, base)
    seg = firmware_segment(chunk)
    with tempfile.TemporaryDirectory() as d:
        d = pathlib.Path(d)
        if pack_arc:
            append = list(append)
            for k, (n, p) in enumerate(append):
                if n == "arcfw":
                    (d / "arcfw.lzma").write_bytes(pack_layer(p.read_bytes()))
                    append[k] = (n, d / "arcfw.lzma")
        files = {"sloader": start_block(parts["be-sloader"], SHIFT), "post1": parts["be-post1"], "firmware": seg, "version": parts["version"]}
        for n, data in files.items():
            (d / n).write_bytes(data)
        flash = bytearray(pack.pack(prom_json, {n: d / n for n in files}, set(), env_seeds, env_record, append))
    for name, at in (("sloader", SHIFT), ("post1", SHIFT + 0x4400)):
        data = pack.fix_sums(parts["le-" + name])
        pack.check_segment(name, data)
        if flash[at:at + len(data)] != bytes([pack.FILL]) * len(data):
            raise SystemExit(f"dualpack: the little-endian {name} would land on bytes already in use")
        flash[at:at + len(data)] = data
    return bytes(flash), len(stream)


def find_segment(flash, name):
    """Offset of the segment called `name`: SGI's segments start on 0x200 boundaries with SHDR at +8 and the name at +0x14."""
    n = name.encode()
    for at in range(0, len(flash) - 0x40, pack.SEGMENT_ALIGN):
        if flash[at + 8:at + 12] == pack.MAGIC and flash[at + 16] == len(n) and flash[at + 20:at + 20 + len(n)] == n:
            return at
    return None


def segment_at(flash, at):
    return flash[at:at + pack.seg_length(flash[at:at + 0x40])]


def lzma_decode(stream, n, dict_n=None):
    """The first n bytes of a raw stream `lzma_raw` made for dict_n (default n) bytes of input."""
    f = [{"id": lzma.FILTER_LZMA1, "lc": LC, "lp": LP, "pb": PB, "dict_size": max(1 << 16, 1 << ((dict_n or n) - 1).bit_length())}]
    return lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=f).decompress(stream, max_length=n)


def unpack_halves(flash):
    """(big-endian RAM image, little-endian RAM image) as stage two leaves them, from the flash's `firmware` segment."""
    at = find_segment(flash, "firmware")
    if at is None:
        raise SystemExit("dualpack: the image has no firmware segment")
    seg = segment_at(flash, at)
    if seg[DESC:DESC + 4] != MAGIC:
        raise SystemExit("dualpack: the firmware segment has no dual descriptor")
    be_len, le_len, text_len, stream_at, _ = struct.unpack(">5I", seg[DESC + 4:DESC + 24])
    try:
        raw = lzma_decode(seg[stream_at:], be_len + le_len)
    except lzma.LZMAError as e:
        raise SystemExit(f"dualpack: the stream does not decode: {e}")
    if len(raw) != be_len + le_len:
        raise SystemExit(f"dualpack: the stream gives {len(raw)} bytes, the descriptor says {be_len + le_len}")
    return raw[:be_len], le_for_stream(raw[be_len:], text_len)     # swapping the code words twice is the identity


def check(flash, be_fw, le_fw, arcfw=None, le_loaders=()):
    """[(what, ok, detail)] for a finished image against the builds it was made from."""
    out = []
    free = flash.count(bytes([pack.FILL]))
    out.append(("size", len(flash) <= pack.FLASH_SIZE, f"{len(flash)} bytes of {pack.FLASH_SIZE}, {free} still erased (0xff)"))
    bad = []
    for name in ("sloader", "post1", "firmware", "env", "version"):
        at = find_segment(flash, name)
        try:
            if at is None:
                raise pack.PackError("not found")
            pack.check_segment(name, segment_at(flash, at))
        except pack.PackError as e:
            bad.append(f"{name}: {e}")
    out.append(("segment sums", not bad, "; ".join(bad) or "sloader, post1, firmware, env, version good"))
    be_img, _, _, _ = load_map(be_fw)
    le_img, _, _, _ = load_map(le_fw)
    got_be, got_le = unpack_halves(flash)
    out.append(("big-endian half", got_be == be_img, f"{len(got_be)} bytes " + ("equal to its build" if got_be == be_img else "DIFFER from its build")))
    out.append(("little-endian half", got_le == le_img, f"{len(got_le)} bytes " + ("equal to its build" if got_le == le_img else "DIFFER from its build")))
    for name, data in le_loaders:
        at = SHIFT + (0 if name == "sloader" else 0x4400)
        want = pack.fix_sums(data)
        out.append((f"little-endian {name}", flash[at:at + len(want)] == want, f"at {at:#x}"))
    if arcfw is not None:
        at = find_segment(flash, "arcfw")
        body = segment_at(flash, at)[0x40:] if at is not None else b""
        n, = struct.unpack(">I", body[4:8]) if len(body) >= 8 else (0,)
        ok = body[:4] == b"LZMA" and lzma_decode(body[8:], n) == arcfw
        out.append(("ARC layer", ok, f"{n} bytes " + ("equal to its build" if ok else "DIFFER from its build")))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("measure")
    m.add_argument("be")
    m.add_argument("le")
    c = sub.add_parser("check")
    c.add_argument("image", type=pathlib.Path)
    c.add_argument("--be-fw", required=True, type=pathlib.Path)
    c.add_argument("--le-fw", required=True, type=pathlib.Path)
    c.add_argument("--arcfw", type=pathlib.Path, help="the layer's flash build, as given to --append arcfw")
    c.add_argument("--le-sloader", type=pathlib.Path)
    c.add_argument("--le-post1", type=pathlib.Path)
    sub.add_parser("shift", help="print the little-endian loaders' flash shift in hex")
    i = sub.add_parser("image")
    i.add_argument("prom_json", type=pathlib.Path)
    i.add_argument("out", type=pathlib.Path)
    for n in ("be-fw", "le-fw", "be-sloader", "be-post1", "le-sloader", "le-post1", "be-unpack", "le-unpack", "version"):
        i.add_argument("--" + n, required=True, type=pathlib.Path)
    i.add_argument("--append", action="append", default=[], metavar="NAME=FILE")
    i.add_argument("--pack-arcfw", action="store_true", help="store the appended arcfw layer LZMA-packed (the dual firmware's arcfw build decodes it)")
    i.add_argument("--env", action="append", default=[], metavar="NAME=VALUE")
    i.add_argument("--env-record", type=pathlib.Path, default=pathlib.Path(__file__).with_name("env-record.json"))
    a = ap.parse_args()
    if a.cmd == "shift":
        print("%x" % SHIFT)
        return 0
    if a.cmd == "measure":
        measure(a.be, a.le)
        return 0
    if a.cmd == "check":
        loaders = [(n, getattr(a, "le_" + n).read_bytes()) for n in ("sloader", "post1") if getattr(a, "le_" + n)]
        res = check(a.image.read_bytes(), a.be_fw.read_bytes(), a.le_fw.read_bytes(), a.arcfw.read_bytes() if a.arcfw else None, loaders)
        for what, ok, detail in res:
            print(f"{what:20} {'ok' if ok else 'FAIL'}  {detail}")
        return 0 if all(ok for _, ok, _ in res) else 1
    parts = {n: getattr(a, n.replace("-", "_")).read_bytes() for n in ("be-fw", "le-fw", "be-sloader", "be-post1", "le-sloader", "le-post1", "be-unpack", "le-unpack", "version")}
    flash, n = build_image(a.prom_json, parts, [(k, pathlib.Path(v)) for k, _, v in (x.partition("=") for x in a.append)],
                           {k: v for k, _, v in (e.partition("=") for e in a.env)}, a.env_record, a.pack_arcfw)
    a.out.write_bytes(flash)
    print(f"{hashlib.sha256(flash).hexdigest()}  {a.out}  (stream {n} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
