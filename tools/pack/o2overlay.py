#!/usr/bin/env python3
"""What overlays cost the O2's dual stream: the cold modules cut out of both firmware builds and stored apart.

    o2overlay.py BE_FW BE_NM LE_FW LE_NM EXECUTED

BE_FW and LE_FW are the built firmware segments, BE_NM and LE_NM `nm -C -S -n --defined-only` of their ELFs, EXECUTED
the translation blocks of a run ("ADDRESS LENGTH" lines, hex address). A module is cold when no block of the run
touched one of its functions. Nothing is written but stdout: each row is the bytes of one way of storing the images.
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dualpack as dp  # noqa: E402


def functions(nm_text):
    """(address, size, module) of every text symbol; the Rust ones by their first path element after the crate."""
    out = []
    for line in nm_text.splitlines():
        m = re.match(r"([0-9a-f]{8}) ([0-9a-f]{8}) [tT] (.*)", line)
        if m:
            name = m.group(3)
            mod = name.split("::")[1] if name.startswith("firmware::") else "(runtime)"
            out.append((int(m.group(1), 16), int(m.group(2), 16), mod))
    return out


def cold_modules(funcs, executed):
    hot = {mod for a, n, mod in funcs if any(a < ea + el and ea < a + n for ea, el in executed)}
    return {mod for _, _, mod in funcs} - hot - {"(runtime)"}


def cut(image, funcs, cold):
    """(hot image, cold bytes): the cold modules' functions taken out of the image in address order."""
    ranges = sorted((a - dp.RAM_BASE, a - dp.RAM_BASE + n) for a, n, mod in funcs if mod in cold)
    hot, coldb, at = bytearray(), bytearray(), 0
    for lo, hi in ranges:
        hot += image[at:lo]
        coldb += image[lo:hi]
        at = hi
    return bytes(hot + image[at:]), bytes(coldb)


def main(argv):
    be_fw, be_nm, le_fw, le_nm, ex = argv[1:6]
    be, _, _, _ = dp.load_map(Path(be_fw).read_bytes())
    le, _, le_text, _ = dp.load_map(Path(le_fw).read_bytes())
    executed = [(int(a, 0), int(n)) for a, n in (l.split() for l in Path(ex).read_text().splitlines())]
    bf, lf = functions(Path(be_nm).read_text()), functions(Path(le_nm).read_text())
    cold = cold_modules(bf, executed)
    be_hot, be_cold = cut(be, bf, cold)
    le_hot, le_cold = cut(le, lf, cold)
    sw = dp.swap32
    size = dp.lzma_raw
    single = len(dp.dual_stream(be, le, le_text))
    hot = len(size(be_hot + sw(le_hot)))
    rows = [("one stream (no overlays)", single),
            ("hot stream, both halves", hot),
            ("cold code, each half its own overlay", len(size(be_cold)) + len(size(sw(le_cold)))),
            ("cold code, both halves in one overlay", len(size(be_cold + sw(le_cold)))),
            ("cold code, big-endian alone", len(size(be_cold))),
            ("hot stream, big-endian half alone", len(size(be_hot)))]
    print(f"cold modules: {len(cold)} of {len({m for _, _, m in bf})}, cold code {len(be_cold)} bytes big-endian, {len(le_cold)} little-endian")
    for name, v in rows:
        print(f"{name:44} {v}")
    print(f"{'overlay penalty, one overlay for both':44} {hot + rows[3][1] - single}")
    print(f"{'overlay penalty, an overlay per half':44} {hot + rows[2][1] - single}")
    by = {}
    for a, n, m in bf:
        if m in cold:
            by[m] = by.get(m, 0) + n
    for m, n in sorted(by.items(), key=lambda kv: -kv[1])[:12]:
        print(f"  cold module {m:32} {n}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
