"""Seeded random scenarios for package bf: functions no slice runs (0x288cc to 0x2c2d4 and the routines they call).

Every callee is stubbed, so each scenario runs one routine and compares its stores, calls and returns with SGI's. The routines are SGI's bytes, so the status is `identical`; the scenarios show what each one reaches."""
import struct

from fuzz import FZ, fuzz
from harness import M64


def words(r, n):
    """n bytes of doublewords that are mostly aligned pointers into the RAM window, else small values, so records read as records."""
    pick = lambda: r.choice((FZ + 8 * r.randrange(0, 0x400), FZ + 8 * r.randrange(0, 0x400), r.randrange(0, 0x20), 0, 1, r.getrandbits(8) << 24))
    return b"".join(struct.pack(">Q", pick()) for _ in range(n // 8))



fuzz("bf.fn_288cc.dump_node_record", 0x288CC, 6, lambda r: (FZ, FZ + 0x400), {0x287EC: (6, "s"), 0x28820: (6, "s"), 0x2B2A4: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="dump node record")
fuzz("bf.fn_295a4.init_decoder_tables", 0x295A4, 6, lambda r: (), {0x28A48: (6, "s"), 0x28F78: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="init decoder tables")
fuzz("bf.fn_296c8.bit_reader_fill", 0x296C8, 6, lambda r: (), {0x29EF4: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="bit reader fill")
fuzz("bf.fn_2a1a8.name_for_code", 0x2A1A8, 4, lambda r: (r.choice((0, -1, -2, -3, -4, -5, 3, 9)),), {}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="name for code")
fuzz("bf.fn_2a544.mark_node_flag", 0x2A544, 4, lambda r: (r.choice((-1, 0, 2, 5)) & M64,), {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="mark node flag")
fuzz("bf.fn_2aa8c.dump_table", 0x2AA8C, 6, lambda r: (FZ,), {0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="dump table")
fuzz("bf.fn_2adfc.show_pair_status", 0x2ADFC, 4, lambda r: (FZ, r.choice((0, 1, 2, 3))), {0x3F80: (6, "s"), 0x2F204: (6, "s"), 0x32560: (6, "s"), 0x32CBC: (6, "s"), 0x47C9C: (6, "s"), 0x4CF50: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="show pair status")
fuzz("bf.fn_2aed0.log_status_bits", 0x2AED0, 4, lambda r: (FZ, r.choice((0, 1))), {0x3F80: (6, "s"), 0x32CBC: (6, "s"), 0x47C9C: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="log status bits")
fuzz("bf.fn_2af3c.call_reset_vector_16", 0x2AF3C, 4, lambda r: (), {0x10: (0, "z")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="call reset vector 16")
fuzz("bf.fn_2b050.show_link_state", 0x2B050, 6, lambda r: (FZ, r.choice((0, FZ + 0x200)), r.choice((0, 1))), {0x3E68: (6, "s"), 0x3E8C: (6, "s"), 0x411C: (6, "s"), 0xFC40: (6, "s"), 0xFD70: (6, "s"), 0x2B2A4: (6, "s"), 0x2B3E0: (6, "s"), 0x30AB8: (6, "s"), 0x37FE0: (6, "s"), 0x556D8: (6, "s"), 0x5571C: (6, "s"), 0x569A8: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="show link state")
fuzz("bf.fn_2b2a4.format_word", 0x2B2A4, 6, lambda r: (r.choice((0, 0x80000000, 0x30000000, 0xf0f0, r.getrandbits(32))), FZ + 0x800), {0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="format word")
fuzz("bf.fn_2b3e0.decode_register_fields", 0x2B3E0, 6, lambda r: (r.choice((0, 1, 2, 3, 0x20, 0x90)), FZ), {0xF99C: (6, "s"), 0x30AB8: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="decode register fields")
fuzz("bf.fn_2b9ac.check_entry_access", 0x2B9AC, 4, lambda r: (FZ,), {0x30498: (6, "s"), 0x32CBC: (6, "s"), 0x55A98: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="check entry access")
fuzz("bf.fn_2bee0.read_and_check_pair", 0x2BEE0, 6, lambda r: (FZ,), {0x3F74: (6, "s"), 0x3F80: (6, "s"), 0x2BE74: (6, "s"), 0x30498: (6, "s"), 0x32CBC: (6, "s"), 0x47364: (6, "s"), 0x4D28C: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="read and check pair")
fuzz("bf.fn_2c104.scan_and_report", 0x2C104, 6, lambda r: (FZ, r.getrandbits(32), r.getrandbits(32), FZ + 0x300), {0x13434: (6, "s"), 0x164C4: (6, "s"), 0x4CF50: (6, "s"), 0x546B0: (6, "s"), 0x54E20: (6, "s"), 0x556D8: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="scan and report")
fuzz("bf.fn_2c2d4.set_node_flags", 0x2C2D4, 4, lambda r: (r.choice((0, 2)), r.choice((0, 1, 2, 3))), {0x5AC1C: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="set node flags")
fuzz("bf.fn_2f204.read_pair_entry", 0x2F204, 6, lambda r: (FZ, r.choice((0, 1, 2, 3))), {0x3470: (6, "s"), 0x34EC: (6, "s"), 0x356C: (6, "s"), 0x51A0: (6, "s"), 0x32560: (6, "s"), 0x4CF50: (6, "s"), 0x5566C: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="read pair entry")
fuzz("bf.fn_30498.check_type_a8", 0x30498, 6, lambda r: (FZ, r.choice((0xa8000000, 0xa8123456, 0x90000000))), {0x3F80: (6, "s"), 0x3043C: (6, "s"), 0x32CBC: (6, "s"), 0x4D61C: (6, "s"), 0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="check type a8")
fuzz("bf.fn_3043c.load_sized", 0x3043C, 4, lambda r: (FZ, r.choice((1, 2, 4, 8, 3))), {}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="load sized")
fuzz("bf.fn_30ab8.describe_slot", 0x30AB8, 6, lambda r: (r.getrandbits(32), r.getrandbits(32), r.choice((-3, 0, 5, 17, 18, 40, 53, 54, 70)) & M64), {0x581B4: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="describe slot")
fuzz("bf.fn_32560.copy_pops", 0x32560, 4, lambda r: (FZ, FZ + 0x800), {0x32CBC: (6, "s"), 0x549DC: (6, "s")}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="copy pops")
fuzz("bf.fn_32cbc.pop_word", 0x32CBC, 4, lambda r: (FZ,), {0x57844: "printf"}, noise=True, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100 * k, words(r, 0x100)) for k in (0, 1, 2, 3, 4, 5, 6, 7, 8)],
     note="pop word")
