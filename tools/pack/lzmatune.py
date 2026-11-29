#!/usr/bin/env python3
"""Measure what LZMA settings, encoders and stream orders buy on the O2 dual stream. Nothing here ships: `dualpack.py`
packs the image and `ip32/prom/unpack` decodes it, both fixed at lc 1, lp 2, pb 2.

    lzmatune.py settings BE_FW LE_FW [--encoder xz|7z] [--jobs N] [--top N]   stream size at every lc, lp and pb the encoder takes
    lzmatune.py encoders BE_FW LE_FW [--lc N --lp N --pb N]      one setting, each encoder option
    lzmatune.py orders BE_FW LE_FW [--lc N ...] [--unpack-be F --unpack-le F]   stream orders: size, the prefix a big-endian CPU
                                                                 decodes and, with unpackers, its instruction count
    lzmatune.py cost BE_FW LE_FW --unpack-be F --unpack-le F [--lc N ...]   decode instructions per output byte (Unicorn) of the
                                                                 current order with unpackers built for --lc, --lp, --pb

BE_FW and LE_FW are built firmware segments, as for `dualpack.py measure`. The 7z encoder needs p7zip's `7z` (the toolchain
image has it); the LZMA1 raw stream is the 7z archive's one packed stream, with no end marker (the decoder stops at its length).
"""
import argparse
import lzma
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import dualpack as dp  # noqa: E402

CURRENT = (1, 2, 2)


def dict_size(n):
    return max(1 << 16, 1 << (n - 1).bit_length())


def _filters(n, lc, lp, pb, mf, nice, depth):
    return [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb, "mf": mf,
             "nice_len": nice, "depth": depth, "dict_size": dict_size(n)}]


def decodes(stream, data, lc, lp, pb):
    """True when the raw LZMA1 stream gives `data`; the decoder stops at len(data), so a stream with no end marker passes."""
    d = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=_filters(len(data), lc, lp, pb, lzma.MF_BT4, 273, 0))
    try:
        return d.decompress(stream, max_length=len(data)) == data
    except lzma.LZMAError:
        return False


def xz_raw(data, lc, lp, pb, mf=lzma.MF_BT4, nice=273, depth=512):
    """liblzma at `xz -9e`'s mode, with its end marker. lc + lp must be at most 4. depth 512 is -9e's."""
    out = lzma.compress(data, format=lzma.FORMAT_RAW, filters=_filters(len(data), lc, lp, pb, mf, nice, depth))
    if not decodes(out, data, lc, lp, pb):
        raise SystemExit("lzmatune: xz stream does not round trip")
    return out


def sevenz_raw(data, lc, lp, pb, fb=273, mc=None, mf="bt4", a=1):
    """p7zip's LZMA encoder (any lc 0-8, lp 0-4): the one packed stream of a single-file 7z archive, no end marker."""
    exe = shutil.which("7z") or shutil.which("7za") or shutil.which("7zr")
    if not exe:
        raise SystemExit("lzmatune: no 7z on PATH (run in the toolchain image)")
    m = f"-m0=lzma:d={dict_size(len(data)).bit_length() - 1}:lc={lc}:lp={lp}:pb={pb}:fb={fb}:mf={mf}:a={a}" + (f":mc={mc}" if mc else "")
    with tempfile.TemporaryDirectory() as d:
        src, arc = pathlib.Path(d, "in"), pathlib.Path(d, "out.7z")
        src.write_bytes(data)
        subprocess.run([exe, "a", "-t7z", m, "-mf=off", "-mhc=off", "-ms=off", "-mmt=1", str(arc), str(src)], check=True, capture_output=True)
        raw = arc.read_bytes()
        # liblzma cannot decode lc + lp over 4, so 7z itself checks the archive
        if subprocess.run([exe, "e", "-so", str(arc)], check=True, capture_output=True).stdout != data:
            raise SystemExit("lzmatune: 7z stream does not round trip")
    nxt, = struct.unpack("<Q", raw[12:20])           # the start header: next header's offset, from byte 32
    return raw[32:32 + nxt]


