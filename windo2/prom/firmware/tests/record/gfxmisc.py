"""Record SGI's small display helpers on vectors: the hex byte reader (0x810300e0), the page colour reader
(0x81030170), the text colour pick (0x810301e4) and the mouse packet collector (0x810200f0). Writes
gfxmisc.txt; the Rust tests carry the vectors."""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

IMG = open("/work/rec/fw418.flat", "rb").read()
GETENV = 0x81040850
MOUSE_MOVE = 0x8103D148
TEXT = 0x80610000
OUT = 0x80611000


def fresh():
    fw = Fw(0x81000000, IMG)
    fw.w32(GETENV, 0x3C020000 | (TEXT >> 16)); fw.w32(GETENV + 4, 0x03E00008); fw.w32(GETENV + 8, 0x34420000 | (TEXT & 0xFFFF))
    fw.w32(MOUSE_MOVE, 0x03E00008); fw.w32(MOUSE_MOVE + 4, 0)
    return fw


def call(fw, addr, args):
    mu = fw.mu
    for i, a in enumerate(args):
        mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
    mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
    mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
    mu.emu_start(se(addr), se(SENTINEL), count=100000)
    return mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF


out = []
fw = fresh()
chars = b"09afAFgG/:` @\0"
for c1 in chars:
    for c2 in chars:
        fw.wb(TEXT, bytes([c1, c2]))
        out.append("hex %02x %02x %d" % (c1, c2, call(fw, 0x810300E0, [TEXT])))

for r, g, b in [(0, 0, 0), (255, 255, 255), (0x60, 0x60, 0x70), (0x80, 0x80, 0x80), (0x7f, 0x7f, 0x7f), (0x81, 0x81, 0x81),
                (0xe0, 0xa0, 0xc0), (0, 0, 255), (255, 0, 0), (0xc0, 0xc0, 0x40), (0xa0, 0xa0, 0xa0), (0x40, 0x20, 0xff)]:
    out.append("contrast %d %d %d %d" % (r, g, b, call(fw, 0x810301E4, [r, g, b])))

for text in [b"e0a0c0", b"20", b"", b"ZZ", b"ABCDEF", b"8f9a1b", b"ffffff", b"00000", b"1g2h3i"]:
    f2 = fresh()
    f2.wb(TEXT, text + b"\0\0\0\0\0\0\0\0")
    f2.wb(OUT, bytes(16))
    # a0 = name, a1/a2/a3 = out pointers
    ok = call(f2, 0x81030170, [0x81051A90, OUT, OUT + 4, OUT + 8])
    vals = struct.unpack(">3I", bytes(f2.mu.mem_read(OUT & 0x1FFFFFFF, 12)))
    out.append("pagecolor %s %d %d %d %d" % (text.decode(), ok & 1, *vals))

# The mouse: bytes in, the calls to the toolkit's pointer routine out.
sequences = [
    [0x09, 3, 2], [0x0a, 0xfd, 0xfe], [0x18, 0xfd, 2], [0x28, 3, 0xfe], [0x38, 0xfd, 0xfe], [0x08, 0, 0], [0x0f, 127, 127],
    [0x08, 0x80, 0x80], [0x30, 0x80, 0x80], [0x1c, 0x80, 0x05], [0x07, 1, 1],
    [0x08, 0xfd, 2, 0x77, 0x09, 3, 2, 0x18, 0xfd, 2, 0x08, 1, 1, 0x08, 0xff, 0xff],
]
for seq in sequences:
    f3 = fresh()
    calls = []
    def hook(uc, addr, size, user):
        if addr & 0xFFFFFFFF == MOUSE_MOVE:
            calls.append("%x %x %x" % tuple(uc.reg_read(getattr(mc, "UC_MIPS_REG_%d" % (4 + i))) & 0xFFFFFFFF for i in range(3)))
    f3.mu.hook_add(UC_HOOK_CODE, hook)
    for b in seq:
        call(f3, 0x810200F0, [b])
    out.append("mouse %s -> %s" % (" ".join("%02x" % b for b in seq), "; ".join(calls) or "none"))
open("/work/gfxmisc.txt", "w").write("\n".join(out) + "\n")
print(len(out), "vectors")
