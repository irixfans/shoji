#!/usr/bin/env python3
"""Cut the pieces the dual-boot image stores out of the stock and rebuilt PROM files, as flat files the coder reads.

    inputs.py OUTDIR --o2-be FW --o2-le FW --ip27 ip27prom.bin --ip35 ip35prom.bin

The O2 pieces are the RAM image of each build's load-map segment (`dualpack.load_map`); the little-endian code words are
swapped so they read like the big-endian twins, as the dual stream stores them. For the IP27 and IP35 the nested base I/O
monitor's gzip stream is inflated to its ELF and the rest of the file is the body.
"""
import argparse
import pathlib
import sys
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import dualpack  # noqa: E402


def split_gzip(image):
    start = image.find(b"\x1f\x8b\x08")
    if start < 0:
        raise SystemExit("inputs: no gzip stream in the image")
    d = zlib.decompressobj(31)
    elf = d.decompress(image[start:])
    return image[:start] + d.unused_data, elf


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("outdir")
    ap.add_argument("--o2-be")
    ap.add_argument("--o2-le")
    ap.add_argument("--ip27")
    ap.add_argument("--ip35")
    a = ap.parse_args(argv)
    out = pathlib.Path(a.outdir)
    out.mkdir(parents=True, exist_ok=True)
    if a.o2_be and a.o2_le:
        be, _, _, _ = dualpack.load_map(pathlib.Path(a.o2_be).read_bytes())
        le, _, le_text, _ = dualpack.load_map(pathlib.Path(a.o2_le).read_bytes())
        (out / "o2-be.bin").write_bytes(be)
        (out / "o2-le.bin").write_bytes(dualpack.le_for_stream(le, le_text))
    for name in ("ip27", "ip35"):
        path = getattr(a, name)
        if path:
            body, elf = split_gzip(pathlib.Path(path).read_bytes())
            (out / f"{name}-body.bin").write_bytes(body)
            (out / f"{name}-monitor.bin").write_bytes(elf)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