def images(be_path, le_path):
    """(big-endian image, little-endian image with its code words swapped, text length): what dualpack.py streams."""
    be, _, be_text, _ = dp.load_map(pathlib.Path(be_path).read_bytes())
    le, _, le_text, _ = dp.load_map(pathlib.Path(le_path).read_bytes())
    if len(be) != len(le) or be_text != le_text:
        raise SystemExit("lzmatune: the two builds do not share a layout")
    return be, dp.le_for_stream(le, le_text), le_text


def layouts(be, le, text):
    """name -> list of (image, lo, hi) pieces in stream order; the first image's pieces are not all a prefix in the
    interleaved orders, which is the point: a big-endian CPU decodes up to its last piece."""
    img = {"be": be, "le": le}
    n = len(be)
    out = {"big-endian, then little-endian (shipped)": [("be", 0, n), ("le", 0, n)],
           "little-endian, then big-endian": [("le", 0, n), ("be", 0, n)],
           "code of both, then data of both": [("be", 0, text), ("le", 0, text), ("be", text, n), ("le", text, n)]}
    for g in (1 << 12, 1 << 14, 1 << 16):
        pieces = []
        for lo in range(0, text, g):
            pieces += [("be", lo, min(lo + g, text)), ("le", lo, min(lo + g, text))]
        out[f"code interleaved in {g >> 10} KiB blocks, then data of both"] = pieces + [("be", text, n), ("le", text, n)]
    return img, out


def lay(img, pieces):
    return b"".join(img[w][lo:hi] for w, lo, hi in pieces)


def unlay(data, pieces, n):
    """Inverse of `lay`: the two images back, given the stream bytes and the pieces' order."""
    got, at = {"be": bytearray(n), "le": bytearray(n)}, 0
    for w, lo, hi in pieces:
        got[w][lo:hi] = data[at:at + hi - lo]
        at += hi - lo
    return bytes(got["be"]), bytes(got["le"])


def be_prefix(pieces):
    """Bytes of the stream a big-endian CPU decodes: up to the end of its last piece."""
    at, last = 0, 0
    for w, lo, hi in pieces:
        at += hi - lo
        if w == "be":
            last = at
    return last


def _settings_one(args):
    enc, data, lc, lp, pb = args
    return (lc, lp, pb), len(xz_raw(data, lc, lp, pb) if enc == "xz" else sevenz_raw(data, lc, lp, pb))


def settings(data, enc, jobs):
    combos = [(lc, lp, pb) for lc in range(5) for lp in range(5) for pb in range(5) if enc == "7z" or lc + lp <= 4]
    with ProcessPoolExecutor(jobs) as ex:
        return dict(ex.map(_settings_one, [(enc, data, *c) for c in combos]))


def encoder_rows(data, lc, lp, pb):
    rows = [("xz -9e (dualpack.py): bt4, nice 273, depth 512", lambda: xz_raw(data, lc, lp, pb))]
    rows += [(f"xz bt4, nice 273, depth {d}", lambda d=d: xz_raw(data, lc, lp, pb, depth=d)) for d in (0, 4096, 65536, 1 << 20)]
    rows += [("xz bt3, nice 273, depth 512", lambda: xz_raw(data, lc, lp, pb, mf=lzma.MF_BT3)),
             ("xz hc4, nice 273, depth 512", lambda: xz_raw(data, lc, lp, pb, mf=lzma.MF_HC4)),
             ("xz bt4, nice 128, depth 512", lambda: xz_raw(data, lc, lp, pb, nice=128))]
    rows += [(f"7z bt4, fb 273, mc {mc}", lambda mc=mc: sevenz_raw(data, lc, lp, pb, mc=mc)) for mc in (None, 1000, 100000, 10000000)]
    rows += [("7z bt4, fb 273, fast parse (a=0)", lambda: sevenz_raw(data, lc, lp, pb, a=0)),
             ("7z bt3, fb 273", lambda: sevenz_raw(data, lc, lp, pb, mf="bt3")),
             ("7z hc4, fb 273", lambda: sevenz_raw(data, lc, lp, pb, mf="hc4"))]
    return [(name, len(fn())) for name, fn in rows]


