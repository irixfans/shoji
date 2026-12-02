"""Seeded random scenarios for the leaf routines of ip27 package r5: 0x2e664 to 0x3812c.

Every callee is stubbed at its real argument count, so the stock and the rebuilt run see the same answers."""
from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios import GP
from scenarios_nw06 import scripted

RECS = FZ + 0x100
POPS = (0, 1, 0x7FFF, 0x8000, 0x8000_0000, 0xFFFF_FFFF, 0x1_0005, M64)
POP = scripted(1, lambda r: (r.choice(POPS), []))
NODES = (0, 1, 5, 0x8001, 0xFFFF, 0x7F)
NODE = ("callrng", 0, lambda r: (lambda m, a, v=r.choice(NODES): v))
PTR = ("callrng", 0, lambda r: (lambda m, a, v=FZ + 8 * r.randrange(0, 0x20): v))
REC = lambda r: (r.getrandbits(64).to_bytes(8, "big"),)
rec_init = lambda r, a: [(RECS, r.getrandbits(64).to_bytes(8, "big")), (RECS + 8, r.choice((0, 0x40, 0x88, 0x1000)).to_bytes(8, "big"))]

fuzz("ip27leaf.fn_02e664.pop_and_set_pair_a", 0x2E664, 4, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2E7A4: (3, "z")},
     note="the popped word sign-extended, both ways called with flag 1")
fuzz("ip27leaf.fn_02e6a8.pop_and_set_pair_b", 0x2E6A8, 4, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2E864: (3, "z")},
     note="the same shape as the first pair, with the other helper")
fuzz("ip27leaf.fn_02e760.pop_and_clear_pair", 0x2E760, 4, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2E6EC: (3, "z")},
     note="both ways called with flag 0")
fuzz("ip27leaf.fn_02ea68.pop_and_print_icache_ways", 0x2EA68, 4, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2ED5C: (3, "z")},
     note="both ways of the popped index printed with data")
fuzz("ip27leaf.fn_02ed08.pop_ways_unless_zero", 0x2ED08, 6, lambda r: (FZ, r.choice((0, 1, 2, M64))),
     {0x32CBC: POP, 0x2EC84: (1, "z"), 0x2EC14: (3, "z")}, note="a zero flag takes the single call, any other pops and calls both ways")

fuzz("ip27leaf.fn_02f94c.print_local_hub_word", 0x2F94C, 5, lambda r: (FZ, RECS), {0x5AC1C: NODE, 0x2FCC8: (5, "z")},
     init=rec_init, note="the local node number and the record's offset make the address; the word is read 32 bits")
fuzz("ip27leaf.fn_02fa78.print_table_value", 0x2FA78, 4, lambda r: (FZ, RECS), {0x2FB8C: (1, "a"), 0x2FCC8: (5, "z")},
     init=rec_init, note="the table lookup's value printed at the record's offset with flag 1")
fuzz("ip27leaf.fn_02fac0.pop_and_print_value", 0x2FAC0, 4, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2FCC8: (5, "z")},
     init=rec_init, note="the popped value printed with flag 0")
fuzz("ip27leaf.fn_02fb00.pop_and_print_node_word", 0x2FB00, 6, lambda r: (FZ, RECS), {0x32CBC: POP, 0x2FCC8: (5, "z")},
     init=rec_init, note="the popped node number taken from its low 16 bits, then the doubleword read at the record's offset")
fuzz("ip27leaf.fn_02fb58.print_record_doubleword", 0x2FB58, 4, lambda r: (FZ, RECS), {0x2FCC8: (5, "z")},
     init=rec_init, note="the doubleword at the record's offset from the table base, flag 2")
fuzz("ip27leaf.fn_02fc78.print_table_value_at_base", 0x2FC78, 4, lambda r: (FZ, RECS), {0x2FB8C: (1, "a"), 0x2FCC8: (5, "z")},
     init=rec_init, note="the table lookup's value printed at the record's offset from the table base, flag 1")

fuzz("ip27leaf.fn_03294c.read_byte_at_f4", 0x3294C, 3, lambda r: (), {0x3FEC: PTR}, note="the byte at the address in FP register 4")
fuzz("ip27leaf.fn_03810c.read_fp3_pointer_word", 0x3810C, 3, lambda r: (), {0x3F98: PTR}, note="the doubleword at +64 of the FP register 3 address")
fuzz("ip27leaf.fn_03812c.wait_object_no_deadline", 0x3812C, 3, lambda r: (), {0x1349C: (1, "a")}, note="the wait's result comes back")

for off, name in ((0x32BDC, "read_node_reg_208"), (0x32BFC, "write_node_reg_200"), (0x32C1C, "write_node_reg_230"),
                  (0x32C3C, "write_node_reg_228"), (0x32C5C, "write_node_reg_220"), (0x32C7C, "read_node_reg_218"),
                  (0x32C9C, "write_node_reg_210")):
    fuzz("ip27leaf.fn_%05x.%s" % (off, name), off, 4, lambda r: (FZ, RECS, r.choice(NODES)), {}, init=rec_init, ret_bits=0,
         note="the node index is a signed 16-bit field shifted up 32 bits, and the register at a fixed offset; no result")

T, U = FZ + 0x8000, FZ + 0x20000


def table_init(r, a):
    w = [(GP - 32392, T.to_bytes(8, "big")), (GP - 32408, U.to_bytes(8, "big")), (T - 16224, (1).to_bytes(8, "big"))]
    for k in range(3):
        e = T + 24 * k
        w += [(e - 16240, r.choice((0, 1)).to_bytes(8, "big")), (e - 16232, r.choice((0, 1, 2, 3)).to_bytes(4, "big")),
              (e - 16200, r.choice((0, 1)).to_bytes(8, "big"))]
    return w


fuzz("ip27leaf.fn_03313c.find_record_base", 0x3313C, 6, lambda r: (r.choice((0, 1, 2, 3, M64)),), {},
     ram=FZ_WIN + [(GP - 0x8000, GP + 0x8000)], init=table_init, note="a key found in the table, not found, and the table empty")
fuzz("ip27leaf.fn_03310c.read_named_record_word", 0x3310C, 4, lambda r: (FZ,),
     {0x33078: ("callrng", 1, lambda r: (lambda m, a, v=r.choice((0, FZ + 0x200)): v))},
     init=lambda r, a: [(FZ + 0x208, r.getrandbits(32).to_bytes(4, "big"))], note="a record found and read at +8, and none")
fuzz("ip27leaf.fn_037910.probe_empty_keyed_list", 0x37910, 2, lambda r: (), {0x3DA74: (3, "z")},
     note="the lookup on an empty list, returns 1")
