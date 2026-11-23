"""Record what SGI's segment finder answers for generated flash images.

    record_segment.py [--rev 4.8] STOCK_FLASH > ../sloader/tests/segment_expect.rs

Each case is a small image of segments, some damaged on purpose, laid out by
`build()`. The same builder is in tests/segment.rs; the recorded answers
(segment offsets, 0 for none) are what the Rust finder must reproduce. Run in
sgi-retools' toolchain container (unicorn):
    tools/re-run --workspace DIR python3 shoji/windo2/prom/tools/record_segment.py ...
"""
import struct
import sys

import stockrun

BASE = 0x80010000
SIZE = 0x2000
ALIGN = 0x100
NAMES = [b"post1", b"firmware", b"post"]
HANG = 0xFFFFFFFF
# Entry points of SGI's finder per PROM release: next segment, find a name, find a name with a good body.
ENTRIES = {"4.18": (0x17B8, 0x16D0, 0x1750), "4.8": (0x1758, 0x1670, 0x16F0)}

# (name, offset, body words, damage); damage: "", "header", "body", "magic",
# "odd-length", "empty-name"
CASES = {
    "good": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "")],
    "damaged-body-then-good-copy": [(b"post1", 0x200, 0x40, "body"), (b"post1", 0x800, 0x20, ""),
                                    (b"firmware", 0x400, 0x80, "")],
    "damaged-header": [(b"post1", 0x200, 0x40, "header"), (b"firmware", 0x400, 0x80, "")],
    "no-magic": [(b"post1", 0x200, 0x40, "magic"), (b"firmware", 0x400, 0x80, "")],
    "length-not-a-word-multiple": [(b"post1", 0x200, 0x40, "odd-length"), (b"firmware", 0x400, 0x80, "")],
    "empty-name-ends-the-list": [(b"post1", 0x200, 0x10, "empty-name"), (b"firmware", 0x400, 0x80, "")],
    "misaligned-segment": [(b"post1", 0x280, 0x40, ""), (b"firmware", 0x400, 0x80, "")],
    "name-prefixes": [(b"post", 0x200, 0x10, ""), (b"post11", 0x300, 0x10, ""), (b"post1", 0x400, 0x10, ""),
                      (b"firmware", 0x600, 0x10, "")],
    "firmware-body-damaged": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "body")],
    "overlapping": [(b"post1", 0x200, 0x3f, ""), (b"firmware", 0x300, 0x3f, "")],
    "minimal-body": [(b"post1", 0x200, 1, ""), (b"firmware", 0x300, 1, "")],
    "runs-past-the-window": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x1f00, 0x100, "")],
    "empty-window": [],
}


def build(spec):
    img = bytearray(SIZE)
    for name, off, nwords, damage in spec:
        length = 0x40 + 4 * nwords + (1 if damage == "odd-length" else 0)
        seg = bytearray(0x40 + 4 * nwords)
        seg[8:12] = b"BAD!" if damage == "magic" else b"SHDR"
        seg[12:16] = struct.pack(">I", length)
        seg[16] = 0 if damage == "empty-name" else len(name)
        seg[20:20 + len(name)] = name
        for i in range(nwords - 1):
            seg[0x40 + 4 * i:0x44 + 4 * i] = struct.pack(">I", (0x1000193 * (i + 1) + off) & 0xFFFFFFFF)
        total = sum(struct.unpack(">%dI" % (nwords - 1), seg[0x40:0x40 + 4 * (nwords - 1)])) & 0xFFFFFFFF if nwords > 1 else 0
        seg[0x40 + 4 * (nwords - 1):0x44 + 4 * (nwords - 1)] = struct.pack(">I", -total & 0xFFFFFFFF)
        hsum = sum(struct.unpack(">15I", seg[:0x3C])) & 0xFFFFFFFF
        seg[0x3C:0x40] = struct.pack(">I", -hsum & 0xFFFFFFFF)
        if damage == "header":
            seg[0x20] ^= 1
        if damage == "body":
            seg[0x44] ^= 1
        n = min(len(seg), SIZE - off)
        img[off:off + n] = seg[:n]
    return bytes(img)


def record(flash, spec, rev):
    chain_at, find_at, checked_at = ENTRIES[rev]
    image = build(spec)

    def call(entry, *args):
        # A fresh machine per call: nothing one call leaves behind may matter.
        r = stockrun.Run(flash)
        r.mu.mem_write(0x10000, image)
        r.mu.mem_write(0x3000, struct.pack(">IIII", BASE, BASE + SIZE, ALIGN, 0x80000))
        for i, n in enumerate(NAMES):
            r.mu.mem_write(0x3100 + 0x20 * i, n + b"\0")
        r.max_insns = 60000
        v = r.run(0xFFFFFFFFBFC00000 | entry, args=args, sp=0xFFFFFFFF80002000, ra=0xFFFFFFFFBFC00004)
        # Unicorn reports the return to the caller's address as a failed read.
        assert r.error is None or "READ_UNMAPPED" in r.error, (r.error, [hex(p) for p in r.pcs[-6:]], hex(entry))
        if len(r.pcs) >= r.max_insns:
            return HANG        # stock loops without end on this input
        v &= 0xFFFFFFFF
        return v - BASE if v else 0

    desc = 0xFFFFFFFF80003000
    out = {"chain": [], "find": [], "checked": []}
    cur = 0
    for _ in range(12):
        cur = call(chain_at, desc, (0xFFFFFFFF00000000 | (BASE + cur)) if cur else 0)
        out["chain"].append(cur)
        if not cur or cur == HANG:
            break
    for i, n in enumerate(NAMES):
        np = 0xFFFFFFFF80003100 + 0x20 * i
        out["find"].append(call(find_at, desc, np, 0))
        out["checked"].append(call(checked_at, desc, np, 0))
    return out


def main():
    rev = "4.18"
    if sys.argv[1] == "--rev":
        rev = sys.argv[2]
        del sys.argv[1:3]
    flash = open(sys.argv[1], "rb").read()
    print("// Recorded from the stock segment finder by windo2/prom/tools/record_segment.py.")
    print("// Offsets into the generated image; 0 means none, u32::MAX that stock loops without end. Do not edit.")
    print("pub struct Expect {")
    print("    pub case: &'static str,")
    print("    pub chain: &'static [u32],")
    print("    pub find: [u32; 3],")
    print("    pub checked: [u32; 3],")
    print("}")
    print("pub const EXPECT: &[Expect] = &[")
    for name, spec in CASES.items():
        o = record(flash, spec, rev)
        print("    Expect { case: \"%s\", chain: &[%s], find: [%s], checked: [%s] }," % (
            name, ", ".join(hex(x) for x in o["chain"]), ", ".join(hex(x) for x in o["find"]),
            ", ".join(hex(x) for x in o["checked"])))
    print("];")


main()