def stream_for(data, lc, lp, pb):
    """The shipped encoder's stream; 7z's where liblzma refuses the setting."""
    return xz_raw(data, lc, lp, pb) if lc + lp <= 4 else sevenz_raw(data, lc, lp, pb)


def cost(be_path, le_path, unpack_be, unpack_le, setting=CURRENT):
    """(big-endian instructions, per byte it decodes, little-endian instructions, per byte): the thunk to the firmware's entry
    under Unicorn, as dualcount.py counts it, for the shipped order at `setting`, with unpackers built for that setting."""
    import dualcount
    be, le, text = images(be_path, le_path)
    stream = stream_for(be + le, *setting)
    base = dp.load_map(pathlib.Path(be_path).read_bytes())[3]
    chunk = dp.staging(pathlib.Path(unpack_be).read_bytes(), pathlib.Path(unpack_le).read_bytes(), stream, len(be), len(le), text, base)
    (bt, _), (lt, _) = dualcount.count(chunk, False), dualcount.count(chunk, True)
    return bt, bt / len(be), lt, lt / (len(be) + len(le))


def md(rows, head):
    print("| " + " | ".join(head) + " |\n|" + "---|" * len(head))
    for r in rows:
        print("| " + " | ".join(str(c) for c in r) + " |")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", choices=("settings", "encoders", "orders", "cost"))
    ap.add_argument("be")
    ap.add_argument("le")
    ap.add_argument("--encoder", choices=("xz", "7z"), default="xz")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--top", type=int, default=25, help="rows to print, best first")
    ap.add_argument("--lc", type=int, default=CURRENT[0])
    ap.add_argument("--lp", type=int, default=CURRENT[1])
    ap.add_argument("--pb", type=int, default=CURRENT[2])
    ap.add_argument("--unpack-be")
    ap.add_argument("--unpack-le")
    a = ap.parse_args(argv)
    be, le, text = images(a.be, a.le)
    data = be + le
    if a.cmd == "settings":
        sizes = settings(data, a.encoder, a.jobs)
        best = min(sizes.values())
        md([(f"{lc} {lp} {pb}", s, f"{s - sizes.get(CURRENT, s):+d}") for (lc, lp, pb), s in sorted(sizes.items(), key=lambda kv: kv[1])][:a.top],
           ("lc lp pb", "bytes", "against 1 2 2"))
        print(f"\n{len(sizes)} settings, best {best}, current {sizes.get(CURRENT)}")
    elif a.cmd == "encoders":
        md(encoder_rows(data, a.lc, a.lp, a.pb), ("encoder", "bytes"))
    elif a.cmd == "orders":
        img, lays = layouts(be, le, text)
        rows = []
        for name, pieces in lays.items():
            d = lay(img, pieces)
            s = len(xz_raw(d, a.lc, a.lp, a.pb))
            row = (name, s, be_prefix(pieces), f"{be_prefix(pieces) / len(be):.2f}")
            if a.unpack_be:
                # A big-endian CPU decodes over its staging chunk, which a longer prefix would overrun, so the little-endian
                # unpacker stands in: it decodes the prefix into scratch (checked against the real big-endian count for the shipped order).
                base = dp.load_map(pathlib.Path(a.be).read_bytes())[3]
                chunk = dp.staging(pathlib.Path(a.unpack_be).read_bytes(), pathlib.Path(a.unpack_le).read_bytes(),
                                   xz_raw(d, a.lc, a.lp, a.pb), be_prefix(pieces), 0, text, base)
                import dualcount
                n = dualcount.count(chunk, True)[0]
                row += (f"{n / 1e6:.1f} million", f"{n / be_prefix(pieces):.2f}")
            rows.append(row)
        md(rows, ("order", "bytes", "bytes a big-endian CPU decodes", "times the image")
           + (("big-endian instructions", "per byte") if a.unpack_be else ()))
    else:
        bt, bp, lt, lp_ = cost(a.be, a.le, a.unpack_be, a.unpack_le, (a.lc, a.lp, a.pb))
        print(f"big-endian {bt} instructions, {bp:.2f} per output byte; little-endian {lt}, {lp_:.2f} per output byte")
    return 0


if __name__ == "__main__":
    sys.exit(main())
