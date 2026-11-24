#!/usr/bin/env python3
"""Module map of the IP27 PROM rebuild: which functions each work package holds, which of them the stock run
executes and which are rebuilt.

    modmap.py [--json]              run from origint/prom
    modmap.py --unrebuilt SLICE     the functions SLICE executes that are not rebuilt, by flash range

Reads functions.txt, the stock run's blocks (executed.txt is the banner slice; each executed.d/NAME.txt is
slice NAME, cumulative from reset) and the `.text.fn_<offset>` sections in src/.
Prints a table; with --json writes the map as JSON on stdout.
"""
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent.parent
PACKAGES = [
    ("a", [(0x00000, 0x01a58)]), ("b", [(0x01cd8, 0x034ec)]), ("c", [(0x034ec, 0x06674)]),
    ("d", [(0x0a630, 0x0adcc), (0x12820, 0x12c94), (0x157fc, 0x16728), (0x1bc5c, 0x1be24),
           (0x2ac3c, 0x2ad8c), (0x326e8, 0x328ac), (0x4cf50, 0x4cfa8)]),
    ("e", [(0x1878c, 0x1bb4c)]), ("f", [(0x25c88, 0x2716c)]), ("g", [(0x2716c, 0x27ddc)]),
    ("h", [(0x371ac, 0x3e07c)]), ("i", [(0x3e7cc, 0x41efc)]), ("j", [(0x4421c, 0x474a8)]),
    ("k", [(0x5399c, 0x54e84)]), ("o", [(0x54e84, 0x55590)]),
    ("l", [(0x55590, 0x57e78)]), ("m", [(0x57e78, 0x595cc)]),
    ("n", [(0x595cc, 0x5af80)]),
]


def read_blocks(path):
    ran = []
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            a, n = line.split()
            ran.append((int(a, 16), int(a, 16) + int(n, 16)))
    return ran


def load_slices():
    """{name: [(lo, hi), ...]} for the banner (executed.txt) and each executed.d/NAME.txt, by name."""
    slices = {"banner": read_blocks(HERE / "executed.txt")}
    for p in sorted((HERE / "executed.d").glob("*.txt")):
        slices[p.stem] = read_blocks(p)
    return slices


def load():
    fns = []
    for line in (HERE / "functions.txt").read_text().splitlines():
        if line and not line.startswith("#"):
            off, size, name = line.split()
            fns.append((int(off, 16), int(size, 16), name))
    done = set()
    for p in (HERE / "src").rglob("*.rs"):
        lines = p.read_text().splitlines()
        for i, line in enumerate(lines):
            m = re.search(r'(?:link_section = "|\.section )\.text\.(?:k1\.|ovf\.)?fn_([0-9a-f]+)', line)
            if m and not any("cfg(feature" in x for x in lines[max(0, i - 8):i + 1]):
                done.add(int(m.group(1), 16))
    return fns, load_slices()["banner"], done


def package_of(off):
    for pkg, spans in PACKAGES:
        if any(lo <= off < hi for lo, hi in spans):
            return pkg
    return None


def build():
    fns, ran, done = load()
    out = []
    for pkg, spans in PACKAGES:
        members = [f for f in fns if any(lo <= f[0] < hi for lo, hi in spans)]
        rows = []
        for off, size, name in members:
            executed = any(off <= a < off + size for a, _ in ran)
            rows.append({"entry": off, "size": size, "name": name, "executed": executed, "rebuilt": off in done})
        out.append({"package": pkg, "ranges": spans, "functions": rows})
    return out


def executed_by(fns, ran):
    return [f for f in fns if any(f[0] <= a < f[0] + f[1] for a, _ in ran)]


def unrebuilt(slice_name):
    """Runs of the slice's executed functions that are not rebuilt; a run breaks at a rebuilt or
    unexecuted function, so each line is a stretch of SGI's bytes that the slice reaches."""
    fns, _, done = load()
    slices = load_slices()
    if slice_name not in slices:
        raise SystemExit("no slice %r (have: %s)" % (slice_name, ", ".join(slices)))
    ran = executed_by(fns, slices[slice_name])
    hit = {f[0] for f in ran}
    runs, cur = [], []
    for off, size, name in fns:
        if off in hit and off not in done:
            cur.append((off, size, name))
        elif cur:
            runs.append(cur)
            cur = []
    if cur:
        runs.append(cur)
    for run in runs:
        lo, end = run[0][0], run[-1][0] + run[-1][1]
        pkgs = sorted({package_of(o) or "" for o, _, _ in run})
        label = ",".join("pk_" + p if p else "none" for p in pkgs)
        print("%#07x-%#07x  %-8s %2d functions, %5d bytes: %s" % (
            lo, end, label, len(run), sum(s for _, s, _ in run), " ".join(n for _, _, n in run)))
    print("%d functions, %d runs" % (sum(len(r) for r in runs), len(runs)))


def main():
    if "--unrebuilt" in sys.argv:
        unrebuilt(sys.argv[sys.argv.index("--unrebuilt") + 1])
        return
    m = build()
    if "--json" in sys.argv:
        print(json.dumps(m, indent=1))
        return
    tf = tr = tb = rb = 0
    for p in m:
        n = len(p["functions"])
        r = sum(f["rebuilt"] for f in p["functions"])
        e = sum(f["executed"] for f in p["functions"])
        bytes_ = sum(f["size"] for f in p["functions"])
        rbytes = sum(f["size"] for f in p["functions"] if f["rebuilt"])
        print("pk_%s  %3d functions (%3d executed)  %2d rebuilt  %5d of %5d bytes" % (p["package"], n, e, r, rbytes, bytes_))
        tf += e
        tr += sum(f["rebuilt"] for f in p["functions"] if f["executed"])
        tb += bytes_
        rb += rbytes
    print("executed functions rebuilt: %d of %d; bytes of function range rebuilt: %d of %d" % (tr, tf, rb, tb))
    fns, _, done = load()
    for name, ran in load_slices().items():
        ex = executed_by(fns, ran)
        nr = sum(f[0] in done for f in ex)
        print("slice %-8s %4d blocks  %3d functions executed  %3d rebuilt  %3d not rebuilt" % (
            name, len(ran), len(ex), nr, len(ex) - nr))


if __name__ == "__main__":
    main()
