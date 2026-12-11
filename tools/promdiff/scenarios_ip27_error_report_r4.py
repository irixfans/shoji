"""Seeded random scenarios for the link error line printer (0xb598) and the slot record logger (0xd8e8).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
from fuzz import FZ, fuzz, rand_bytes
from scenarios_ba import CELLB, DATA, D, W, cell
from scenarios_ip27_error_report_1 import BUF
from scenarios_nw03 import BYTES, LOG as REC_LOG, PTR, SEL

PRINTF = "printf"
NEG = 0xFFFFFFFF


# 0x0b598: the tag at +0, the kind at +8 and the sub-kind at +16 pick the lines.
def link_init(r, a):
    rec = bytearray(rand_bytes(r, 96))
    rec[0:4] = W(r.choice((286, 1000, 1000, NEG, 5, 17)))
    rec[8:12] = W(r.choice((49, 279, 17, 17, 287, 0x20, 0x21, 0x2F, 0x121, 0x1F0, 5, NEG)))
    rec[16:20] = W(r.choice((280, 256, 264, 265, 294, 289, 289, NEG, 7)))
    rec[64] = r.choice((0, 0, 65))
    return [(BUF, bytes(rec))]


fuzz("ip27er4.fn_0b598.print_link_error_bits", 0xB598, 80, lambda r: (BUF,),
     {0xB53C: (3, "a"), 0x54924: (2, "z"), 0xB034: (4, "z"), 0xB460: (4, "z"), 0xB19C: (4, "z"), 0x117E8: PRINTF}, init=link_init, ram=DATA, ret_bits=0,
     note="each tag, each kind and each sub-kind the lines switch on, the name at +64 set and clear, other values")


# 0x0d8e8: log a record for the setting bytes, or count the Hub's busy request entries.
def const_stub(*vals):
    return lambda r: (lambda v: lambda m, a: v)(r.choice(vals))


NODES = (0, 2)


def slot_patch(r, a):
    nasid = r.choice(NODES)
    r.nasid = nasid
    return cell(CELLB, [(12528, PTR(r, 0)), (12752, PTR(r, 1)), (14192, nasid.to_bytes(2, "big"))])


def slot_init(r, a):
    return [(BUF, rand_bytes(r, 168)), (BYTES, bytes([r.choice((95, 95, 7, 0, SEL(r)))])), (BYTES + 16, bytes([SEL(r)]))]


def hub_dev(r, a):
    nasid = r.choice(NODES)
    r.nasid = nasid
    base = 0x9200000001C00000 + (nasid << 32) + 1032
    state = r.choice((11, 6, 11, 6, 11, 3))
    return {base + 32 * i: (r.choice((11, 6)) if r.random() < 0.97 else state) << 25 for i in range(15)}


fuzz("ip27er4.fn_0d8e8.log_slot_records", 0xD8E8, 60, lambda r: (r.choice((0, BUF, BUF)),),
     {0xF594: REC_LOG, 0x54924: (2, "z"), 0x54ECC: (4, "z"), 0xCD64: ("callrng", 1, const_stub(1, 1, 1, 0, 5)), 0xC9D0: ("callrng", 1, const_stub(1, 1, 0, 3)),
      0xC7F8: ("callrng", 1, const_stub(1, 1, 0, 9)), 0xC680: ("callrng", 1, const_stub(1, 1, 7))},
     init=slot_init, patch=slot_patch, dev=hub_dev, out=[(BUF, 168), (BYTES, 1)], noise=False,
     note="a record and none, the first byte 95 and not, each pointer set and not, each routine's result 1 and not, all 30 Hub entries busy and not")
