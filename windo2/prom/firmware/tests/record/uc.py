"""Run SGI's firmware routines under Unicorn at their run-time addresses.

Used by stockfmt.py to record what the stock formatter prints; sgi-retools' container has unicorn:

    tools/re-run --workspace DIR python3 rec/stockfmt.py

DIR/rec holds these scripts and fw418.flat (the 4.18 firmware segment at its run-time addresses, load
0x81000000); the container sees DIR as /work.
"""
import struct

from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN
import unicorn.mips_const as mc

RAM = 0x02000000
SENTINEL = 0x80700000
STACK = 0x80800000


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


class Fw:
    def __init__(self, base, image, bss_end=0x81080000):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.mem_map(0, RAM)
        self.mu.mem_write(base & 0x1FFFFFFF, bytes(image))
        self.mu.mem_write((base + len(image)) & 0x1FFFFFFF, bytes(bss_end - base - len(image)))
        self.mu.mem_write(SENTINEL & 0x1FFFFFFF, bytes(8))

    def w32(self, a, v):
        self.mu.mem_write(a & 0x1FFFFFFF, struct.pack(">I", v & 0xFFFFFFFF))

    def wb(self, a, b):
        self.mu.mem_write(a & 0x1FFFFFFF, bytes(b))

    def cstr(self, a):
        out = b""
        while True:
            c = bytes(self.mu.mem_read((a + len(out)) & 0x1FFFFFFF, 1))
            if c == b"\0":
                return out
            out += c

    def call(self, addr, args=(), stack=()):
        """An o32 call with up to four register arguments; returns when the routine reaches the sentinel."""
        for i, a in enumerate(args):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
        for i, a in enumerate(stack):
            self.w32(STACK - 0x100 + 0x10 + 4 * i, a)
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(addr), se(SENTINEL))


def load_flat(path, base=0x81000000):
    return Fw(base, open(path, "rb").read())
