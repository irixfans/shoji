"""Package ip35-libc-r9 of the IP35 PROM rebuild: the print of one formatted value (0x218dc), the hex digits of a byte
(0x29ec4) and the hex and text appenders (0x2a5bc, 0x2a63c) in ip35/prom/src/libc.rs.

The print routine's two callees are stubs that log their arguments, which include the buffer's address on the stack. The
digit table is the image's own, read through the PROM's global pointer. The appenders run the real string length and hex
routines. Their loops retire fewer or more instructions than SGI's (a count in a different register, no recomputed flags),
so those scenarios do not require the same count.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, REAL_GP, dword

DST = BUF + 0x100
SRC = BUF + 0x300
POOL = BUF + 0x2000


def add(scn, same_count=True):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


# ---- 0x218dc: format one value, then print the result

for i, (fmt, value, slot) in enumerate([(POOL + 0x40, 5, POOL), (0, M64, POOL + 8), (M64, 0, 0), (BUF + 0x10, 0x1234_5678_9ABC_DEF0, POOL + 0x100),
                                        (POOL + 0x80, 1 << 63, POOL + 0x18)]):
    add(Scenario(name="libc.print_formatted_value.%d" % i, function=0x218DC, args=(fmt, value), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31608, dword(slot))], ret_bits=0,
                 stubs={0x675F4: Stub(ret=7, args=3), 0x680CC: Stub(ret=0, args=2)},
                 note="the buffer address, format and value go to the formatter, then the buffer and the table's string to the printer"))

# ---- 0x29ec4: two hex digits

for i, (byte, dst) in enumerate([(0x00, DST), (0xFF, DST), (0xA5, DST + 1), (0x3C, DST + 2), (0x0F, DST), (0xF0, DST + 3),
                                 (0x1234_5678_9ABC_DE7B, DST), (0x1_0000_0000_0000_0090, DST + 1)]):
    add(Scenario(name="libc.hex_byte.%d" % i, function=0x29EC4, args=(dst, byte), ram=RAM, regs={"gp": REAL_GP}, ret_bits=0,
                 init=[(DST, b"\x5A" * 8)], out=[(DST, 8)],
                 note="the high digit then the low digit, no terminator; bits above the low byte are ignored, bytes around are kept"))

# ---- 0x2a5bc: append hex

for i, (prefix, data, n) in enumerate([(b"", b"", 0), (b"ab\0", b"\x00", 1), (b"x\0", b"\xDE\xAD\xBE\xEF", 4), (b"0123456789\0", bytes(range(0x7C, 0x8C)), 16),
                                       (b"q\0", b"\x12\x34", -1), (b"q\0", b"\x12\x34", -3), (b"\0", b"\xFF", 1)]):
    add(Scenario(name="libc.append_hex.%d" % i, function=0x2A5BC, args=(DST, SRC, n & M64), ram=RAM, regs={"gp": REAL_GP}, ret_bits=0,
                 init=[(DST, b"\x5A" * 64), (DST, prefix), (SRC, data)], out=[(DST, 64), (SRC, 16)], budget=400000,
                 note="the hex of the bytes after the existing string and a terminator; nothing but the terminator for a count of zero or less"),
        same_count=False)

# ---- 0x2a63c: append text

TEXTS = [
    (b"", b"", 0),
    (b"ab\0", b"hello", 5),
    (b"\0", b"a:b;c", 5),
    (b"k\0", b"\x01\x1f\x7f\x80\xfe", 5),
    (b"\0", b"   ", 3),
    (b"\0", b"\xff", 1),
    (b"\0", b"x \xffy\x00z", 6),
    (b"\0", b"~ !", 3),
    (b"\0", b"abc", -2),
    (b"zz\0", b" ", 1),
]
for i, (prefix, data, n) in enumerate(TEXTS):
    add(Scenario(name="libc.append_text.%d" % i, function=0x2A63C, args=(DST, SRC, n & M64), ram=RAM, ret_bits=0,
                 init=[(DST, b"\x5A" * 32), (DST, prefix), (SRC, data + b"\x5A" * 8)], out=[(DST, 32), (SRC, 16)], budget=400000,
                 note="':' and ';' become '?' and 0xff a space in the source, other visible bytes are copied, control and high bytes become '.', spaces vanish and a lone space stands when nothing was kept"),
        same_count=False)
