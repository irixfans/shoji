"""Seeded random scenarios for the leaf routines of ip27 package r6: 0x381b8 to 0x46f2c.

Every callee is stubbed at its real argument count, so the stock and the rebuilt run see the same answers. The
routine at 0x3d38c has no jump into it in the image, so it is run through its caller 0x3d37c; 0x39048 is run by diag_r5."""
import os

from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios import GP
from scenarios_nw06 import scripted

CHK = scripted(1, lambda r: (r.choice((0, 1, M64)), []))
READ = scripted(4, lambda r: (r.choice((0, M64)), [(2, bytes([r.getrandbits(8)]))]))
NIB = scripted(1, lambda r: (r.choice((0, 1, 2, 5, 15, 16, M64)), []))

_PAYLOAD = open(os.environ["IP27PROM_PAYLOAD"], "rb").read() if "IP27PROM_PAYLOAD" in os.environ else b""
# the 14 words the code table holds at flash 0xd9768 (16-byte records), read from the user's payload
TABLE_KEYS = [int.from_bytes(_PAYLOAD[0xD9768 + 16 * i:0xD9768 + 16 * i + 4], "big", signed=True) & M64
              for i in range(14)] if _PAYLOAD else []


def table_key(r):
    return r.choice(TABLE_KEYS + [0, 1, M64]) if TABLE_KEYS else r.choice((0, 1, M64))


def slot_init(r, a):
    return [(GP - 30856, FZ.to_bytes(8, "big"))]


def byte_table_init(r, a):
    w = [(GP - 31176, FZ.to_bytes(8, "big"))]
    for i in range(8):
        e = FZ + 0x60000 + 4 * i
        w += [(e + 0x3570, bytes([r.choice((0, 1, 2, 3, 0x20 + i))])), (e + 0x3572, r.getrandbits(16).to_bytes(2, "big"))]
    return w


def index_init(r, a):
    w = [(FZ + 0x100, (r.choice((-1, -5, 0, 1, 3, -32768)) & 0xFFFF).to_bytes(2, "big"))]
    return w + [(FZ + (i << 9) + 0x2C, bytes([r.getrandbits(8)])) for i in range(4)]


def words_init(r, a):
    n = a[0] if 0 < a[0] < 64 else 0
    return [(FZ + 4 * i, r.choice((0, 0, 1, r.getrandbits(32))).to_bytes(4, "big")) for i in range(n)]


def record_init(r, a):
    n = r.choice((-1, 0, 1, 2, 3))
    w = [(FZ + 8, (n & 0xFFFFFFFF).to_bytes(4, "big"))]
    for i in range(max(0, n)):
        w.append((FZ + 512 * i + 0x20, bytes([r.choice((0, 1, 1, 2))])))
        w.append((FZ + 512 * i + 0x40, r.choice((0x10, 0x20, 0x30, 0)).to_bytes(8, "big")))
    return w


DEV_WINDOWS = [(FZ + (k << 24), FZ + (k << 24) + 0x10000) for k in (0, 3, 9, 15)]

fuzz("ip27leaf6.fn_038ee8.clear_slot_word_and_report", 0x38EE8, 4, lambda r: (0, r.randrange(0, 8)), {0x5AB98: (3, "z")},
     init=slot_init, ram=FZ_WIN, note="the word at +0x50 of the entry for node 0 and the index cleared, then 0x5ab98 called")
fuzz("ip27leaf6.fn_039f9c.lookup_word_by_byte_key", 0x39F9C, 6, lambda r: (r.choice((0, 1, 2, 3, 0x20, 0x21, M64)),), {},
     init=byte_table_init, ram=[(FZ, FZ + 0x70000)], note="a key found in one of eight records, not found, and all of them")
fuzz("ip27leaf6.fn_039fdc.clear_record_flag_bit", 0x39FDC, 3, lambda r: (FZ,), {},
     init=lambda r, a: [(FZ + 9, bytes([r.getrandbits(8)]))], ram=FZ_WIN, ret_bits=0,
     note="bit 0 cleared and the other bits of the byte kept")
