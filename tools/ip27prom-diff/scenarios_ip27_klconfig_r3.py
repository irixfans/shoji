"""Seeded random scenarios for the KLCONFIG routines 0x3d880, 0x3da24, 0x41094, 0x411c0, 0x412e8, 0x41990, 0x419cc, 0x41b68,
0x41df4, 0x42024, 0x423d8, 0x42588, 0x42744 and 0x437e0."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import strlen_stub
from scenarios_ip27_klconfig_1 import ENT, REC, SRC, const, key_stub, nic_stub

MACHINE = 0x9000000010000090
OPTION = 0x90000000100000A8
HUB = 0x9200000000000000


def flags(r, a):
    """The machine word and the option word, each clear or set."""
    return {MACHINE: r.choice((0, 0, 1, 0x80)), OPTION: r.choice((0, 1, 2, 3))}


def widget(r):
    return HUB | (r.choice((0, 1, 2, 5, 0x80, 0xFF)) << 32) | (r.getrandbits(8) << 24) | (r.getrandbits(24) & ~7)


RECORD_STUBS = {0x4629C: ("callrng", 1, const(REC, REC, 0)), 0x50FC0: (1, "b"), 0x5485C: (1, "s"), 0x41B68: (1, "s"), 0x419CC: (2, "s"),
                0x458EC: (2, "a"), 0x57844: "printf"}


def record_init(r, a):
    return [(REC, rand_bytes(r, 192))]


# 0x3d880: a GSN component entry in a new board record; kind 0x1d picks the other record kind; no record or no entry prints a line.
fuzz("klc_r3.fn_3d880.build_gsn_component", 0x3D880, 32, lambda r: (widget(r), r.choice((0x1D, 0x1D, 0x1E, 0, 0xFF))),
     {**RECORD_STUBS, 0x41D20: ("callrng", 2, const(ENT, ENT, 0, ENT))}, init=lambda r, a: [(REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 192))],
     dev=flags, ret_bits=64, out=[(REC, 192), (ENT, 192)], noise=False, note="the machine and option words each way, a missing record or entry, each kind")

for off, name, has_kind in ((0x41094, "new_generic_board_record", True), (0x411C0, "new_multi_ethernet_board_record", False), (0x412E8, "new_four_channel_scsi_board_record", False)):
    # 0x41094, 0x411c0, 0x412e8: a new board record of one kind for a widget's node; the board number comes from one of three places.
    fuzz("klc_r3.fn_%05x.%s" % (off, name), off, 24, (lambda r: (widget(r), r.choice((0x21, 0x74, 0x7F, 0)))) if has_kind else (lambda r: (widget(r),)),
         {**RECORD_STUBS, 0x4629C: ("callrng", 1, const(REC, REC, 0))}, init=record_init, dev=flags, ret_bits=64, out=[(REC, 192)], noise=False,
         note="the machine and option words each way; no record prints a line")

# 0x3da24: a string copied through its aligned words, up to a length or its zero byte.
fuzz("klc_r3.fn_3da24.copy_string_by_words", 0x3DA24, 32, lambda r: (REC, SRC + r.randrange(0, 4), r.choice((0, 1, 2, 5, 17, 40))), {},
     init=lambda r, a: [(REC, rand_bytes(r, 64)), (SRC, bytes(r.choice((0, 0x41, 0x7F, 0xFF, r.getrandbits(8))) for _ in range(64)))], ret_bits=64,
     out=[(REC, 64)], noise=False, note="each source alignment, a zero byte inside or past the length, no length")

# 0x41990: the NIC text of a widget register through the board-identity reader, whose answer comes back.
fuzz("klc_r3.fn_41990.read_nic_text", 0x41990, 8, lambda r: (widget(r) + 88, REC + 8 * r.randrange(0, 4)), {0x3A980: (3, "g")}, ret_bits=64, noise=False,
     note="the reader's answer is passed through")

# 0x419cc: the slot number of a widget on a crossbow; the machine word and the slot id's part pick the table.
fuzz("klc_r3.fn_419cc.crossbow_widget_to_slot", 0x419CC, 48, lambda r: (r.choice((0, 0, 1, 1, 2, 7)), r.choice((-1, 7, 8, 9, 12, 15, 16, 0x108))),
     {0x549B8: (0, "p", (0x50, 0x5F, 0x10, 0x20, 0xA0, 0x00, 0x51)), 0x57844: "printf"}, dev=flags, ret_bits=64, noise=False,
     note="each table, a crossbow above 1, a 0x5x part with crossbow 1, a widget out of range")

# 0x41b68: the crossbow number of a node, from its slot id.
fuzz("klc_r3.fn_41b68.crossbow_number_of_node", 0x41B68, 16, lambda r: (r.getrandbits(8),), {0x5485C: (1, "a"), 0x2702C: (1, "a")}, ret_bits=64, noise=False,
     note="both callees' answers pass through")

# 0x41df4: ten bytes taken from the text outward from index 5, each plus 110.
fuzz("klc_r3.fn_41df4.encode_serial_text", 0x41DF4, 12, lambda r: (SRC + 16, REC), {}, init=lambda r, a: [(SRC, rand_bytes(r, 48)), (REC, rand_bytes(r, 16))],
     ret_bits=0, out=[(REC, 16)], noise=False, note="bytes that wrap when 110 is added")


def xbow_init(r, a):
    return [(REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 256)), (REC + 32, struct.pack(">h", r.choice((0, 2, 5, 0x7F, -1))))]


# 0x42024: a crossbow entry in a record; no entry or no heap block prints a line.
fuzz("klc_r3.fn_42024.add_crossbow_entry", 0x42024, 24, lambda r: (r.getrandbits(64), REC),
     {0x41D20: ("callrng", 2, const(ENT, ENT, 0)), 0x43E00: (1, "a"), 0x41B8C: ("callrng", 3, const(M64, 0xFFFFFFFF, 0, 8, 0x100)), 0x57844: "printf"},
     init=xbow_init, ret_bits=0, out=[(REC, 192), (ENT, 256)], noise=False, note="the heap answers -1 (as 32 or 64 bits) or an offset; no entry")


def tpu_stub(rng):
    return nic_stub(rng)


def tpu_init(r, a):
    return [(REC, rand_bytes(r, 256)), (ENT, rand_bytes(r, 192))]


# 0x423d8: a TPU component: no record, a bad status, an empty text, and the text stored with the entry found or not.
fuzz("klc_r3.fn_423d8.build_tpu_component", 0x423D8, 32, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x3DD44: (1, "z"), 0x3DB94: ("callrng", 1, const(REC, REC, REC, 0)), 0x41990: ("callrng", 2, tpu_stub), 0x3DA74: ("call", 3, key_stub), 0x57AFC: (3, "a"),
      0x3DA24: (3, "z"), 0x474A8: ("callrng", 3, const(ENT, ENT, 0)), 0x54E20: ("call", 1, strlen_stub), 0x40510: (2, "a"), 0x57844: "printf"},
     init=tpu_init, ret_bits=64, out=[(REC, 256), (ENT, 192)], noise=False, note="a missing record, a bad status, an empty text, no entry, no heap block")


def slot_init(r, a):
    return [(REC, rand_bytes(r, 640))]


for off, name, bits in ((0x42588, "port_bit1", 64), (0x437E0, "port_bit0", 64), (0x42744, "read_port_word", 0)):
    # 0x42588, 0x437e0 and 0x42744: one bit, or a discarded read, of the word at +284 or +300 of a 64-byte block of the table.
    fuzz("klc_r3.fn_%05x.%s" % (off, name), off, 12, lambda r: (REC, r.choice((0, 1, 5, 7, 8, 9, 15, r.getrandbits(64)))), {}, init=slot_init, ret_bits=bits,
         noise=False, note="each block and an index above 7 that wraps")
