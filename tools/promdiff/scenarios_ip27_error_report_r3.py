"""Seeded random scenarios for the Hub memory register printer (0x75d0), the record limit logger (0xc9d0, with the routine SGI's list splits off
at 0xca54) and the node analysis driver (0x385b4).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
from fuzz import FZ, fuzz, rand_bytes
from scenarios import NODE_RAM
from scenarios_ba import CELLB, DATA, D, cell
from scenarios_ip27_error_report_1 import BUF, LOG as PRINT_LOG, sparse
from scenarios_nw03 import BYTES, LOG as REC_LOG, PTR, RANDREC, SEL

PRINTF = "printf"


# 0x075d0: the memory error word and the three directory words.
def mem_init(r, a):
    rec = bytearray(rand_bytes(r, 96))
    for o in (8, 24, 40, 56):
        rec[o:o + 8] = r.choice((b"\0" * 8, sparse(r, 1, 0.2), sparse(r, 1, 0.5), sparse(r, 1, 0.8)))
    return [(BUF, bytes(rec))]


fuzz("ip27er3.fn_075d0.print_hub_memory_registers", 0x075D0, 60, lambda r: (BUF,), PRINT_LOG, init=mem_init, ram=DATA, ret_bits=0,
     note="each error word zero and set; every flag bit, the address forms and the name tables set and clear")


# 0x0c9d0: the record logged for the setting bytes, or the bytes raised.
def limits_init(r, a):
    return RANDREC(r, a) + [(BYTES + 16 * k, bytes([r.choice((95, 95, 7, 0, SEL(r)))])) for k in range(8, 11)]


def limits_patch(r, a):
    w1 = r.getrandbits(64)
    w2 = r.getrandbits(29) | (r.getrandbits(3) << 29) | (r.choice((0xFF, 0xFF, 0x7F, 0)) << 32) | (r.getrandbits(1) << 63)
    w3 = r.getrandbits(64)
    return cell(CELLB, [(12544, PTR(r, 8)), (12568, PTR(r, 9)), (12696, PTR(r, 10))] + [(12576 + 8 * k, PTR(r, k)) for k in range(8)]
                + [(12912, D(w1)), (12920, D(w2)), (12928, D(w3))])


fuzz("ip27er3.fn_0c9d0.log_limit_bytes", 0x0C9D0, 60, lambda r: (r.choice((0, BUF)),), {0xE49C: (1, "b"), 0xF594: REC_LOG}, init=limits_init, patch=limits_patch,
     out=[(BUF, 168)], noise=False, note="a record and none, the first pointer's byte 95 and not, every pointer set and not, each flag word's bits")


# 0x385b4: the analysis driver, with the two chain walks answering independently.
def walks(rng):
    first, second = rng.choice((0, 1)), rng.choice((0, 1))
    return lambda m, args: second if args[1] else first


fuzz("ip27er3.fn_385b4.run_node_analysis", 0x385B4, 12, lambda r: (r.choice((0, 2)), r.choice((0, FZ + 0x100, 0x1234))),
     {0x11B84: (0, "z"), 0x11910: ("callrng", 2, walks), 0x11760: (0, "z"), 0x1173C: (1, "z"), 0x117E8: PRINTF, 0x116C0: (1, "b")}, ram=DATA,
     note="the first walk failing, the second failing, both passing")
