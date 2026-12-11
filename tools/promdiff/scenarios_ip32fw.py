"""Scenarios for the O2 firmware rebuild (`run.py --machine ip32fw`): its routines against SGI's 4.18 firmware segment.

Inputs are synthetic. The segment runs from RAM at 0x81000000, and the rebuild keeps SGI's chunk addresses but not its function
layout, so each scenario runs SGI's routine and the rebuild's item the address map names for it (o2image.py). Buffers live outside
the image, at BUF, since the rebuild's data is not where SGI's is.
"""
import struct

from harness import Scenario

ALL = []

BUF = 0xFFFFFFFF80200000
RAM = [(BUF, BUF + 0x10000)]


def add(scn):
    ALL.append(scn)
    return scn


def pattern(n, salt=0):
    return bytes((i * 7 + 3 + salt) & 0xFF for i in range(n))


# ---- memmove(src, dst, n): the copy in either direction, aligned or not, in words or bytes

for nm, s, d, n in (("none", 0, 0x200, 0), ("same-place", 0x100, 0x100, 64), ("aligned", 0, 0x200, 100), ("short", 0, 0x200, 15),
                    ("sixteen", 0, 0x200, 16), ("both-misaligned-alike", 1, 0x201, 100), ("misaligned-differently", 1, 0x202, 100),
                    ("forward-overlap", 0, 0x20, 100), ("backward-overlap", 0x20, 0, 100), ("forward-overlap-misaligned", 1, 0x23, 100),
                    ("backward-overlap-misaligned", 0x23, 1, 100), ("long", 0, 0x800, 1024), ("one-byte", 3, 0x203, 1)):
    add(Scenario(name="memmove." + nm, function=0x40AE0, args=(BUF + s, BUF + d, n), ram=RAM, init=[(BUF, pattern(0x1000))], out=[(BUF, 0x1000)],
                 ret_bits=0, note="a copy that takes the word loop, the byte loop or the backward copy by overlap and alignment"))

# ---- memset_zero(dst, n)

for nm, d, n in (("none", 0x100, 0), ("one", 0x101, 1), ("eleven", 0x100, 11), ("twelve", 0x100, 12), ("misaligned-thirteen", 0x101, 13),
                 ("a-block", 0x100, 32), ("a-block-and-tail", 0x103, 71), ("long", 0x102, 300)):
    add(Scenario(name="memset_zero." + nm, function=0x40D28, args=(BUF + d, n), ram=RAM, init=[(BUF, b"\xAA" * 0x1000)], out=[(BUF, 0x1000)],
                 ret_bits=0, note="the word and byte loops over each alignment and length"))

# ---- the case-insensitive comparisons and the upper-casing they use

TO_UPPER = 0x45FE0
for nm, c in (("lower", ord("q")), ("upper", ord("Q")), ("digit", ord("7")), ("nul", 0), ("a", ord("a")), ("z", ord("z")), ("brace", ord("{")),
              ("at", ord("@")), ("high", 0xE9), ("max", 0xFF), ("del", 0x7F)):
    add(Scenario(name="to_upper_via_table." + nm, function=TO_UPPER, args=(c,), ret_bits=32, note="a letter becomes upper case, anything else is returned as it is"))

STRINGS = BUF + 0x400
PAIRS = (("equal", b"Hello", b"Hello"), ("equal-ignoring-case", b"HeLLo World", b"hEllO wORLD"), ("empty", b"", b""), ("first-empty", b"", b"a"),
         ("second-empty", b"a", b""), ("prefix", b"abc", b"abcd"), ("longer", b"abcd", b"abc"), ("less", b"abc", b"abd"), ("greater", b"Abe", b"abd"),
         ("high-bytes", b"\xe9a", b"\xc9A"), ("high-bit-order", b"\x80", b"a"), ("differs-in-case-only-at-a-symbol", b"a[", b"a{"))
