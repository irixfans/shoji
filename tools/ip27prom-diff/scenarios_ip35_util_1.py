"""Package util-1 of the IP35 PROM rebuild: the utility routines in ip35/prom/src/util.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
The timer and the context restore are stubs; the byte copy (0x64be8) runs as SGI's code on both sides.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


R = random.Random(0x7711)
LIST = BUF + 0x1000
Q = BUF + 0x2000
OUT = BUF + 0x3000
BLK = BUF + 0x4000
STREAM = BUF + 0x5000
BITMAP = BUF + 0x6000

# ---- 0x1ec20: the sleeper with the earliest wake time resumes, the rest of the list closes up
TIMER, DELAY, COPY, RESTORE = 0x6B73C, 0x6B79C, 0x64BE8, 0x6B8F4


def sleepers(wakes):
    body = b"".join(dword(w) + bytes((k * 13 + j * 7 + 1) & 0xFF for j in range(104)) for k, w in enumerate(wakes))
    return word(len(wakes)) + b"\0\0\0\0" + body


for i, (wakes, now) in enumerate([
        ([50], 10), ([50], 50), ([50], 99), ([100, 40], 0), ([40, 100], 0), ([100, 40, 70], 55), ([7, 7, 7], 7),
        ([9, 3, 3, 8], 1), ([M64, 5, M64 - 1], 2), ([1 << 63, 1 << 62], 1 << 63), ([5, 6, 4, 9, 8, 4, 7, 3, 3], 100),
        ([20, 10], M64), ([0, 0], 0)]):
    add(Scenario(name="util.resume_earliest_sleeper.%d" % i, function=0x1EC20, args=(LIST,), ram=RAM, ret_bits=0,
                 init=[(LIST, sleepers(wakes) + b"\xEE" * 224)], out=[(LIST, 8 + 112 * len(wakes) + 112)], real=(COPY,),
                 stubs={TIMER: Stub(ret=now, args=0), DELAY: Stub(ret=0, args=1),
                        RESTORE: Stub(ret=0, args=2, view=lambda m, a: (m.model.read(a[0], 104), a[1]))},
                 note="the first entry with the smallest wake time: wait for the difference when it is ahead, copy its context, close the gap, resume with 1"))

# ---- 0x20e6c: a nibble replaced
for i, (w, n, v) in enumerate([(0, 0, 0xF), (M64, 0, 0), (M64, 15, 5), (0x123456789ABCDEF0, 3, 0xA), (0x123456789ABCDEF0, 16, 0x7),
                               (M64, 7, 0xFF), (0, 4, 0x1F0), (0xAAAA, 0xFFFFFFFF, 3), (M64, 0x100000005, 0), (5, 2, M64),
                               (R.getrandbits(64), R.getrandbits(4), R.getrandbits(4)), (R.getrandbits(64), R.getrandbits(8), R.getrandbits(64))]):
    add(Scenario(name="util.set_nibble.%d" % i, function=0x20E6C, args=(w, n, v),
                 note="the nibble n taken modulo 16 cleared and v shifted into its place, v not masked"))

# ---- 0x21914: a wrapping step
for i, v in enumerate((0, 1, 263, 264, 265, 266, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 1000)):
    add(Scenario(name="util.step_counter_wrap.%d" % i, function=0x21914, args=(BLK,), ram=RAM, ret_bits=0,
                 init=[(BLK, word(v))], out=[(BLK, 4)], note="one more, but 0 once the word has reached 265 (signed)"))

# ---- 0x23470, 0x234fc, 0x23550: the queue
QINIT = b"".join(word(0x1000 + k) for k in range(64))
for i, (tail, head, v) in enumerate([(0, 0, 0x55), (5, 2, 0xFFFFFFFF), (63, 0, 0x80000000), (64, 3, 7), (62, 62, 1), (0x7FFF, 0, 9),
                                     (0x8000, 0, 9), (0xFFFF, 0, 9), (0xFFC1, 5, 0x1234), (1, 63, 0)]):
    add(Scenario(name="util.queue_push.%d" % i, function=0x23470, args=(Q, v), ram=RAM, ret_bits=0,
                 init=[(Q, half(tail) + half(head) + QINIT + b"\xCC" * 512)], out=[(Q, 4 + 256 + 512)],
                 note="the word stored at the tail index, the tail index stepped and reduced modulo 64 (sign kept)"))
for i, (tail, head) in enumerate([(0, 0), (3, 4), (0, 63), (5, 64), (5, 62), (0, 0x7FFF), (0, 0x8000), (0, 0xFFFF), (2, 0xFFC1), (9, 1)]):
    add(Scenario(name="util.queue_pop.%d" % i, function=0x234FC, args=(Q,), ram=RAM,
                 init=[(Q, half(tail) + half(head) + QINIT + b"\xDD" * 512)], out=[(Q, 4 + 256 + 512)],
                 note="the word at the head index (sign-extended) returned, the head index stepped and reduced modulo 64"))
add(Scenario(name="util.queue_pop.negative", function=0x234FC, args=(Q,), ram=RAM,
             init=[(Q, half(0) + half(1) + word(0) + word(0xFFFFFFFE) + QINIT)], out=[(Q, 4 + 256)],
             note="a negative word comes back sign-extended"))
for i, junk in enumerate((0xEE, 0x00, 0xFF)):
    add(Scenario(name="util.queue_clear.%d" % i, function=0x23550, args=(Q,), ram=RAM, ret_bits=0,
                 init=[(Q, bytes([junk]) * 600)], out=[(Q, 300)],
                 note="both indexes 0 and the 64 words from +4 through +256 set to -1, the bytes beyond untouched"))

# ---- 0x234ac: a bit of a bitmap
BM = b"".join(dword(R.getrandbits(64)) for _ in range(8)) + dword(M64) + dword(0)
BM = dword(0x8000000000000001) + BM[8:]
for i, n in enumerate([0, 1, 63, 64, 65, 127, 128, 200, 511, 512, 576, 640, M64, 0x7FFFFFFF, M64 - 1, M64 - 63, M64 - 64,
                       0xFFFFFFFF80000000, 0xFFFFFFFF80000001, 0x7FFFFFC0]):
    add(Scenario(name="util.bit_is_clear.%d" % i, function=0x234AC, args=(n, BITMAP + 8 * 12), ram=RAM,
                 init=[(BITMAP, b"\x55" * 96 + BM + b"\xAA" * 96)],
                 note="1 when bit n (word n/64 of the map, rounded toward zero) is clear; 0 for n of -1; a negative n reads below the map; only sign-extended 32-bit values, the others are unpredictable on a 64-bit processor"))

# ---- 0x26dc4: the ring of 24-byte entries
RING = bytes((k * 29 + 5) & 0xFF for k in range(8 + 128 * 24 + 24))
for i, idx in enumerate((0, 1, 5, 126, 127, 128, 129, 255)):
    add(Scenario(name="util.ring_take.%d" % i, function=0x26DC4, args=(Q, OUT), ram=RAM, ret_bits=0,
                 init=[(Q, RING[:1] + bytes([idx]) + RING[2:] + b"\x77" * 24), (OUT, b"\x99" * 40)], out=[(Q, 8 + 256 * 24), (OUT, 40)],
                 note="the entry the byte at +1 names copied (word, then two doublewords) and the byte stepped modulo 128"))

# ---- 0x27484: the first zero nibble above nibble 0
for i, w in enumerate((0x0, 0x10, 0x1, 0xF, 0xFF, 0xF0F, 0xF0F1, 0x0000_0000_0000_FFF1, 0xFFFF_FFFF_0FFF_FFF1, 0x0FFF_FFFF_FFFF_FFF1,
                       0xFFFF_FFFF_FFFF_FFF0, 0x1234_5678_9ABC_DE01, 0x1111_1111_1111_1101, 0xF0F0_F0F0_F0F0_F0F1, 0x0F0F_0F0F_0F0F_0F01)):
    add(Scenario(name="util.first_zero_nibble.%d" % i, function=0x27484, args=(w,), budget=2000,
                 note="0 when nibble 0 is zero, else the index of the first zero nibble from 1 up (SGI's loop never ends when there is none)"))

# ---- 0x2cf80: report the ECC errors of the local node
for i, node in enumerate((0, 1, 0x7F, M64, 1 << 40)):
    add(Scenario(name="util.report_local_ecc_errors.%d" % i, function=0x2CF80, ret_bits=0,
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x313DC: Stub(ret=0, args=2)},
                 note="the local node number handed to the report with flags 0"))

# ---- 0x3c954: the next byte of a stream of doublewords
STATE = BUF + 0x7000


def state_init(left, word_, nxt):
    return [(GP - 30520, dword(STATE)), (STATE + 23328, word(left)), (STATE + 23320, dword(word_)), (STATE + 23312, dword(nxt))]


for i, (left, w) in enumerate([(0, 0), (1, 0x1122334455667788), (7, 0x8899AABBCCDDEEFF), (8, M64), (3, 0x0102030405060708), (0xFFFFFFFF, 5),
                               (0x80000000, 0x77)]):
    add(Scenario(name="util.next_stream_byte.%d" % i, function=0x3C954, ram=RAM, regs={"gp": GP},
                 init=state_init(left, w, STREAM) + [(STREAM, dword(0xA1B2C3D4E5F60718))], out=[(STATE + 23312, 24)],
                 note="with bytes left: the top byte of the held word, which shifts up; none left: the next doubleword is fetched first and eight are counted"))
