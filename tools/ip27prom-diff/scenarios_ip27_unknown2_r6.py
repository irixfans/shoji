"""Seeded scenarios for 0x37944, 0x37ef0, 0x38148, 0x39098, 0x39c8c and 0x3ac70.

Each case scripts the callees' answers so every branch of its function is taken once: the port walk's stops, the string splice
with SGI's own length and move routines, the code table hit and miss, the blink's three timing outcomes, the frequency pairs
and the board chain."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios import NODE_RAM, in_frame
from scenarios_nw05 import seq

NEG1 = M64


# ---- 0x37944: the ports of a node controller, looking for a bridge ----
ADDR = 0x9200_0003_0000_0000


def part(p, extra=0):
    return (p << 12) | extra


def ports(tag, a4, nibble, master, found, bit0, ids, note):
    fuzz("ip27unk2.fn_37944.probe_node_ports_for_console." + tag, 0x37944, 1, lambda r: (ADDR, FZ, FZ + 0x40, 0x1234, a4),
         {0x44C94: ("callrng", 1, lambda r: seq([nibble])), 0x43E00: ("callrng", 1, lambda r: seq([master])),
          0x37910: (1, "n"), 0x437F8: ("callrng", 2, lambda r: seq(found)), 0x437E0: ("callrng", 2, lambda r: seq(bit0)),
          0x45334: ("callrng", 2, lambda r: seq(ids)), 0x37A94: (6, "s")},
         ret_bits=0, note=note)


ports("not_master", 0, 2, 5, [8, -1 & M64], [0], [0], "a4 clear and the node's nibble is not the master link: nothing is probed")
ports("no_ports", 0, 5, 5, [-1 & M64], [0], [0], "the master matches but the first port search finds none")
ports("flag_set_walk", 1, 2, 9, [8, 9, 10, 11, 12, -1 & M64], [0, 0, 0, 0, 0],
      [part(0xC002, 0x1F), NEG1, part(0xD102, 3), part(0x1234), part(0xD002)],
      "a4 set skips the master test; every port id: a bridge, an invalid id, a node part, a part that is not probed, an Xbridge")
ports("bit0_skips", 0, 3, 3, [8, 15, -1 & M64], [1, 1], [0], "ports whose flag bit 0 is set are not read")
ports("high_bits", 0, 4, 4, [8, 9, -1 & M64], [0, 0], [0x1_0000_0000 | part(0xC002), 0x8000_0000 | part(0xD002)],
      "id words with bits above 31 set: only the word's own part number decides")

# ---- 0x37ef0: replacing bytes of a string, with SGI's length and move routines run as they are ----
STR = FZ + 0x100
INS = FZ + 0x400
REAL = (0x54E20, 0x549DC)


def splice(tag, text, at, skip, ins):
    fuzz("ip27unk2.fn_37ef0.splice_string." + tag, 0x37EF0, 1, lambda r: (STR, at, skip, INS), {},
         init=lambda r, a: [(STR, text + b"\0" * 64), (INS, ins + b"\0")], out=[(STR, 80)], real=REAL, noise=False,
         note="the tail moves with its NUL to make or close the gap, then the new text lands in it")


splice("longer", b"hello world", 5, 1, b", big")
splice("shorter", b"hello, big world", 5, 5, b"")
splice("insert", b"abcdef", 3, 0, b"XYZ")
splice("at_end", b"abc", 3, 0, b"def")
splice("replace_all", b"0123456789", 0, 10, b"ab")
splice("same_size", b"find me here", 5, 2, b"MY")

# ---- 0x38148: a code against the table of 24 ----
for k, code in enumerate((0x05, 0x14, 0xF1, 0xFD, 0x00, 0x15, 0x105, M64)):
    fuzz("ip27unk2.fn_38148.diagnostic_code_known.case%d" % k, 0x38148, 1, lambda r, c=code: (c,), {0x36DB4: (2, "z")},
         note="a code that is the first byte of an entry is known; others are formatted and refused; high bits never match")

# ---- 0x39098: one blink step ----
STATE = FZ + 0x200
DEADLINE = FZ + 0x208


def blink(tag, state, deadline, nows, note):
    fuzz("ip27unk2.fn_39098.blink_led_step." + tag, 0x39098, 1, lambda r: (STATE, DEADLINE),
         {0x5AD88: (1, "z"), 0x5AD4C: ("callrng", 0, lambda r: seq(nows)), 0x5AB14: (1, "z")},
         init=lambda r, a: [(STATE, struct.pack(">Q", state)), (DEADLINE, struct.pack(">Q", deadline))], out=[(STATE, 16)],
         ret_bits=0, note=note)


blink("first_call_due", 0x00, 0, [1000, 2000], "no deadline yet: it starts at the first reading, which the second one passes")
blink("first_call_not_due", 0x5A, 0, [1000, 1000], "the deadline just set is not before the second reading")
blink("due", 0xFF, 500, [900], "a passed deadline moves on 100 ms, shows the state and flips its low byte")
blink("not_due", 0x33, 5000, [900], "a deadline in the future changes nothing")
blink("due_wide_state", 0x1234_5678_9ABC_DEF0, 1, [M64 - 5], "a state wider than a byte flips only its low byte")

# ---- 0x39c8c: the two nodes' frequencies ----
REC = FZ + 0x1000
MEM = 0x9000_0000_3000_0000
NA, NB = 1, 2


def freqs(tag, cpu_a, cpu_b, hub_a, hub_b, bit16, note):
    def init(r, a):
        w = [(REC + 0x22, struct.pack(">H", NA)), (REC + 0x222, struct.pack(">H", NB)),
             (REC + 0x224, struct.pack(">I", 0x1_0000 if bit16 else 0))]
        return w

    def dev(r, a):
        d = {}
        for n, cpu, hub in ((NA, cpu_a, hub_a), (NB, cpu_b, hub_b)):
            d[MEM + (n << 32) + 0x70] = cpu * 1_000_000 + r.randrange(0, 999_999)
            d[MEM + (n << 32) + 0x78] = hub * 1_000_000 + r.randrange(0, 999_999)
        return d

    def var_view(m, a):
        return (a[0], a[1], int.from_bytes(bytes(m.model.read(a[2], 4)), "big"), a[3])

    fuzz("ip27unk2.fn_39c8c.reconcile_hub_frequencies." + tag, 0x39C8C, 1, lambda r: (REC,),
         {0x57844: "printf", 0x54ECC: (2, "z"), 0x55104: ("view", 4, var_view)}, init=init, dev=dev, ret_bits=0, note=note)


freqs("known_equal", 180, 195, 100, 100, False, "both processor clocks known and equal Hub figures: both registers reset, nothing more")
freqs("known_equal_195", 195, 180, 100, 100, True, "the same with the clocks the other way round")
freqs("known_unequal_hubs", 180, 195, 100, 90, True, "known clocks end it at once, whatever the Hub figures are")
freqs("clock_mismatch", 180, 150, 100, 100, False, "equal Hub figures but an unknown clock: registers reset, then the variable on both nodes")
freqs("unknown_a", 150, 180, 100, 100, False, "the first node's clock is unknown")
freqs("a_faster_far", 180, 180, 100, 90, False, "the first node's Hub figure is 10 above: warned, the second node's register reset")
freqs("a_faster_near", 180, 150, 100, 98, False, "3 above: no warning; differing clocks then set the variable")
freqs("b_faster_far_bit16", 195, 170, 90, 100, True, "10 below with bit 16 set: warned, the first reset, the second gets 0x12")
freqs("b_faster_near", 180, 180, 90, 92, False, "2 below with bit 16 clear: no warning, no second write")
freqs("zero", 0, 0, 0, 0, False, "no figures: unknown clocks, equal, so the registers reset and no variable is set")

# ---- 0x3ac70: the chain of boards ----
N0 = NODE_RAM
N2 = NODE_RAM + 0x2_0000_0000


def chain(tag, head, key, note):
    def init(r, a):
        out = []
        for b in (N0, N2):
            for i, (nxt, ident) in enumerate(((0x2000, 0xA1), (0x3000, 0xB2), (0, 0xC3))):
                out.append((b + 0x1000 * (i + 1), struct.pack(">I", nxt) + b"\0" * 20 + struct.pack(">Q", ident)))
        out.append((N0 + 0x8000, struct.pack(">I", 0xFFFF_F000) + b"\0" * 20 + struct.pack(">Q", 0xD4)))
        return out
    far = 0x9600_00FF_FFFF_F000
    fuzz("ip27unk2.fn_3ac70.find_board_by_id." + tag, 0x3AC70, 1, lambda r: (head, key), {}, init=init, noise=False, note=note,
         dev=lambda r, a: {far: 0, far + 24: 0x77})


chain("first", N0 + 0x1000, 0xA1, "the head matches")
chain("second", N0 + 0x1000, 0xB2, "one link on")
chain("last", N0 + 0x1000, 0xC3, "the chain's end matches")
chain("missing", N0 + 0x1000, 0x99, "no record matches: the chain ends and 0 comes back")
chain("null_head", 0, 0xA1, "a null head")
chain("node2", N2 + 0x1000, 0xC3, "the next offset is taken in the record's own node")
chain("negative_offset", N0 + 0x8000, 0x77, "a link word with its top bit set is sign-extended, cut to 40 bits and made a cached node address")
