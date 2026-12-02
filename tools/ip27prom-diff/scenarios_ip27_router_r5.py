"""Seeded scenarios for package ip27-router-r5: the module link check (0x20d08), the chip ID read (0x230fc), the router lock release (0x3c5a8) and seven vector error texts. Every callee is a stub."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from scenarios_bd import BUF, FLASH, PRINTF, STATE, TOPO, VERBOSE
from scenarios_ip27_router_r4 import reads

NONE = 0xFFFF


def rec_init(r, recs, debug=1):
    """Six 512-byte records of random bytes. `recs` maps an index to (type, side, links {port: record}, flags {port: bool}); the others are routers with no links."""
    b = bytearray(rand_bytes(r, 6 * 512))
    for i in range(6):
        ty, side, links, flags = recs.get(i, (2, 0, {}, {}))
        b[512 * i + 32] = ty
        struct.pack_into(">H", b, 512 * i + 38, (struct.unpack_from(">H", b, 512 * i + 38)[0] & ~1) | side)
        for p in range(6):
            struct.pack_into(">H", b, 512 * i + 144 - 16 * p, links.get(p, NONE))
            b[512 * i + 147 - 16 * p] = (b[512 * i + 147 - 16 * p] & ~0x10) | (0x10 if flags.get(p) else 0)
    return [(TOPO, bytes(b)), (VERBOSE - FLASH, struct.pack(">I", debug))]


LINK_STUBS = {0x569CC: PRINTF, 0x57844: PRINTF, 0x20CA4: (4, "z"), 0x217B0: (3, "g"), 0x2026C: (4, "z")}


def links(name, recs, idx=0, debug=1, note=""):
    fuzz("ip27_router_r5.fn_20d08." + name, 0x20D08, 1, lambda r: (TOPO, idx), LINK_STUBS,
         init=lambda r, a: rec_init(r, recs, debug), ret_bits=64, noise=False, note=note)


R = 2
links("quiet", {}, note="no links: nothing to check, 0 given")
links("quiet_no_debug", {}, debug=0, note="the debug print off")
links("neighbour_not_router", {0: (2, 0, {0: 1}, {}), 1: (3, 0, {}, {})}, note="a neighbour that is not a router is skipped")
links("neighbour_other_side", {0: (2, 0, {0: 1}, {}), 1: (2, 1, {2: 3}, {2: True})}, note="a neighbour on the other side is skipped")
links("far_end_unflagged", {0: (2, 0, {0: 1}, {}), 1: (2, 0, {2: 3}, {})}, note="the neighbour's far end through port 2 is not flagged: counted, 0 given")
links("far_end_flagged", {0: (2, 0, {0: 1}, {}), 1: (2, 0, {2: 3}, {2: True})}, note="only flagged far ends: the check fails with code 7 and -1")
links("far_end_mixed", {0: (2, 0, {0: 1}, {}), 1: (2, 0, {2: 3, 3: 4}, {2: True})}, note="a flagged and an unflagged far end: 0 given")
links("far_end_self_or_hub", {0: (2, 0, {0: 1}, {}), 1: (2, 0, {2: 0, 3: 4, 4: 5}, {2: True, 3: True, 4: True}), 4: (3, 0, {}, {}), 5: (2, 1, {}, {})},
      note="far ends that are the record itself, not routers or on the other side do not count")
links("own_flag_set", {0: (2, 0, {0: 1, 1: 2}, {1: True}), 1: (2, 0, {1: 3}, {}), 2: (2, 0, {}, {})}, note="our port is flagged: tallied, the far end counted")
links("own_flag_set_far_flagged", {0: (2, 0, {0: 1, 1: 2}, {1: True}), 1: (2, 0, {1: 3}, {1: True}), 2: (2, 0, {}, {})}, note="both flagged: only the second tally, -1")
links("own_unflagged_no_far", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {})}, note="our port leads to a router whose link back goes to a router on the neighbour's side")
links("far_same_as_ours", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {1: 3}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {})}, note="the neighbour's far end is the router we reach through the other: nothing")
links("repair_free_ports", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {})}, note="neighbour's port free and the router's too: the two are joined and their LEDs lit")
links("repair_no_debug", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {})}, debug=0, note="the same with the debug print off")
links("far_port_busy", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {1: 4}, {}), 4: (2, 0, {}, {})}, note="the router's own port is busy while the neighbour's is free: -1")
links("far_mismatch", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {1: 4}, {}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {}), 4: (2, 0, {}, {})}, note="the neighbour reaches another router through the port: -1")
links("far_flagged_nb", {0: (2, 0, {0: 1, 1: 2}, {}), 1: (2, 0, {}, {1: True}), 2: (2, 0, {0: 3}, {}), 3: (2, 0, {}, {})}, note="the neighbour's port flagged: tallied as flagged, then no check")
links("ours_other_side", {0: (2, 0, {0: 1, 1: 2}, {1: True}), 1: (2, 0, {1: 3}, {}), 2: (2, 1, {}, {}), 3: (2, 0, {}, {})}, note="our port leads to a router on the other side: it is the neighbour's far end that counts")
links("idx_one", {1: (2, 0, {3: 2}, {}), 2: (2, 0, {0: 4}, {}), 4: (2, 0, {}, {})}, idx=1, note="a record other than 0")


def random_recs(r):
    recs = {}
    for i in range(6):
        ty = 2 if r.random() < .85 else r.choice((1, 3))
        ln = {p: r.randrange(6) for p in range(6) if r.random() < .5}
        fl = {p: r.random() < .4 for p in range(6)}
        recs[i] = (ty, 0 if r.random() < .8 else 1, ln, fl)
    return recs


fuzz("ip27_router_r5.fn_20d08.random_topology", 0x20D08, 24, lambda r: (TOPO, r.randrange(6)), LINK_STUBS,
     init=lambda r, a: rec_init(r, random_recs(r), r.choice((0, 1))), ret_bits=64, noise=False, note="random six-record topologies: every branch against SGI's")

# 0x230fc: (blk, idx, port, unused, handle, out). The read answers in turn.
HDL = 0x4A0


def chip(name, rows, ty=3, port=2, idx=1, debug=1, note=""):
    def init(r, a):
        b = bytearray(rand_bytes(r, 1536))
        b[512 * idx + 32] = ty
        return [(TOPO, bytes(b)), (BUF, rand_bytes(r, 8))]
    fuzz("ip27_router_r5.fn_230fc." + name, 0x230FC, 1, lambda r: (TOPO, idx, port, r.getrandbits(64), HDL, BUF),
         {0x53954: ("callrng", 4, reads(*rows)), 0x24008: (1, "s"), 0x569CC: PRINTF, 0x57844: PRINTF},
         init=init, patch=lambda r, a: [(STATE - FLASH, struct.pack(">I", debug))], out=[(TOPO, 1536), (BUF, 8)], ret_bits=64, noise=False, note=note)


chip("first_read_works", [(0, 0x1234)], note="the first read works: its code is given")
chip("first_read_works_no_debug", [(5, 0x1234)], debug=0, note="a positive code and the debug print off")
chip("retry_works", [(-3, 0x55), (0, 0x66)], note="the first read fails, the second works")
chip("retry_works_no_debug", [(-3, 0x55), (7, 0x66)], debug=0, note="the same with the debug print off")
chip("both_fail_hub", [(-3, 0), (-9, 0)], ty=1, note="both reads fail on a type-1 record: bit 25 of its word at +36 is set")
chip("both_fail_other", [(-3, 0), (-9, 0)], ty=2, port=3, note="both fail on another type: bit 3 of the byte at +160 is set")
chip("both_fail_shift", [(-3, 0), (-9, 0)], ty=4, port=37, note="the shift counts by the low five bits: port 37 sets bit 5")
chip("both_fail_port_zero", [(-3, 0), (-9, 0)], ty=0, port=0, idx=2, note="bit 0 of record 2")

# 0x3c5a8: the register write answers.
for nm, code in (("works", 0), ("fails", -4)):
    fuzz("ip27_router_r5.fn_3c5a8.release_" + nm, 0x3C5A8, 1, lambda r: (0x4A0,), {0x5390C: ("callrng", 4, lambda rng, c=code: (lambda m, a: c & 0xFFFFFFFFFFFFFFFF))},
         ret_bits=64, noise=False, note="the write's code is given back")

for off, nm in ((0x24064, "reply_mismatch"), (0x24070, "command_error"), (0x2407C, "protection_error"), (0x24088, "response_timeout"),
                (0x24094, "invalid_vector"), (0x240A0, "lock_timeout"), (0x240AC, "invalid_request")):
    fuzz("ip27_router_r5.fn_%x.vector_text_%s" % (off, nm), off, 1, lambda r: (), {}, ret_bits=64, note="the text's address from the PROM's pointer table")
