"""Seeded random scenarios for the leaf routines of ip27 package r7: 0x49634 to 0x5af2c.

Every callee is stubbed at its real argument count, so the stock and the rebuilt run see the same answers. The Hub
registers at LOCAL + 0x30100 and LOCAL + 0x160 read back the seeded device values."""
from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios import GP
from scenarios_nw06 import scripted

CHK = scripted(2, lambda r: (r.choice((-1, 0, 1, M64)), []))
PUT = scripted(4, lambda r: (r.choice((0, M64)), []))
GET = scripted(4, lambda r: (r.choice((0, M64)), [(2, bytes([r.getrandbits(8)]))]))


def stale_init(r, a):
    n = r.choice((-1, 0, 1, 2, 3))
    w = [(FZ + 8, (n & 0xFFFFFFFF).to_bytes(4, "big"))]
    for i in range(max(0, n)):
        rec = FZ + 512 * i
        w.append((rec + 32, bytes([r.choice((0, 1, 1, 2))])))
        w.append((rec + 36, r.choice((0, 0x10000000, 1, 0x10000005, 0xFFFFFFFF)).to_bytes(4, "big")))
        w.append((rec + 40, bytes([r.getrandbits(8)])))
    return w


def slot_init(r, a):
    return [(GP - 29816, FZ.to_bytes(8, "big"))]


def block_view(m, a):
    return (a[0], a[1], a[2], m.model.read(a[3], 48))


fuzz("ip27leaf7.fn_049634.dump_error_nodes_with_labels", 0x49634, 3, lambda r: (), {0x3EC74: (2, "z")},
     note="the two pool strings passed on, and the callee's result returned")
fuzz("ip27leaf7.fn_04af78.clear_stale_entry_flags", 0x4AF78, 6, lambda r: (FZ,), {}, init=stale_init, ram=FZ_WIN,
     note="no records, flagged records with bit 28 set and clear, and unflagged ones; the last record's flag returned")
fuzz("ip27leaf7.fn_04bcc4.return_zero", 0x4BCC4, 2, lambda r: (), {}, note="returns zero with the arguments ignored")
fuzz("ip27leaf7.fn_04ec64.write_eeprom_byte_after_check", 0x4EC64, 6, lambda r: (FZ, r.getrandbits(64)),
     {0x3D2A8: CHK, 0x3A64C: PUT}, note="a failed check, a failed write, and a write that succeeds")
fuzz("ip27leaf7.fn_04f0d0.read_eeprom_byte_after_check", 0x4F0D0, 6, lambda r: (FZ, r.getrandbits(64)),
     {0x3D2A8: CHK, 0x3D138: GET}, note="a failed check, a failed read, and a byte returned from the read")
fuzz("ip27leaf7.fn_05390c.hub_block_write_local", 0x5390C, 4, lambda r: (FZ, r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)),
     {0x5AC1C: (0, "s"), 0x14C2C: (5, "z")}, note="the local node's number as the second argument, the rest passed on")
fuzz("ip27leaf7.fn_053954.hub_block_read_local", 0x53954, 4, lambda r: (FZ, r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)),
     {0x5AC1C: (0, "s"), 0x14ED0: (5, "z")}, note="the local node's number as the second argument, the rest passed on")
fuzz("ip27leaf7.fn_0548fc.spin_then_store_flag", 0x548FC, 3, lambda r: (), {0x45BC: (1, "z")}, init=slot_init, ram=FZ_WIN,
     note="the wait's count, then the flag stored at the pointer from the gp slot")
fuzz("ip27leaf7.fn_054ecc.report_with_local_node", 0x54ECC, 4,
     lambda r: tuple(r.getrandbits(64) for _ in range(8)), {0x5AC1C: (0, "s"), 0x2C104: ("view", 4, block_view)},
     note="the node number, a0 as a signed word, a1, and the block of a2 to a7 the report reads")
fuzz("ip27leaf7.fn_05aa28.return_minus_one", 0x5AA28, 2, lambda r: (), {}, note="returns minus one")
fuzz("ip27leaf7.fn_05acd4.clear_local_hub_flag", 0x5ACD4, 3, lambda r: (), {}, note="bit 0 cleared, the other bits kept, and the new value returned")
fuzz("ip27leaf7.fn_05acfc.set_local_hub_flag", 0x5ACFC, 3, lambda r: (), {}, note="bit 0 set, the other bits kept, and the new value returned")
fuzz("ip27leaf7.fn_05ad20.write_scaled_hub_count", 0x5AD20, 4,
     lambda r: (r.choice((0, 1, 7, 8, 1000, M64, r.getrandbits(64))),), {}, note="the argument times ten, shifted right by three, with wrap-around")
fuzz("ip27leaf7.fn_05ae00.spin_passes", 0x5AE00, 3, lambda r: (r.choice((0, 1, 2, 3, 17)),), {},
     note="zero passes still take one decrement to minus one")
fuzz("ip27leaf7.fn_05ae10.read_epc", 0x5AE10, 2, lambda r: (), {}, note="the EPC read")
fuzz("ip27leaf7.fn_05ae1c.read_bad_vaddr", 0x5AE1C, 2, lambda r: (), {}, note="the BadVAddr read")
fuzz("ip27leaf7.fn_05ae28.read_cause", 0x5AE28, 2, lambda r: (), {}, note="the Cause read")
fuzz("ip27leaf7.fn_05ae4c.read_xcontext", 0x5AE4C, 2, lambda r: (), {}, note="the XContext read")
fuzz("ip27leaf7.fn_05ae58.write_xcontext", 0x5AE58, 3, lambda r: (r.getrandbits(64),), {}, note="the XContext write of the argument")
fuzz("ip27leaf7.fn_05af2c.save_f1_then_save_context", 0x5AF2C, 4,
     lambda r: (r.getrandbits(64), r.choice((0, FZ, FZ + 8))), {0x5AE70: (1, "z")}, ram=FZ_WIN, fout=(1,),
     note="a zero pointer leaves memory alone, a set one stores FP register 1, and the save is called with 1")
