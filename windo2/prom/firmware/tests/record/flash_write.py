"""Record SGI's flash routines under Unicorn: the word writer (0x81003450), segment creation (0x810394d0)
and rewrite (0x810396f0). The flash is RAM here. The area table's finish and write-enable entries are stubs
that log, the assertion routine (0x81003f5c) is a stub that logs and returns, and setjmp's buffer is left to
the stock code. Writes tests/flash_write_stock.txt.

    tools/re-run --workspace DIR python3 rec/flash_write.py > flash_write_stock.txt

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses).
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

WRITE_WORD = 0x81003450
CREATE = 0x810394D0
UPDATE = 0x810396F0
ASSERT = 0x81003F5C
AREA = 0x80600000
FLASH = 0x80610000
POOL = 0x80650000
STUB_ENABLE = 0x80670000
STUB_FINISH = 0x80670010
STUB_WRITE = 0x80670020
STATE = 0x80680000
NAME = 0x80690000
VERSION = 0x806A0000
PRINTF = 0x810442DC
SEG_SIZE = 0x1000
SEG = FLASH + 0x100


def reg(mu, r):
    return mu.reg_read(r) & 0xFFFFFFFF


def mk(trace_words=False):
    """A firmware image with an area table at AREA. With trace_words the table's word writer is a stub that
    logs (offset in the flash, word) instead of programming."""
    fw = load_flat("/work/rec/fw418.flat")
    writer = STUB_WRITE if trace_words else WRITE_WORD
    table = [FLASH, FLASH + SEG_SIZE * 4, 0x100, SEG_SIZE * 4, writer, STUB_FINISH, STUB_ENABLE]
    for i, v in enumerate(table):
        fw.w32(AREA + 4 * i, v)
    for a in (STUB_ENABLE, STUB_FINISH, STUB_WRITE, PRINTF, ASSERT):
        fw.w32(a, 0x03E00008)   # jr ra
        fw.w32(a + 4, 0)
    fw.events, fw.asserts, fw.prints = [], [], []

    def log(entry):
        return lambda mu, addr, size, user: fw.events.append(entry(mu))

    hooks = {
        STUB_ENABLE: log(lambda mu: "E%d" % reg(mu, mc.UC_MIPS_REG_4)),
        STUB_FINISH: log(lambda mu: "F"),
        STUB_WRITE: log(lambda mu: "W%x:%08x" % (reg(mu, mc.UC_MIPS_REG_4) - FLASH, reg(mu, mc.UC_MIPS_REG_5))),
        PRINTF: lambda mu, a, s, u: fw.prints.append(fw.cstr(reg(mu, mc.UC_MIPS_REG_4))),
        ASSERT: lambda mu, a, s, u: fw.asserts.append(
            (fw.cstr(reg(mu, mc.UC_MIPS_REG_4)), fw.cstr(reg(mu, mc.UC_MIPS_REG_5)), reg(mu, mc.UC_MIPS_REG_6))),
    }
    for a, f in hooks.items():
        fw.mu.hook_add(UC_HOOK_CODE, f, begin=se(a), end=se(a))
    return fw


def rd(fw, a, n):
    return bytes(fw.mu.mem_read(a & 0x1FFFFFFF, n))


def take(fw):
    out = " ".join(fw.events)
    del fw.events[:]
    return out


def asserted(fw):
    return ";".join("%s@%s:%d" % (e.decode(), f.decode(), line) for e, f, line in fw.asserts)


def printed(fw):
    return ";".join(p.decode().replace("\n", "\\n") for p in fw.prints)


def ret(fw):
    return reg(fw.mu, mc.UC_MIPS_REG_2)


def text(token):
    """`-` is the empty string and `c*n` is n copies of c."""
    if token == "-":
        return ""
    if "*" in token:
        c, n = token.split("*")
        return c * int(n)
    return token


def create(fw, name, version, length, body):
    fw.wb(POOL, body)
    fw.wb(NAME, name.encode() + b"\0")
    fw.wb(VERSION, version.encode() + b"\0")
    fw.call(CREATE, (AREA, SEG, NAME, VERSION), stack=(POOL, length))


def seg_end(length):
    return SEG + ((length + 3) & ~3) + 0x44


def erased(fw):
    fw.wb(FLASH, b"\xff" * (SEG_SIZE * 4))
    return fw


def main():
    # word writer: one call per case, with the state counter before and after
    for start, word in [(0, 0x01020304), (0xFC, 0xA5A5A5A5), (0xFD, 0x00FF00FF), (0xFE, 0x80818283),
                        (0xFF, 0xDEADBEEF), (0xFC, 0x11223344), (0x100, 0x55667788), (0xFFFFFFFF, 0x0A0B0C0D)]:
        fw = mk()
        fw.w32(STATE, start)
        fw.call(WRITE_WORD, (FLASH, word, STATE))
        print("word %x %x: %s %x" % (start, word, rd(fw, FLASH, 4).hex(), struct.unpack(">I", rd(fw, STATE, 4))[0]))
    body = bytes((i * 7 + 3) & 0xFF for i in range(0x400))
    newbody = bytes((i * 11 + 5) & 0xFF for i in range(0x400))
    cases = [("env", "v1.0", 0x3F0 - 0x44), ("a", "b", 4), ("name-of-some-length", "1.23.4567", 100), ("-", "-", 0),
             ("x", "y", 1), ("x", "y", 2), ("x", "y", 3), ("x", "y", 5), ("x", "y", 7),
             ("n*254", "v", 8), ("n*255", "v", 8), ("n*300", "v", 8), ("n", "v*254", 8), ("n", "v*255", 8)]
    for n, v, length in cases:
        name, version = text(n), text(v)
        fw = erased(mk())
        create(fw, name, version, length, body)
        end = seg_end(length)
        print("create %s %s %d: ret %x | calls %s | asserts %s | flash %s" % (
            n, v, length, ret(fw), take(fw), asserted(fw), rd(fw, SEG, end - SEG + 4).hex()))
        if len(name) < 255 and len(version) < 255:
            fw.wb(POOL, newbody)
            fw.call(UPDATE, (AREA, SEG, POOL))
            print("update %s %s %d: ret %x | calls %s | flash %s" % (n, v, length, ret(fw), take(fw),
                  rd(fw, SEG, end - SEG + 4).hex()))
    # the same operations with the word writer stubbed: every programmed word, in order
    for n, v, length in [("a", "b", 4), ("-", "-", 0), ("x", "y", 5)]:
        name, version = text(n), text(v)
        real = erased(mk())
        create(real, name, version, length, body)
        traced = mk(trace_words=True)
        create(traced, name, version, length, body)
        print("order create %s %s %d: %s" % (n, v, length, take(traced)))
        traced.wb(FLASH, rd(real, FLASH, 0x400))
        traced.wb(POOL, newbody)
        traced.call(UPDATE, (AREA, SEG, POOL))
        print("order update %s %s %d: %s" % (n, v, length, take(traced)))
    # rewrite refused: erased flash, a misaligned segment, a damaged header, a length that is not a multiple of 4
    # and a missing magic word (the last two with the balance word fixed up so only that field is wrong)
    fw = erased(mk())
    fw.wb(POOL, body)
    fw.call(UPDATE, (AREA, FLASH, POOL))
    print("update-invalid erased: ret %x | calls %s | print %s | flash %s" % (
        ret(fw), take(fw), printed(fw), rd(fw, FLASH, 0x40).hex()))
    for variant in ("misaligned", "damaged", "odd-length", "no-magic"):
        fw = erased(mk())
        create(fw, "a", "b", 4, body)
        take(fw)
        raw = bytearray(rd(fw, SEG, 0x48))
        at = SEG
        if variant == "misaligned":
            at = SEG + 4
        elif variant == "damaged":
            raw[0x14] ^= 1
        else:
            if variant == "odd-length":
                struct.pack_into(">I", raw, 12, 0x49)
            else:
                struct.pack_into(">I", raw, 8, 0x53484445)
            struct.pack_into(">I", raw, 60, -sum(struct.unpack(">15I", bytes(raw[:60]))) & 0xFFFFFFFF)
        fw.wb(SEG, bytes(raw))
        fw.wb(POOL, newbody)
        fw.prints[:] = []
        fw.call(UPDATE, (AREA, at, POOL))
        print("update-invalid %s: ret %x | calls %s | print %s | flash %s" % (
            variant, ret(fw), take(fw), printed(fw), rd(fw, SEG, 0x48).hex()))


main()
