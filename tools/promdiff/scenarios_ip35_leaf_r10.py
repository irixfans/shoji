"""Package ip35-leaf-r10 of the IP35 PROM rebuild: four leaf routines in ip35/prom/src/leaf.rs (a buffer byte
append, a nonzero-word count, a table entry split and a delay loop).

The buffer record and the table pointer come from the image's gp slots, so the scenarios write their own
cursor and table bytes into RAM windows the model backs.
"""
import struct

from harness import Scenario
from scenarios_ip35 import ALL


def add(scn, same=False):
    scn.same_count = same
    ALL.append(scn)
    return scn


# ---- append_byte_to_buffer: the record's cursor lives at record + 0x5b28 (record = gp slot -30520)
CURSOR_SLOT = 0xC000_0000_1FD6_E1D0
BUF_CURSOR = 0xC000_0000_1FD6_F000
RAM_BUF = [(0xC000_0000_1FD6_0000, 0xC000_0000_1FD7_0000)]

for i, (byte, start) in enumerate([(0x00, 0), (0x41, 1), (0xFF, 2), (0x1234, 3)]):
    add(Scenario(name="leaf10.append_byte_to_buffer.%d" % i, function=0x3C93C, args=(byte,), ret_bits=0,
                 ram=RAM_BUF, init=[(CURSOR_SLOT, struct.pack(">Q", BUF_CURSOR + start))],
                 out=[(CURSOR_SLOT, 8), (BUF_CURSOR, 8)],
                 note="one byte stored at the cursor, which moves on by one; only the low byte of the argument is stored"))

# ---- nonzero_words_outnumber_zero: count words at a pointer in RAM
WORDS_BASE = 0xFFFFFFFF_80200000
RAM_WORDS = [(WORDS_BASE, WORDS_BASE + 0x1000)]
CASES = [
    (0, [], "no words"),
    (-1, [5], "a negative count: no words"),
    (3, [0, 0, 7], "two zero words, one nonzero: zero wins"),
    (4, [9, 0, 2, 0], "two nonzero, two zero: a tie is 0"),
    (3, [1, 2, 3], "all nonzero"),
    (5, [0, 0, 0, 1, 0], "one nonzero against four zeros"),
]
for i, (count, words, what) in enumerate(CASES):
    init = [(WORDS_BASE + 4 * k, struct.pack(">I", w)) for k, w in enumerate(words)]
    add(Scenario(name="leaf10.nonzero_words_outnumber_zero.%d" % i, function=0x53314,
                 args=(count & (2**64 - 1), WORDS_BASE), ram=RAM_WORDS, init=init, note=what))

# ---- split_table_entry: the table pointer is gp slot -32000 (0x9000000035000000); index << 33 wraps to zero
# for indices whose low 31 bits are zero, so every case reads the table's first halfword
TABLE = 0x9000000035000000
RAM_TABLE = [(TABLE, TABLE + 0x1000)]
OUT_LO = TABLE + 0x100
OUT_HI = TABLE + 0x104
for i, (index, entry) in enumerate([(0, 0xFFFF), (0x80000000, 0x0FC0), (0xFFFFFFFF80000000, 0x0040),
                                    (0x180000000, 0x8000), (0, 0x0000)]):
    add(Scenario(name="leaf10.split_table_entry.%d" % i, function=0x57834, args=(index, OUT_HI, OUT_LO),
                 ret_bits=64, ram=RAM_TABLE,
                 init=[(TABLE, struct.pack(">H", entry)), (OUT_LO, b"\0" * 8)],
                 out=[(OUT_LO, 8)],
                 note="the entry's bits 0 to 5 go to the second output and bits 6 to 15 to the first; returns 0"))

# ---- spin_down_count: SGI's two instructions a pass, so the instruction count must match
for i, n in enumerate([0, 1, 3, 100]):
    add(Scenario(name="leaf10.spin_down_count.%d" % i, function=0x6B84C, args=(n,), ret_bits=0,
                 note="the loop runs the count's worth of passes; SGI's instructions in assembly"), same=True)

