"""The images the tool knows: where the bytes load, the calling convention, and which chips routine map describes them.

An image is a flat file plus a load map. Addresses are the ones the code runs at (and the ones chips records), so a
function's bytes are found through the map, not by an offset into the file. Inputs come from the test bench
(SHOJI_BENCH) and a checkout of the chips repository (CHIPS_DIR or --chips); neither is part of this repository."""
import dataclasses
import json
import os
import struct

# (first address, end address, shift): address - (first address of the image) + shift is the file offset of address
O2_CHUNKS = ((0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10))


@dataclasses.dataclass
class Image:
    name: str
    data: bytes
    chunks: tuple            # ((lo, hi, shift), ...): the file offset of an address is address - chunks[0][0] + shift
    abi: str                 # "o32" or "n64"
    chips_json: str          # path of the chips routine map, relative to the chips checkout
    segment: str             # the segment of the map to lift
    file: str = ""           # where the bytes came from (for the manifest)

    def offset(self, addr):
        for lo, hi, shift in self.chunks:
            if lo <= addr < hi:
                return addr - self.chunks[0][0] + shift
        raise KeyError(hex(addr))

    def has(self, addr):
        return any(lo <= addr < hi for lo, hi, _ in self.chunks)

    def word(self, addr):
        o = self.offset(addr)
        return struct.unpack(">I", self.data[o:o + 4])[0]

    def canon(self, a):
        """a, or the address in this image of the alias a names (kseg0, kseg1, xkphys) when that is inside the image."""
        if self.abi == "o32":
            if not 0x80000000 <= a < 0xC0000000:
                return a
            keep, p = 0xE0000000, a & 0x1FFFFFFF
        else:
            if a >> 32 == 0xFFFFFFFF and 0x80000000 <= a & 0xFFFFFFFF < 0xC0000000:
                p = a & 0x1FFFFFFF
            elif a >> 62 in (2, 3):
                p = a & 0xFFFFFFFFFF
            else:
                return a
            keep = ~0xFFFFFFFFFF & 0xFFFFFFFFFFFFFFFF
        for lo, hi, _ in self.chunks:
            c = (lo & keep) | p
            if lo <= c < hi:
                return c
        return a

    def gp(self):
        """The global pointer the code builds (the same constant everywhere), or None: only the 64-bit images keep one in a register."""
        if self.abi != "n64":
            return None
        import jumps
        return jumps.find_gp(self)

    def read(self, addr, n):
        o = self.offset(addr)
        return self.data[o:o + n]

    def routines(self, chips):
        """[Routine] of the chips map for this image's segment, sorted by address."""
        with open(os.path.join(chips, self.chips_json)) as f:
            c = json.load(f)
        out = []
        for f in c["functions"]:
            if f["address"]["segment"] != self.segment:
                continue
            a = int(f["address"]["address"], 16)
            if not self.has(a):
                continue
            out.append(Routine(a, int(f["size"], 16), f.get("name"), f.get("confidence"), f.get("grade"), f.get("aliases", [])))
        out.sort(key=lambda r: r.addr)
        return out


@dataclasses.dataclass
class Routine:
    addr: int
    size: int
    name: str = None
    confidence: int = None
    grade: str = None
    aliases: list = dataclasses.field(default_factory=list)


def slurp(path):
    with open(path, "rb") as f:
        return f.read()


def bench():
    p = os.environ.get("SHOJI_BENCH")
    if not p:
        raise SystemExit("SHOJI_BENCH names the test bench (source a bench env file); it holds the SGI images")
    return p


def load(name, bench_dir=None):
    b = bench_dir or bench()
    if name == "o2":
        path = os.path.join(b, "ip32", "prom-unpack", "segments", "firmware.bin")
        return Image("o2", slurp(path), O2_CHUNKS, "o32", "software/firmware/ip32/generated/ip32prom-4.18.image.code.json", "firmware", path)
    if name == "indy":
        path = os.path.join(b, "ip24", "ip24prom-5.3revB10.bin")
        d = slurp(path)
        return Image("indy", d, ((0xBFC00000, 0xBFC00000 + len(d), 0),), "o32", "software/firmware/ip22/generated/ip24prom-5.3revb10.bin.code.json", "image", path)
    if name in ("ip27", "ip35"):
        path = os.path.join(b, name, name + "prom.payload.bin")
        d = slurp(path)
        code = {"ip27": "ip27prom-6.156.img", "ip35": "ip35prom-6.210.img"}[name]
        base = 0xC00000001FC00000
        return Image(name, d, ((base, base + len(d), 0),), "n64", "software/firmware/%s/generated/%s.code.json" % (name, code), name + "prom", path)
    raise SystemExit("unknown image %r (o2, indy, ip27, ip35)" % name)


NAMES = ("o2", "indy", "ip27", "ip35")
