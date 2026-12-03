"""Seeded scenarios for 0x43e80, 0x43fbc, 0x44bbc, 0x4669c, 0x46b04 and 0x55918.

The crossbow routines run against scripted callees so each branch is taken once: the master link test, the port walk, the part
numbers, the bit 0 skip and the already-numbered bridge. The string check runs SGI's length and search routines as they are."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import in_frame
from scenarios_nw05 import seq

NEG1 = M64
XBOW = 0x9200_0003_0000_0000
MACHINE = 0x9000_0000_1000_0090


def part(p):
    return p << 12


def win(port, nasid=3):
    return 0x9200_0000_0000_0000 + (nasid << 32) + (port << 24)


# ---- 0x43e80: reset the bridges behind the crossbow ----
def resets(tag, master, nibble, found, bit0, ids, numbered, note):
    fuzz("ip27unk3r7.fn_43e80.reset_xbow_bridges." + tag, 0x43E80, 1, lambda r: (XBOW, 0x77),
         {0x43E00: ("callrng", 1, lambda r: seq([master])), 0x44C94: ("callrng", 1, lambda r: seq([nibble])),
          0x437F8: ("callrng", 2, lambda r: seq(found)), 0x437E0: ("callrng", 2, lambda r: seq(bit0)),
          0x45334: ("callrng", 2, lambda r: seq(ids)), 0x4421C: (2, "z")},
         dev=lambda r, a: {win(p) + 36: v for p, v in numbered.items()}, ret_bits=0, note=note)


resets("not_master", 9, 2, [8, NEG1], [0], [0], {}, "the node is not on the master link: nothing is walked")
resets("no_ports", 9, 9, [NEG1], [0], [0], {}, "the master link matches but no port is usable")
resets("every_part", 5, 5, [8, 9, 10, 11, 12, 13, NEG1], [0, 0, 0, 0, 0, 0],
       [part(0xC002), part(0xD002), part(0xD102), part(0xD112), part(0x1234), NEG1], {8: 0x1, 9: 0x2, 10: 0x3, 11: 0x4},
       "each bridge part is reset; another part and an unreadable id are not")
resets("numbered", 5, 5, [8, 9, 10, NEG1], [0, 0, 0], [part(0xC002), part(0xD002), part(0xD102)], {8: 0x8, 9: 0x19, 10: 0x3},
       "a bridge whose widget control word's low nibble is its own port is skipped; the high bits do not count")
resets("bit0", 5, 5, [8, 9, 15, NEG1], [1, 0, 1], [part(0xD112)], {},
       "a port with flag bit 0 set is not read")


# ---- 0x43fbc: the crossbow's set-up ----
LINK = {0x43E00: None}


def setup(tag, master, nibble, asks, found, bit0, ids, machine, note, module=0x10005):
    fuzz("ip27unk3r7.fn_43fbc.init_xbow." + tag, 0x43FBC, 1, lambda r: (XBOW, 0x77),
         {0x43E00: ("callrng", 1, lambda r: seq([master])), 0x44C94: ("callrng", 1, lambda r: seq([nibble])),
          0x43878: (2, "z") if not asks else ("callrng", 2, lambda r: seq([1])), 0x58B60: (5, "z"), 0x55590: ("callrng", 1, lambda r: seq([module])),
          0x5485C: (1, "n"), 0x54924: (2, "z"), 0x57844: "printf", 0x569CC: "printf", 0x437F8: ("callrng", 2, lambda r: seq(found)),
          0x437E0: ("callrng", 2, lambda r: seq(bit0)), 0x45334: ("callrng", 2, lambda r: seq(ids)), 0x43758: (2, "z"), 0x435BC: (3, "z")},
         dev=lambda r, a: {MACHINE: machine}, ret_bits=0, note=note)


setup("not_master", 9, 2, 0, [8], [0], [0], 0, "the node is not on the master link: a debug line and nothing else")
setup("quiet_no_ports", 9, 9, 0, [NEG1], [0], [0], 0, "0x43878 says nothing; the registers are written and no port is found")
setup("asks_last_module", 9, 9, 1, [NEG1], [0], [0], 0, "the module report reads the last-module variable on a machine whose word is zero")
setup("asks_origin200", 9, 9, 1, [NEG1], [0], [0], 1, "the module report reads the Origin 200 variable; the module number's high bits are dropped", module=0x7FFF8003)
setup("ports", 9, 9, 0, [8, 9, 10, 11, 12, 13, 14, NEG1], [0, 1, 0, 0, 0, 0, 0],
      [part(0xC002), NEG1, part(0xD002), part(0xD102), part(0xD112), part(0x1234), part(0xD100)], 0,
      "a bridge part is set up then noted; a port flagged by bit 0 is noted with 0xc101; an unreadable id is skipped; other parts are only noted")


# ---- 0x44bbc: is a crossbow port usable ----
def usable(tag, port, up, bit5, ident, note):
    rec = XBOW + (port & 7) * 64
    fuzz("ip27unk3r7.fn_44bbc.xbow_port_usable." + tag, 0x44BBC, 1, lambda r: (XBOW, port), {0x57844: "printf"},
         dev=lambda r, a: {XBOW + 4: part(ident), rec + 276: 0x8000_0000 if up else 0x7FFF_FFFF, rec + 316: 0x20 if bit5 else 0xFFFF_FFDF},
         ret_bits=64, noise=False, note=note)


usable("up_bit5", 9, 1, 1, 0xC002, "link up and bit 5 set: usable")
usable("port15_xbow", 15, 1, 0, 0xD100, "port 15 of a part 0xd100 is usable without bit 5")
usable("port14_xbow", 14, 1, 0, 0xD100, "another port of that part is not")
usable("down_bit5", 10, 0, 1, 0xC002, "link down with bit 5 set: a warning, not usable")
usable("down_clear", 11, 0, 0, 0xC002, "link down and bit 5 clear: nothing printed")
usable("up_clear", 12, 1, 0, 0xD102, "link up and bit 5 clear: not usable, no warning")
usable("alias_port", 8 + 16, 1, 1, 0xC002, "the port is masked to its low three bits for the record, not for the port 15 test")


# ---- 0x4669c: the same letters, with SGI's length and search routines run as they are ----
A = FZ + 0x100
B = FZ + 0x200


def letters(tag, a, b, note):
    fuzz("ip27unk3r7.fn_4669c.letters_differ." + tag, 0x4669C, 1, lambda r: (A, B), {}, init=lambda r, x: [(A, a + b"\0"), (B, b + b"\0")],
         real=(0x54E20, 0x5566C), ret_bits=64, noise=False, note=note)


letters("same", b"0123", b"3210", "same length, every letter found")
letters("shorter", b"012", b"0123", "lengths differ")
letters("missing", b"0125", b"3210", "a letter of the first is not in the second")
letters("empty", b"", b"", "two empty strings")
letters("repeat", b"7777", b"7123", "repeated letters count by position")


# ---- 0x46b04: clear the node's crossbow port word ----
def clear(tag, nasid, nibble, ident, note):
    fuzz("ip27unk3r7.fn_46b04.clear_local_port_flags." + tag, 0x46B04, 1, lambda r: (nasid,),
         {0x44C94: ("callrng", 1, lambda r: seq([nibble])), 0x3D124: (2, "z")},
         dev=lambda r, a: {0x9200_0000_0000_0004 + (nasid << 32): part(ident)}, ret_bits=0, note=note)


clear("zero", 2, 9, 0, "a part number of 0 clears the port")
clear("xbow", 3, 12, 0xD000, "part 0xd000 clears the port")
clear("xbow_d100", 1, 15, 0xD100, "part 0xd100 clears the port")
clear("other", 2, 9, 0xC002, "any other part leaves it")


# ---- 0x55918: record a status code ----
CPU, TABLE, WORD, FLAGS = FZ + 0x100, FZ + 0x200, FZ + 0x180, FZ + 0x188
GP_OFF = 0xE5028
SLOTS = {-30912: CPU, -30576: TABLE, -30616: WORD, -30608: FLAGS}


def status(tag, cpu, code, flags, note):
    fuzz("ip27unk3r7.fn_55918.record_status_code." + tag, 0x55918, 1, lambda r: (code,), {0x5AB14: (1, "z")},
         init=lambda r, a: [(CPU, struct.pack(">Q", cpu)), (FLAGS, struct.pack(">Q", flags)), (WORD, rand_bytes(r, 8)), (TABLE, rand_bytes(r, 0x200))],
         patch=lambda r, a: [(GP_OFF + off, struct.pack(">Q", v)) for off, v in SLOTS.items()], ret_bits=0, out=[(FZ + 0x100, 0x300)], noise=False, note=note)


status("cpu0", 0, 152, 0, "processor 0: its slot and the other's get the code")
status("cpu1", 1, 155, 0x0123, "processor 1: the other slot is 0 and the table words at +0x50 and +0x58 are cleared")
status("flags_kept", 0, 0xDEAD_BEEF_0123, 0x8000_0000_0000_0001, "the flag word keeps its bits and gains the two high ones")
status("cpu_other", 1, 0, 0xC000_0000_0000, "a zero code with the two bits already set")
