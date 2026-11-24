"""Record SGI's text-prompt helpers under Unicorn: the address parser (0x81042a84), the host-part picker
(0x81042a40), the word counter (0x810471f8) and the tab drawer (0x81043184), whose device calls go to stubs that
log them. Writes tests/text_prompts_stock.txt, which the text_prompts unit tests replay.

    tools/re-run --workspace DIR python3 rec/text_prompts.py > text_prompts_stock.txt
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

PARSE = 0x81042A84
HOST = 0x81042A40
WORDS = 0x810471F8
DRAW = 0x81043184
DEVICE = 0x81072140
OPS = 0x80600000
STUBS = 0x80601000
TAB = 0x80610000
PANE = 0x80611000
BUF = 0x80620000
OUT = 0x80621000

fw = load_flat("/work/rec/fw418.flat")
log = []


def u(a, n):
    return bytes(fw.mu.mem_read(a & 0x1FFFFFFF, n))


def word(a):
    return struct.unpack(">I", u(a, 4))[0]


fw.w32(DEVICE + 0xC, OPS)
fw.w32(DEVICE + 0x10, 0x1234)
for k, off in enumerate((0x4, 0x14, 0x18)):
    fw.w32(OPS + off, STUBS + 8 * k)
    fw.w32(STUBS + 8 * k, 0x03E00008)
    fw.w32(STUBS + 8 * k + 4, 0)


def regs(mu):
    return [mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % i)) & 0xFFFFFFFF for i in (4, 5, 6, 7)]


def colour(mu, addr, size, user):
    log.append("c %d" % regs(mu)[1])


def move(mu, addr, size, user):
    r = regs(mu)
    log.append("m %d %d" % (struct.unpack(">i", struct.pack(">I", r[1]))[0], struct.unpack(">i", struct.pack(">I", r[2]))[0]))


def blit(mu, addr, size, user):
    p = regs(mu)[1]
    d, w, h, x, y, adv, res, stride = struct.unpack(">IHHhhHHH", u(p, 18))
    log.append("b 0x%x %d %d %d %d %d %d" % (d, w, h, x, y, adv, stride))


for k, f in enumerate((colour, move, blit)):
    fw.mu.hook_add(UC_HOOK_CODE, f, begin=se(STUBS + 8 * k), end=se(STUBS + 8 * k))


def ret():
    return fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF


def main():
    texts = ["1", "10.1", "192.168.1.2", "0x7f.0.0.1", "0177.1", "255.255.255.255", "1.2.3", "1.2.3.4.5", "1..2", "a", "0x", "0xFF", "0Xaf.1",
             "08.09", "10.20.30.40 ", "10.20.30.40\t", "10.20.30.40x", "128.1", "1.2.3.4.", "  1", "300.1.1.1", "0", "00", "1.2.3.", "0x1G"]
    for t in texts:
        fw.wb(BUF, t.encode() + b"\0")
        fw.w32(OUT, 0xDEADBEEF)
        fw.call(PARSE, (OUT, BUF))
        print("parse %s: %x %x" % (t.encode().hex(), word(OUT), ret() - (OUT & 0xFFFFFFFF)))
    for v in (0, 1, 0x7FFFFFFF, 0x80000000, 0x80FFFFFF, 0xBFFFFFFF, 0xC0000000, 0xDEADBEEF, 0xFFFFFFFF, 0x12345678):
        fw.call(HOST, (v,))
        print("host %x: %x" % (v, ret()))
    for t in ["", "one", "  one  two three", "\t\n x", "a b", "word", "   ", "x   y   z   w"]:
        fw.wb(BUF, t.encode() + b"\0")
        fw.wb(OUT, b"\xaa" * 16)
        fw.call(WORDS, (BUF, OUT))
        first = u(OUT, 16).split(b"\0")[0]
        print("words %s: %d %s" % (t.encode().hex() or "-", ret(), first.hex() or "-"))
    for flags in (0x0C, 0x0E, 0x00, 0x02):
        for state in range(8):
            for current in (0, 1):
                fw.w32(PANE + 0x28, TAB if current else 0)
                fw.w32(TAB + 0x28, PANE)
                fw.w32(TAB + 0x10, 100)
                fw.w32(TAB + 0x14, 200)
                fw.w32(TAB + 0x20, state)
                fw.wb(TAB + 0xE, struct.pack(">H", flags))
                del log[:]
                fw.call(DRAW, (TAB,))
                print("tab %x %d %d: %s" % (flags, state, current, ";".join(log)))


main()
