"""Package ip35-flash-h1 of the IP35 PROM rebuild: the flash write, blank check and sector erase routines (ip35/prom/src/flash.rs)
and the log listing and halfword field routines (ip35/prom/src/environment.rs).

Callees are stubs. The rebuilt routines retire a different number of instructions than SGI's, so these scenarios do not require
the same count; neither group runs before a timed wait.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, PTR, RAM, dword, word

FLASH = 0xC000_0000_1FC0_0000
LOW = FLASH + 0x76FA8
MID = FLASH + 0x6EFA8


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


OBJ = BUF + 0x1000
DATA = BUF + 0x4000
SRC = BUF + 0x8000
R = random.Random(0x12B10)
NOISE = bytes(R.getrandbits(8) for _ in range(0x800))

# ---- 0x12b10: program bytes through the write buffer
for i, (words, addr, ln, waits) in enumerate((
        (4, 0x100, 8, [0]),                 # one buffer filled to its last slot
        (4, 0x101, 7, [0, 0]),              # an odd start, joined with the byte before
        (4, 0x104, 3, [0]),                 # an odd tail, joined with the byte after
        (40, 0x20, 70, [0, 0, 0]),          # more than 32 halfwords in the word at +88: capped at 32
        (2, 0x103, 1, [0]),                 # one byte at an odd address
        (4, 0x100, 20, [-3]),               # the first wait fails
        (4, 0x100, 20, [0, -9]),            # the second wait fails
        (4, 0x100, 0, [0]),                 # nothing to write
        (32, 0x3F, 5, [0, 0]),              # the last slot of a full buffer at an odd address
)):
    add(Scenario(name="flash.program_bytes.%d" % i, function=0x12B10, args=(OBJ, addr, SRC, ln), ram=RAM, budget=20000,
                 init=[(OBJ, dword(DATA)), (OBJ + 88, word(words)), (DATA, NOISE), (SRC, NOISE[::-1][:0x100])],
                 stubs={0x132B8: Stub(ret=0, args=3), 0x128F4: Stub(ret=0, args=3), 0x12F1C: Stub(ret=[w & M64 for w in waits], args=3)},
                 note="the unlock pair, the 0x25 and count words, the halfwords, 0x29 and the wait, once per buffer; an odd end takes the byte beside it from the chip"))

# ---- 0x12e8c: blank check
CB = 0x300000
for i, (cb, cbret, off, ln, dirty) in enumerate((
        (0, 0, 0x100, 0x40, None),          # no callback, blank
        (0, 0, 0x100, 0x40, 0x120),         # a doubleword that is not all ones
        (1, 5, 0x100, 0x40, None),          # the callback answers nonzero
        (1, 0, 0x100, 0x40, None),          # the callback answers zero, blank
        (1, 0, 0x100, 0x44, 0x13C),         # a length that is not a multiple of eight
        (0, 0, 0x100, 0, 0x100),            # nothing to check
        (0, 0, 0x100, 12, 0x108),
        (0, 0, 0x80, 0xFFFFFFF0, None),     # the end wraps below the start in 32 bits: nothing is checked
        (0, 0, 0xFFFFFFF8, 0x10, None),     # a start whose 32-bit sum is zero
)):
    init = [(OBJ, dword(DATA)), (OBJ + 16, dword(PTR if cb else 0)), (DATA, b"\xFF" * 0x400)]
    if dirty is not None:
        init.append((DATA + dirty, b"\xFF\xFF\xFF\x7F\xFF\xFF\xFF\xFF"))
    add(Scenario(name="flash.check_blank.%d" % i, function=0x12E8C, args=(OBJ, off, ln), ram=RAM, init=init, budget=5000,
                 stubs={CB: Stub(ret=cbret, args=3)},
                 note="the callback first (nonzero is -5), then doublewords from the start until one is not all ones (-4)"))

# ---- 0x13034: erase a sector, one block at a time
def layout(*entries):
    out = [(OBJ + 92, word(len(entries))), (OBJ, dword(DATA)), (OBJ + 144, dword(PTR))]
    for k, (start, length, step) in enumerate(entries):
        out.append((OBJ + 96 + 12 * k, word(start) + word(length) + word(step)))
    return out


def erase_stubs(waits, blanks):
    return {0x12FC8: Stub(ret=0, args=1), 0x132B8: Stub(ret=0, args=3),
            0x12F1C: Stub(ret=[w & M64 for w in waits], args=3), 0x12E8C: Stub(ret=[b & M64 for b in blanks], args=3),
            0x300000: Stub(ret=0, args=1, view=lambda m, a: (a[0],))}


for i, (sector, entries, waits, blanks) in enumerate((
        (1, [(0, 0x40000, 0x10000)], [0], [0]),                                  # one block is the whole sector
        (2, [(0, 0x40000, 0x4000)], [0] * 4, [0] * 4),                           # four blocks
        (5, [(0, 0x40000, 0x10000), (0x40000, 0x80000, 0x8000)], [0] * 2, [0] * 2),  # the second layout entry
        (9, [(0, 0x40000, 0x10000), (0x40000, 0x80000, 0x10000)], [0], [0]),     # the last entry
        (0x20, [(0, 0x40000, 0x10000), (0x40000, 0x80000, 0x10000)], [0], [0]),  # covered by none: the printer and -7
        (3, [(0, 0x40000, 0x4000)], [0, 0, -4], [0, 0]),                         # the wait fails on the third block
        (3, [(0, 0x40000, 0x4000)], [0] * 3, [0, -4]),                           # the blank check fails on the second
        (0x8000, [(-0x80000000, 0x100000, 0x10000)], [0], [0]),                  # an address with the top bit set
        (0, [(0x10000, 0x40000, 0x10000)], [0], [0]),                            # below the only entry
        (4, [(0, 0x80000, 0x20000)], [0] * 3, [0] * 3),                          # blocks larger than the sector tail run past it
)):
    add(Scenario(name="flash.erase_sector.%d" % i, function=0x13034, args=(OBJ, sector), ram=RAM, init=layout(*entries), budget=20000,
                 stubs=erase_stubs(waits, blanks),
                 note="per block: the erase command, 0x30 at half the address, the wait for 0xff and the blank check; first failure returned, -7 and the printer when no entry covers it"))

# ---- 0x1ad48: 0x65f14 on the signed halfword at the address
for i, v in enumerate((0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x1234)):
    add(Scenario(name="env.read_halfword_numeric_field.%d" % i, function=0x1AD48, args=(DATA, DATA + 0x40, 7 + i), ram=RAM,
                 init=[(DATA, v.to_bytes(2, "big") + b"\xA5\xA5")], budget=500,
                 stubs={0x65F14: Stub(ret=[0x55 + i, M64][i % 2], args=3, view=lambda m, a: (a[0], a[1] - DATA, a[2]))},
                 note="the halfword sign-extended to 0x65f14 with the other two arguments passed on, its result returned"))

# ---- 0x13878: list the log
NAME_EQ = FLASH + 0x76FA8 + 13184


def reader(script):
    """0x18558: each call gives a result, the name text (the one the routine compares to or not) and the kind nibble."""
    def f(m, a):
        i = m.state.get("rd", 0)
        m.state["rd"] = i + 1
        r, same, kind = script[min(i, len(script) - 1)]
        text = bytes(m.model.read(NAME_EQ, 14)) if same else b"entry-name-xyz"[:14]
        m.model.write(a[1], text + b"\0\0")
        m.model.write(a[2], b"value-%d\0" % i)
        m.model.write(a[0] + 184, word(kind << 24))
        return r & M64
    return f


def listing_view(m, a):
    if a[0] == LOW + 13192:
        return (a[0], a[1], bytes(m.model.read(a[2], 16)).hex(), bytes(m.model.read(a[3], 12)).hex())
    if a[0] == MID + 17832:
        return (a[0], bytes(m.model.read(a[1], 12)).hex())
    return (a[0], a[1])


def seq(vals):
    return [v & M64 for v in vals]


for i, (flags, pops, node, open_ret, first, rd, pages, steps) in enumerate((
        (0, [], 3, 0, 0, [(0, 0, 1)], [1], [-5]),                                    # no limits: first entry, an error -5 ends it silently
        (1, [2], 3, 0, 0, [(0, 0, 1), (0, 0, 2), (0, 0, 3)], [1, 1], [0, 0]),        # count 2: two entries
        (3, [5, 2], 4, 0, 0, [(0, 0, 9), (0, 0, 10)], [1, 1], [0, 0, 0, 0, 0, 0, 0]),   # skip 2 from the end, count 5
        (7, [1, 0, 6], 0xFFFF8005, 0, 0, [(0, 1, 5)], [1], [0]),                    # node popped, sign-extended; the compared name prints alone
        (0, [], 3, -3, 0, [], [], []),                                              # the open fails: its result returned
        (0, [], 3, 0, -7, [], [], []),                                              # the first step fails: printed
        (0, [], 3, 0, -11, [], [], []),                                             # -11 is quiet too
        (1, [3], 3, 0, 0, [(0, 0, 2), (-9, 0, 2)], [1], [0]),                       # a read fails: printed
        (1, [3], 3, 0, 0, [(0, 0, 2), (0, 0, 7)], [1, 0], [0, 0]),                  # the pager says stop on the second line
        (1, [0], 3, 0, 0, [(0, 0, 2)], [1], [0]),                                   # a count of zero: nothing read
        (3, [2, 0], 3, 0, 0, [(0, 0, 4)], [1], [0]),                                # skip zero: the end marker only
)):
    stubs = {
        0x3D28C: Stub(ret=seq(pops) or [0], args=1, view=lambda m, a: ()),
        0x6B5D0: Stub(ret=0x77, args=0),
        0x3336C: Stub(ret=open_ret & M64, args=3, view=lambda m, a: (a[1], a[2])),
        0x186D8: Stub(ret=first & M64, args=2, view=lambda m, a: (a[1],)),
        0x142D8: Stub(ret=first & M64, args=1, view=lambda m, a: ()),
        0x13738: Stub(ret=seq(steps) or [0], args=2, view=lambda m, a: (a[1],)),
        0x18558: Stub(ret=reader(rd) if rd else -9 & M64, args=3, view=lambda m, a: ()),
        0x41FB8: Stub(ret=0, args=3, view=lambda m, a: (a[2],)),
        0x3D304: Stub(ret=seq(pages) or [1], args=2, view=lambda m, a: (a[1],)),
        0x13AC0: Stub(ret=seq(steps) or [0], args=2, view=lambda m, a: (a[1],)),
        0x33190: Stub(ret=LOW + 0x123, args=1),
        0x680CC: Stub(ret=0x42, args=4, view=listing_view),
    }
    add(Scenario(name="env.list_log.%d" % i, function=0x13878, args=(OBJ, flags), ram=RAM, budget=20000, stubs=stubs,
                 note="the count, skip and node from 0x3d28c per flag bit; the entries printed through the pager; -5 and -11 quiet, other errors printed"))
