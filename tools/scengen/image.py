"""The image the generator works on: its ISA, where it sits in guest memory, which routines it has, and where its bytes come from.

A description is a committed JSON file (`images/<name>.json`) written by `scengen describe` from the chips repository's generated
`<prom>.prom.json` (segment, load address, regions) and `<prom>.code.json` (routines), plus a scan of the image's own code for the
globals it reaches. The image bytes are the user's own, from the test bench, and are never committed.
"""
import dataclasses
import hashlib
import json
import os
import subprocess
from collections import Counter

M32, M64 = 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF
HERE = os.path.dirname(os.path.abspath(__file__))
IMAGES = os.path.join(HERE, "images")
MIB = 1 << 20

# Where each image comes from. `prom` is the chips file stem, `file` the segment's bytes inside the test bench. Everything else
# (load address, size, regions, routines) is read from chips' generated files by `describe`.
SPECS = {
    "o2": dict(family="ip32", prom="ip32prom-4.18.image", segment="firmware", file="ip32/prom-unpack/segments/firmware.bin", abi="o32"),
    "indy": dict(family="ip22", prom="ip24prom-5.3revb10.bin", segment="image", file="ip24/ip24prom-5.3revB10.bin", abi="o32"),
    "ip27": dict(family="ip27", prom="ip27prom-6.156.img", segment="ip27prom", file="ip27/ip27prom.payload.bin", abi="n64"),
    "ip35": dict(family="ip35", prom="ip35prom-6.210.img", segment="ip35prom", file="ip35/ip35prom.payload.bin", abi="n64"),
}
NAMES = tuple(SPECS)

# Physical ranges of each machine's I/O space (a read there is a scripted device read). Hardware layout, not in chips' image maps.
# The Origin and Onyx 3000 hubs sit in xkphys uncached space with bits 58:56 of the address set (hub, I/O and node registers, any NASID in
# bits 39:32 and up): physical addresses of 2^56 and above, which only the patched Unicorn (unicorn/README.md) can reach.
UNCACHED_SPACES = (0x0100000000000000, 0x0800000000000000)
DEVICES = {"ip32": ((0x10000000, 0x20000000),), "ip22": ((0x1F000000, 0x1FC00000),), "ip27": ((0x10000000, 0x40000000), UNCACHED_SPACES),
           "ip35": ((0x10000000, 0x40000000), UNCACHED_SPACES)}
# Physical memory the harness uses itself: low memory, the argument arena, stacks, the register file, a lifted build and its trampoline.
RESERVED = ((0, 0x10000), (0x200000, 0x210000), (0xD00000, 0xF20000), (0x2000000, 0x3000000))
TLB_PA = 0x0C000000        # n64: 16 MiB aligned physical page the image's xkseg 32 MiB window maps to (the image keeps its offset in the window)


def pa_of(ea):
    """The physical address of an address in a compatibility segment or xkphys (the spellings routines use for RAM and devices)."""
    return ea & 0x07FFFFFFFFFFFFFF if ea >> 62 == 2 else ea & 0x1FFFFFFF


