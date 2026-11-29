#!/usr/bin/env python3
"""One table: bytes per image for cm.c's two presets against LZMA, the decoder's size as MIPS, and its instructions per byte.

    bench.py sizes INDIR WORK                   encode every image with each preset (host build), check the round trip, write WORK/streams
    bench.py decode INDIR WORK [--order be|le] [--preset 0|1] [--opt Os|O2] [--image NAME] [--bytes N...]
                                                run one MIPS decoder (build-mips.sh's output in WORK) under Unicorn on those streams

INDIR is `inputs.py`'s output. LZMA is the best of lc/lp/pb as the design's measurements take it (`codecs.py`). `decode` runs
in the toolchain image through tools/toolchain/ctr and needs `build-mips.sh WORK` first. N limits each run to a prefix of the
image; the figure is then that prefix's mean.
"""
import argparse
import lzma
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
CTR = HERE.parent.parent / "toolchain" / "ctr"

# name: input files, concatenated in this order into one stream
IMAGES = {
    "o2-be": ["o2-be.bin"],
    "o2-pair": ["o2-be.bin", "o2-le.bin"],
    "ip27": ["ip27-body.bin", "ip27-monitor.bin"],
    "ip35-prom": ["ip35-body.bin"],
    "ip35": ["ip35-body.bin", "ip35-monitor.bin"],
}


def lzma_best(data):
    best = None
    for lc in (0, 1, 2, 3):
        for lp in (0, 2):
            for pb in (0, 2):
                if lc + lp > 4:
                    continue
                f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb,
                      "dict_size": max(1 << 16, 1 << (len(data) - 1).bit_length())}]
                n = len(lzma.compress(data, format=lzma.FORMAT_RAW, filters=f))
                best = n if best is None else min(best, n)
    return best


def host_build(work, preset):
    exe = work / f"cm{preset}"
    subprocess.run(["cc", "-O2", f"-DPRESET={preset}", "-o", exe, HERE / "cm.c", "-lm"], check=True)
    return exe


def sizes(indir, work):
    work.mkdir(parents=True, exist_ok=True)
    (work / "streams").mkdir(exist_ok=True)
    exes = {p: host_build(work, p) for p in (0, 1)}
    print("| image | raw | LZMA best | lean | full |")
    print("|---|---|---|---|---|")
    for name, parts in IMAGES.items():
        files = [indir / p for p in parts]
        raw = b"".join(f.read_bytes() for f in files)
        (work / "streams" / f"{name}.bin").write_bytes(raw)
        row = [name, len(raw), lzma_best(raw)]
        for p, exe in exes.items():
            out = work / "streams" / f"{name}.p{p}.cm"
            subprocess.run([exe, "enc", *files, out], check=True, capture_output=True)
            back = work / "streams" / f"{name}.p{p}.out"
            subprocess.run([exe, "dec", out, str(len(raw)), back], check=True)
            if back.read_bytes() != raw:
                raise SystemExit(f"bench: preset {p} does not round trip {name}")
            back.unlink()
            row.append(out.stat().st_size)
        print("| " + " | ".join(str(x) for x in row) + " |", flush=True)


def decode(work, order, preset, opt, image, ns):
    """Instructions of one MIPS decoder build on the first N bytes of one image's stream, for each N (0: the set-up alone)."""
    d = f"{'mips' if order == 'be' else 'mipsel'}-p{preset}-{opt}"
    entry = (work / "elite" / d / "cm.entry").read_text().strip()
    cmd = ["python3", "/src/tools/pack/elite/mipsrun.py", f"/w/elite/{d}/cm.bin", "0x" + entry, order,
           f"/w/streams/{image}.p{preset}.cm", f"/w/streams/{image}.bin", "--fast", "0", *map(str, ns)]
    r = subprocess.run([CTR, work, *cmd], capture_output=True, text=True)
    print(f"{d} {image}: " + " | ".join(r.stdout.strip().splitlines()) + (r.stderr[-300:] if r.returncode else ""), flush=True)
    return r.returncode


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("cmd", choices=["sizes", "decode"])
    ap.add_argument("indir", type=pathlib.Path, help="inputs.py's output")
    ap.add_argument("work", type=pathlib.Path, help="build-mips.sh's work directory")
    ap.add_argument("--order", choices=["be", "le"], default="be")
    ap.add_argument("--preset", type=int, choices=[0, 1], default=1)
    ap.add_argument("--opt", choices=["Os", "O2"], default="O2")
    ap.add_argument("--image", choices=list(IMAGES), default="o2-pair")
    ap.add_argument("--bytes", type=int, nargs="*", default=[0])
    a = ap.parse_args(argv)
    work = a.work.resolve()
    if a.cmd == "sizes":
        sizes(a.indir.resolve(), work)
        return 0
    return decode(work, a.order, a.preset, a.opt, a.image, a.bytes)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