for nm, a, b in PAIRS:
    init = [(STRINGS, a + b"\0"), (STRINGS + 0x100, b + b"\0")]
    add(Scenario(name="strcasecmp." + nm, function=0x46014, args=(STRINGS, STRINGS + 0x100), ram=RAM, init=init, ret_bits=32, real=(TO_UPPER,),
                 note="the signed difference of the first pair that differs once upper-cased"))
    for n in (0, 2, 5, 40):
        add(Scenario(name="strncasecmp.%s.%d" % (nm, n), function=0x460C0, args=(STRINGS, STRINGS + 0x100, n), ram=RAM, init=init, ret_bits=32,
                     real=(TO_UPPER,), note="the same, over at most n bytes"))



# ---- setjmp and longjmp: the 13-word buffer and the return through it

JMP = BUF + 0x2000
add(Scenario(name="setjmp.saves-the-registers", function=0x464C0, args=(JMP,), ram=RAM, out=[(JMP, 52)], ret_bits=32,
             regs={25: 0xFFFFFFFF80123450, 30: 0xFFFFFFFF80654320}, note="return address, sp, fp, s0 to s7, fp again and t9, in word order"))

STACK_WORD = 0x80EFC000                   # a sp inside the run's stack
LONGJMP_BUF = struct.pack(">13I", 0x8105FFF0, STACK_WORD, 0x80ABCDE0, *(0x80000100 + i for i in range(8)), 0x80ABCDE0, 0x80123450)
for nm, val in (("a-value", 5), ("zero-gives-one", 0), ("negative", 0xFFFFFFFF)):
    add(Scenario(name="longjmp." + nm, function=0x464FC, args=(JMP, val), ram=RAM, init=[(JMP, LONGJMP_BUF)], ret_bits=32,
                 note="the saved registers come back and the saved return address is taken with the value, or 1 for 0"))

# ---- add_64(a, b, out): the sum of two big-endian word pairs. SGI's returns whether the signed sum overflowed; the rebuild's compiled code
# leaves no result, since all four of its callers ignore it, so only the stores are compared.

PAIRS64 = BUF + 0x2100
for nm, a, b in (("small", (0, 1), (0, 2)), ("carry", (0, 0xFFFFFFFF), (0, 1)), ("carry-into-the-sign", (0x7FFFFFFF, 0xFFFFFFFF), (0, 1)),
                 ("positive-overflow", (0x7FFFFFFF, 0), (0x7FFFFFFF, 0)), ("negative-overflow", (0x80000000, 0), (0x80000000, 0)),
                 ("opposite-signs", (0x80000000, 0), (0x7FFFFFFF, 0xFFFFFFFF)), ("both-negative", (0xFFFFFFFF, 0xFFFFFFFF), (0xFFFFFFFF, 0xFFFFFFFF)),
                 ("low-words-wrap-twice", (0, 0x80000000), (0, 0x80000000))):
    init = [(PAIRS64, struct.pack(">II", *a)), (PAIRS64 + 8, struct.pack(">II", *b)), (PAIRS64 + 0x10, b"\xEE" * 8)]
    add(Scenario(name="add_64." + nm, function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64 + 0x10), ram=RAM, init=init, out=[(PAIRS64, 0x18)], ret_bits=0,
                 note="the 64-bit sum and the overflow flag"))
add(Scenario(name="add_64.result-over-the-first", function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64), ram=RAM, out=[(PAIRS64, 0x10)], ret_bits=0,
             init=[(PAIRS64, struct.pack(">II", 1, 0xFFFFFFFF)), (PAIRS64 + 8, struct.pack(">II", 0, 1))]))
add(Scenario(name="add_64.result-over-the-second", function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64 + 8), ram=RAM, out=[(PAIRS64, 0x10)], ret_bits=0,
             init=[(PAIRS64, struct.pack(">II", 1, 0xFFFFFFFF)), (PAIRS64 + 8, struct.pack(">II", 0, 1))]))