fuzz("ip27leaf6.fn_03ab30.dispatch_error_text", 0x3AB30, 4, lambda r: (r.choice((0, 5, M64, M64 - 125, 0x7FFFFFFF)),),
     {0x18A18: (1, "s")}, note="codes outside the table's range go to 0x18a18 with the code")
fuzz("ip27leaf6.fn_03ac20.read_board_identity_a", 0x3AC20, 3, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x3A980: (3, "a")}, note="the first table's pointer, then both arguments")
fuzz("ip27leaf6.fn_03ac48.read_board_identity_b", 0x3AC48, 3, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x3A980: (3, "a")}, note="the second table's pointer, then both arguments")
fuzz("ip27leaf6.fn_03c8a8.read_entry_byte_by_index", 0x3C8A8, 5, lambda r: (FZ, FZ + 0x100), {}, init=index_init,
     ram=FZ_WIN, note="a negative index returns itself, a record index returns the byte at +0x2c of that record")
fuzz("ip27leaf6.fn_03d0b4.call_scan_with_stacked_args", 0x3D0B4, 4, lambda r: tuple(r.getrandbits(64) for _ in range(8)),
     {0x2C104: (4, "z")}, note="the first argument sign-extended from 16 bits, the stacked ones passed by address")
fuzz("ip27leaf6.fn_03d0f0.table_for_mode", 0x3D0F0, 4, lambda r: (r.choice((0, 1, 2, 3, M64)),), {},
     note="modes 2 and 1 pick their entries, any other mode the third")
fuzz("ip27leaf6.fn_03d2ec.read_l1_reg_70d", 0x3D2EC, 5, lambda r: (r.getrandbits(64),), {0x3D2A8: CHK, 0x3D138: READ},
     note="the id check's failure returned, a read's failure returned, else the byte read")
fuzz("ip27leaf6.fn_03d334.read_l1_reg_70c", 0x3D334, 5, lambda r: (r.getrandbits(64),), {0x3D2A8: CHK, 0x3D138: READ},
     note="the same shape as the 0x70d reader, with the other register")
fuzz("ip27leaf6.fn_03d4b4.majority_nonzero_words", 0x3D4B4, 6, lambda r: (r.choice((0, 1, 2, 5, 9, M64)), FZ), {},
     init=words_init, ram=FZ_WIN, note="more nonzero than zero words, equal counts, empty and negative counts")
fuzz("ip27leaf6.fn_03dd44.set_low_nibble_from_address", 0x3DD44, 4,
     lambda r: (FZ + (r.choice((0, 3, 9, 0xF)) << 24),), {}, init=lambda r, a: [(a[0] + 0x24, r.getrandbits(32).to_bytes(4, "big"))],
     ram=DEV_WINDOWS, ret_bits=0, note="the low nibble set from address bits 24 to 27, the rest of the word kept")
fuzz("ip27leaf6.fn_03ec74.print_error_nodes", 0x3EC74, 4, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x112C4: (3, "z")}, note="both arguments passed on with the record of the printf and level 2")
fuzz("ip27leaf6.fn_03ecb8.print_all_error_nodes", 0x3ECB8, 2, lambda r: (), {0x114FC: (1, "a")},
     note="the record of the printf and level 2 passed alone")
fuzz("ip27leaf6.fn_0434d8.lookup_code_table_entry", 0x434D8, 6, lambda r: (table_key(r),), {},
     note="keys from the table found at their record, and keys not found")
fuzz("ip27leaf6.fn_046d68.find_record_index", 0x46D68, 6, lambda r: (FZ, r.choice((0x10, 0x20, 0x30, 0x99))), {},
     init=record_init, ram=FZ_WIN, note="the first active record with the key, none, and an empty or negative count")
fuzz("ip27leaf6.fn_046f2c.or_in_at_nibble_run", 0x46F2C, 4, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x238DC: NIB}, note="the second argument shifted by four times the run's count, ORed into the first")
