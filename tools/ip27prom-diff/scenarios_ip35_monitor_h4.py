"""Package ip35-monitor-h4 of the IP35 PROM rebuild: eight monitor routines in ip35/prom/src/monitor.rs (0x5594, 0x3a464,
0x3c740, 0x3c7a4, 0x3c838, 0x3c9e0, 0x3d47c, 0x3d844). Callees are stubs; routines that call through the global pointer
table get its slots set to flash-window addresses. 0x5594, 0x3a464 and 0x3c7a4 run from overflow holes.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
R = random.Random(0x35484)
DEV = BUF + 0x3000


def add(scn, same_count=False):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- 0x3a464: the sized load; an unknown size gives what the stack slot held (the stub leaves it as it was)
DATA = BUF + 0x200
for i, (size, a) in enumerate(((1, DATA), (2, DATA), (4, DATA), (8, DATA), (1, DATA + 3), (2, DATA + 2), (4, DATA + 4), (0, DATA),
                               (3, DATA), (16, DATA), (M64, DATA), (1 << 32 | 1, DATA))):
    add(Scenario(name="monitor_h4.load_sized.%d" % i, function=0x3A464, args=(a, size), ram=RAM,
                 init=[(DATA, bytes([0x81, 0x92, 0xA3, 0xB4, 0xC5, 0xD6, 0xE7, 0xF8]))],
                 note="sizes 1, 2, 4 and 8 read unsigned, zero-extended, the whole register compared; others give the slot"))

# ---- 0x3c740: pop a word, push it back as a sign-extended word or with its top byte replaced
POP, PUSH = 0x3D28C, 0x3D948
for i, (popped, tag) in enumerate(((0x1234, M64), (0x8000_0000, M64), (0x1_0000_0001, M64), (M64, M64), (0x1122_3344_5566_7788, 0x99),
                                   (M64, 0), (0, 0x1FF), (0x1122_3344_5566_7788, M64 - 1), (R.getrandbits(64), R.getrandbits(64)))):
    add(Scenario(name="monitor_h4.retag_top_word.%d" % i, function=0x3C740, args=(DEV, tag), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=slots({-31280: POP, -30752: PUSH}), stubs={POP: Stub(ret=popped, args=1), PUSH: Stub(args=2)},
                 note="tag -1 (all 64 bits) pushes the low word sign-extended; any other tag puts its low byte on the top"))

# ---- 0x3c7a4: pop a count, then a word per eight bytes copied to the buffer; the count's end gets a zero
OUT = BUF + 0x400
for i, (count, words) in enumerate(((0, ()), (1, (0x4142434445464748,)), (8, (0x4142434445464748,)), (9, (1, 2)), (16, (3, 4)),
                                    (24, (5, 6, 7)), (0x8000_0000, ()), (0xFFFF_FFF8, ()), (0x1_0000_0000 | 8, (9,)),
                                    (M64, ()), (17, (0x6162636465666768, M64, 0)))):
    pops = [count] + list(words) + [0]
    add(Scenario(name="monitor_h4.pop_bytes_to_buffer.%d" % i, function=0x3C7A4, args=(DEV, OUT), ret_bits=0, ram=RAM,
                 regs={"gp": GP}, init=slots({-31280: POP, -30544: 0x64BE8}) + [(OUT, b"\xaa" * 64)], out=[(OUT, 64)],
                 stubs={POP: Stub(ret=pops, args=1),
                        0x64BE8: Stub(ret=0, args=3, view=lambda m, a: (a[0] - OUT, m.model.read(a[1], 8).hex(), a[2]))},
                 note="the count is a signed 32-bit value: while positive each step copies eight bytes; the zero lands at buf+count"))

# ---- 0x3c838: pop rows into three buffers of 32, then print them last to first
for i, rows in enumerate((0, 1, 2, 3)):
    add(Scenario(name="monitor_h4.pop_and_print_rows.%d" % i, function=0x3C838, args=(DEV, rows), ret_bits=0, ram=RAM,
                 regs={"gp": GP}, init=slots({-31000: 0x3C7A4, -30536: 0x43988}),
                 stubs={0x3C7A4: Stub(ret=0, args=2, view=lambda m, a: (a[0] - DEV, (a[1] >> 5) & 0)),
                        0x43988: Stub(ret=0, args=1, view=lambda m, a: ((a[0] >> 5) & 0,))},
                 note="zero rows do nothing; else a pop per row in order, then a print per row in reverse"))

# ---- 0x3c9e0: sixteen hex digits through the writer, stopping when it fails
for i, (value, fail) in enumerate(((0x0123_4567_89AB_CDEF, None), (0, None), (M64, None), (0xA000_0000_0000_000F, None),
                                   (0x0123_4567_89AB_CDEF, 0x30), (0x0123_4567_89AB_CDEF, 0x36), (0x0123_4567_89AB_CDEF, 0x66),
                                   (0xFEDC_BA98_7654_3210, 0x62), (R.getrandbits(64), None))):
    add(Scenario(name="monitor_h4.print_hex_digits.%d" % i, function=0x3C9E0, args=(value,), ram=RAM, regs={"gp": GP},
                 init=slots({-30504: 0x3C9AC}), stubs={0x3C9AC: Stub(ret=lambda m, a, fail=fail: M64 if a[0] == fail else 0, args=1)},
                 note="each digit, 0-9 as '0'-'9' and 10-15 as 'a'-'f', goes to the writer; a negative answer returns -1"))

# ---- 0x3d47c: uppercase copy, read as doublewords from any alignment
SRC, DST = BUF + 0x600, BUF + 0x700
for i, (text, skew) in enumerate(((b"hello, World 123\0", 0), (b"\0", 0), (b"abcxyz{`@[AZ\0", 3), (b"zzzz\0", 7), (b"a\xe1\xfa\x7a\0", 5),
                                  (b"The quick brown fox\0", 1), (b"x" * 33 + b"\0", 6))):
    add(Scenario(name="monitor_h4.copy_uppercase.%d" % i, function=0x3D47C, args=(DST + 1, SRC + skew), ram=RAM,
                 init=[(SRC, b"\x55" * skew + text + b"\x66" * 16), (DST, b"\xaa" * 64)], out=[(DST, 64)],
                 note="a to z become A to Z, other bytes copy; the zero is written and its address returned"))

# ---- 0x3d844: the record whose word at +8 equals the id, found through the two table pointers
A, B = BUF + 0x2000, BUF + 0x2000 - 0xB0000 + 0x10000
TAB = BUF + 0x2000
for i, (recs, want) in enumerate(((((1, 7, 1), (1, 9, 1), (0, 0, 0)), 9), (((1, 7, 1), (1, 9, 1), (0, 0, 0)), 7),
                                  (((0, 7, 1), (1, 7, 1), (0, 0, 0)), 7), (((1, 7, 1), (1, 9, 1), (0, 0, 0)), 5),
                                  (((0, 0, 0),), 0), (((1, 0xFFFF_FFFF, 1), (0, 0, 0)), M64),
                                  (((1, 0xFFFF_FFFF, 1), (0, 0, 0)), 0xFFFF_FFFF), (((0, 3, 1), (0, 3, 1), (1, 3, 0)), 3),
                                  (((1, 1 << 31, 1), (1, 2, 5), (0, 0, 0)), 1 << 31))):
    base = A + 0x4930
    blob = b"".join(dword(f) + word(i2) + word(0) + dword(x) for f, i2, x in recs)
    add(Scenario(name="monitor_h4.find_record_by_id.%d" % i, function=0x3D844, args=(want,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 30360, dword(A)), (GP - 30352, dword(B)), (base, b"\0" * 0x80), (base, blob)],
                 note="the first record with a nonzero first doubleword and a matching sign-extended id, by the second pointer"))

# ---- 0x5594: the watchpoint prompt; any key but q goes on, q goes to the monitor
for i, (key, args) in enumerate(((0x71, (0x11, 0x22)), (0x61, (0x33, 0x44)), (0, (M64, 1)), (0x51, (5, 6)), (0x171, (7, 8)))):
    add(Scenario(name="monitor_h4.watchpoint_prompt.%d" % i, function=0x5594, args=args, ret_bits=0, ram=RAM,
                 cp0={(14, 0): 0xFFFF_FFFF_8030_1234},
                 stubs={0x43988: Stub(args=1, view=lambda m, a: (a[0] & 0xFFFFF,)), 0x3C9E0: Stub(args=1), 0x3C9AC: Stub(args=1),
                        0x43C78: Stub(ret=key, args=0), 0x5468: Stub(stop=True, args=0), 0x1F64: Stub(stop=True, args=2)},
                 note="two messages with EPC and a newline between; 'q' (0x71) alone tails to the monitor with the arguments"))
