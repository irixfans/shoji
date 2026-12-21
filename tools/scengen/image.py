"""The image the generator works on: where it lives in guest memory, which routines it has, and where its bytes come from.

Only the O2's 4.18 firmware segment is described. The routine map is the chips repository's generated code.json; the image is
promkit's unpack of the stock PROM, never committed.
"""
import dataclasses
import hashlib
import json
import os
import subprocess

M32 = 0xFFFFFFFF


@dataclasses.dataclass
class Image:
    name: str
    base: int                   # run-time address of the first byte of the image in guest RAM
    size: int
    chunks: tuple               # (first address, end address, file offset shift): how the file's bytes sit in RAM
    code_end: int               # routines are below this address; data above
    ram: bytearray              # the image as the guest sees it at start
    functions: list             # [(address, size, name or None, confidence, grade)] from chips, sorted
    source: dict                # what the data came from: file name, sha256, chips commit

    def fetch(self, addr):
        o = addr - self.base
        return int.from_bytes(self.ram[o:o + 4], "big")

    def routine(self, addr):
        for a, s, *_ in self.functions:
            if a == addr:
                return a, s
        raise KeyError(hex(addr))

    def sizes(self):
        return {a: s for a, s, *_ in self.functions}

    def names(self):
        return {a: n for a, s, n, *_ in self.functions}


# the O2 4.18 firmware segment, as ip32/prom/firmware/build.rs lays it out: three runs, the later two shifted by header padding
O2_FW_CHUNKS = ((0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10))
O2_FW = dict(name="ip32fw-4.18", base=0x81000000, size=0x100000, chunks=O2_FW_CHUNKS, code_end=0x81048E70)


def git_head(path):
    try:
        return subprocess.run(["git", "-C", path, "rev-parse", "--short=12", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except Exception:
        return ""


def chips_functions(chips_dir, image="ip32prom-4.18.image"):
    p = os.path.join(chips_dir, "software/firmware/ip32/generated", image + ".code.json")
    out = []
    for f in json.load(open(p))["functions"]:
        if f["address"]["segment"] != "firmware":
            continue
        out.append((int(f["address"]["address"], 16), int(f["size"], 16), f.get("name"), f.get("confidence"), f["grade"]))
    return sorted(out)


FUNCTIONS_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "functions-ip32fw-4.18.txt")


def read_functions(path=FUNCTIONS_FILE):
    out = []
    for line in open(path):
        if line.strip() and not line.startswith("#"):
            a, s, n, c, g = line.split()
            out.append((int(a, 16), int(s), None if n == "-" else n, None if c == "-" else int(c), g))
    return sorted(out)


def write_functions(funcs, chips_commit, path=FUNCTIONS_FILE):
    with open(path, "w") as f:
        f.write("# O2 4.18 firmware routines: address size name confidence grade, from chips software/firmware/ip32/generated/ip32prom-4.18.image.code.json\n")
        f.write("# chips commit %s; regenerate with `scengen functions --chips DIR`\n" % chips_commit)
        for a, s, n, c, g in funcs:
            f.write("%08x %d %s %s %s\n" % (a, s, n or "-", "-" if c is None else c, g))


def load_o2fw(bench=None, chips=None):
    """The 4.18 firmware segment from the test bench (`TESTBENCH`) and the routine map: chips' code.json when `chips` (or CHIPS_DIR) names a
    checkout, else the copy committed here."""
    bench = bench or os.environ.get("TESTBENCH")
    chips = chips or os.environ.get("CHIPS_DIR")
    if not bench:
        raise SystemExit("set TESTBENCH (the test bench) or pass --bench")
    path = os.path.join(bench, "ip32", "prom-unpack", "segments", "firmware.bin")
    seg = open(path, "rb").read()
    ram = bytearray(O2_FW["size"])      # the 384 KiB segment, then the zeroed memory above it where the firmware's statics sit
    for lo, hi, shift in O2_FW["chunks"]:
        ram[lo - O2_FW["base"]:hi - O2_FW["base"]] = seg[lo - O2_FW["base"] + shift:hi - O2_FW["base"] + shift]
    funcs = chips_functions(chips) if chips else read_functions()
    commit = git_head(chips) if chips else open(FUNCTIONS_FILE).readlines()[1].split()[3].rstrip(";")
    funcs = [f for f in funcs if f[0] < O2_FW["code_end"]]
    return Image(functions=funcs, ram=ram, source={"image": "firmware.bin (O2 4.18)", "sha256": hashlib.sha256(seg).hexdigest()[:16],
                                                    "chips": commit}, **O2_FW)