@dataclasses.dataclass
class Image:
    name: str
    base: int                   # run-time address of the first byte of the image
    size: int                   # bytes mapped from `base`: the segment, then zeroed memory above it where its statics sit
    chunks: tuple               # (first address, end address, file offset shift): how the file's bytes sit in memory
    code_end: int               # the end of the last routine
    ram: bytearray              # the image as the guest sees it at start
    functions: list             # [(address, size, name or None, confidence, grade)] from chips, sorted
    source: dict                # what the data came from: file name, sha256, chips commit
    abi: str = "o32"            # "o32" (32-bit registers and addresses, a0-a3) or "n64" (64-bit, a0-a7)
    family: str = ""
    gp: int = None              # the global pointer the image's own code sets up, when it does
    code: tuple = ()            # ((lo, hi), ...) the routines' extents
    ram_windows: tuple = ()     # ((physical address, size), ...) zero memory the routines' statics live in
    devices: tuple = ()         # ((physical lo, hi), ...) scripted device space
    tlb_pa: int = None          # n64: the physical address of the image behind its TLB mapping
    _called: frozenset = dataclasses.field(default=None, repr=False, compare=False)

    @property
    def wide(self):
        return self.abi == "n64"

    @property
    def nargs(self):
        return 8 if self.wide else 4

    @property
    def mask(self):
        return M64 if self.wide else M32

    @property
    def wbytes(self):
        return 8 if self.wide else 4

    def fetch(self, addr):
        o = addr - self.base
        return int.from_bytes(self.ram[o:o + 4], "big")

    def called(self):
        """Every address a jal in the routines' code names: a routine that is not one is a piece of whatever jumps into it, not a callee."""
        if self._called is None:
            out = set()
            for a, size, *_ in self.functions:
                for p in range(a, a + size, 4):
                    w = self.fetch(p)
                    if w >> 26 == 3:
                        out.add((p + 4) & ~0x0FFFFFFF & (M64 if p >> 32 else M32) | (w & 0x3FFFFFF) << 2)
            self._called = frozenset(out)
        return self._called

    def routine(self, addr):
        for a, s, *_ in self.functions:
            if a == addr:
                return a, s
        raise KeyError(hex(addr))

    def sizes(self):
        return {a: s for a, s, *_ in self.functions}

    def names(self):
        return {a: n for a, s, n, *_ in self.functions}

    def is_static(self, ea):
        """Whether a fixed address a routine builds is worth seeding: image data, a RAM window, or low memory."""
        if self.base <= ea < self.base + self.size:
            return ea >= self.code_end
        pa = pa_of(ea)
        return pa < 0x10000 or any(w <= pa < w + sz for w, sz in self.ram_windows)


def git_head(path):
    try:
        return subprocess.run(["git", "-C", path, "rev-parse", "--short=12", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except Exception:
        return ""


# -- the description file

def description_path(name):
    return os.path.join(IMAGES, name + ".json")


def read_description(name):
    with open(description_path(name)) as f:
        return json.load(f)


def write_description(d):
    """The header on one line and one routine per line, so a regeneration diffs by routine."""
    os.makedirs(IMAGES, exist_ok=True)
    head = {k: v for k, v in d.items() if k != "functions"}
    with open(description_path(d["name"]), "w") as f:
        f.write("{" + json.dumps(head, sort_keys=True, separators=(",", ":"))[1:-1] + ',"functions":[\n')
        f.write(",\n".join(json.dumps(x, separators=(",", ":")) for x in d["functions"]))
        f.write("\n]}\n")


def _merge(ranges):
    out = []
    for lo, hi in sorted(ranges):
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out


def describe(name, bench, chips):
    """The description of image `name` from chips' generated files and the image's own bytes (see the module docstring)."""
    spec = SPECS[name]
    gdir = os.path.join(chips, "software", "firmware", spec["family"], "generated")
    with open(os.path.join(gdir, spec["prom"] + ".prom.json")) as f:
        prom = json.load(f)
    with open(os.path.join(gdir, spec["prom"] + ".code.json")) as f:
        code = json.load(f)
    seg = next(s for s in prom["segments"] if s["name"] == spec["segment"])
    length = int(seg["length"], 16)
    if seg.get("load"):
        base = int(seg["load"], 16)
    else:                    # a flat image with no load address: a string's address less its offset in the file
        s = next(s for s in prom["strings"] if s["address"]["segment"] == spec["segment"])
        base = int(s["address"]["address"], 16) - int(s["address"]["offset"], 16)
    if seg.get("regions"):
        chunks = [[int(r["address"], 16), int(r["address"], 16) + int(r["length"], 16), int(r["offset"], 16) - (int(r["address"], 16) - base)]
                  for r in seg["regions"]]
    else:
        chunks = [[base, base + length, 0]]
    funcs = sorted([int(f["address"]["address"], 16), int(f["size"], 16), f.get("name"), f.get("confidence"), f["grade"]]
                   for f in code["functions"] if f["address"]["segment"] == spec["segment"])
    ranges = _merge((a, a + s) for a, s, *_ in funcs)
    d = dict(schema=1, name=name, family=spec["family"], abi=spec["abi"], prom=spec["prom"], segment=spec["segment"], file=spec["file"],
             base=base, length=length, size=(length + MIB - 1) // MIB * MIB, chunks=chunks, entry=seg.get("entry"), chips=git_head(chips),
             gp=None, ram_windows=[], devices=[list(r) for r in DEVICES[spec["family"]]], code=ranges, code_end=ranges[-1][1], functions=funcs)
    img = load(name, bench, description=d)
    d["gp"] = find_gp(img)
    d["ram_windows"] = scan_statics(img)
    return d


def find_gp(img):
    """The global pointer the image's own startup code builds into $28 (`lui`, then adds and shifts) that points into the image: the commonest, or None."""
    import mips
    vals, m = Counter(), img.mask
    for a, s, *_ in img.functions:
        ins = mips.decode_range(img.fetch, a, s)
        for k, i in sorted(ins.items()):
            if i.name != "lui" or i.rt != 28:
                continue
            v, n = mips.sx(i.uimm << 16, 32) & m, k + 4
            while n in ins:
                j = ins[n]
                if j.name in ("addiu", "daddiu", "ori") and j.rs == 28 and j.rt == 28:
                    v = (v | j.uimm) if j.name == "ori" else (v + j.imm) & m
                elif j.name == "dsll" and j.rt == 28 and j.rd == 28:
                    v = (v << (j.w >> 6 & 31)) & m
                else:
                    break
                n += 4
            if img.base <= v < img.base + img.size:
                vals[v] += 1
    return vals.most_common(1)[0][0] if vals else None


def scan_statics(img, min_refs=8):
    """Up to four 1 MiB RAM windows holding the fixed addresses the routines build (not the image, I/O space or the harness's memory)."""
    import mips
    blocks = Counter()
    for a, s, *_ in img.functions:
        for ea, n, st in mips.global_refs(mips.build_cfg(img.fetch, a, s), lambda ea: True, img.wide):
            if not img.base <= ea < img.base + img.size:
                blocks[pa_of(ea) // MIB * MIB] += 1
    ipa = img.tlb_pa if img.tlb_pa is not None else pa_of(img.base)
    out = [[pa, MIB] for pa, n in blocks.most_common()
           if n >= min_refs and not any(lo < pa + MIB and pa < hi for lo, hi in RESERVED + img.devices + ((ipa, ipa + img.size),))]
    return sorted(out[:4])


# -- loading

def load(name, bench=None, chips=None, description=None):
    """The image `name`: its description (committed, or given) and the bytes from the test bench (`SHOJI_BENCH`)."""
    bench = bench or os.environ.get("SHOJI_BENCH")
    if not bench:
        raise SystemExit("set SHOJI_BENCH (the test bench) or pass --bench")
    d = description or read_description(name)
    with open(os.path.join(bench, d["file"]), "rb") as f:
        seg = f.read()
    base, size = d["base"], d["size"]
    ram = bytearray(size)
    for lo, hi, shift in d["chunks"]:
        ram[lo - base:hi - base] = seg[lo - base + shift:hi - base + shift]
    return Image(name=name, base=base, size=size, chunks=tuple(map(tuple, d["chunks"])), code_end=d["code_end"], ram=ram,
                 functions=[tuple(f) for f in d["functions"]], abi=d["abi"], family=d["family"], gp=d.get("gp"),
                 code=tuple(map(tuple, d["code"])), ram_windows=tuple(map(tuple, d["ram_windows"])), devices=tuple(map(tuple, d["devices"])),
                 tlb_pa=TLB_PA + (base & 0x1FFFFFF) if base > M32 else None,
                 source={"image": os.path.basename(d["file"]), "sha256": hashlib.sha256(seg).hexdigest()[:16], "chips": d["chips"]})
