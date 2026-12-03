"""Seeded scenarios for package ip27-router-h4: the Hub identification (0x22dcc), the router walk (0x22984) and the router-to-router port record (0x3b094). Every callee is a stub."""
import struct

from fuzz import fuzz, rand_bytes
from harness import M64
from scenarios_bd import PRINTF, FLASH, STATE, TOPO
from scenarios_ip27_router_r4 import reads
from scenarios_nw06 import run_index, seq


def debug(on):
    return lambda r, a: [(STATE - FLASH, struct.pack(">I", on))]


def table(r, kinds):
    """Six records of random bytes; `kinds` maps a record index to its type byte at +32."""
    b = bytearray(rand_bytes(r, 6 * 512))
    for i, k in kinds.items():
        b[512 * i + 0x20] = k
    return b


def decode(word):
    """0x23504: stores `word` at the record's +4, where the real routine sets flag bits."""
    def fac(rng):
        def stub(m, a):
            m.model.write(a[0] + 4, struct.pack(">I", word & 0xFFFFFFFF))
            return 0
        return stub
    return ("callrng", 2, fac)


# 0x22dcc: (blk, idx, port, peer, h, chip, mode). Register 0x600100 holds the NIC word (all ones until the Hub answers), 0x600108 the status.
def hub(name, rows, clock, polls, found, added, kind, bit28, diag, dbg, chip, note, idx=1):
    fuzz("ip27_router_h4.fn_22dcc." + name, 0x22DCC, 1, lambda r: (TOPO, idx, 2, 0x1234, 0x4A0, chip, 7),
         {0x53954: ("callrng", 4, reads(*rows)), 0x5AD4C: seq(0, clock), 0x4D61C: seq(1, polls), 0x46D68: ("call", 2, lambda m, a: found & M64),
          0x23664: ("call", 2, lambda m, a: added & M64), 0x2216C: ("call", 7, lambda m, a: diag), 0x23504: decode(0x1000_0000 if bit28 else 0x0),
          0x24008: (1, "s"), 0x5AD88: (1, "z"), 0x569CC: PRINTF, 0x57844: PRINTF},
         init=lambda r, a: [(TOPO, bytes(table(r, {idx: kind})))], patch=debug(dbg), out=[(TOPO, 3072)], ret_bits=64, noise=False, note=note)


ID = 0xAB12_3456_789A_BCDE
hub("known_nic_router_parent", [(0, ID), (0, 0x55), (0, 0x66)], [0], [0], 3, -1, 2, True, 1, 1, 0xFEDC_BA98, "a known NIC under a router parent: its port entry is linked, bit 28 gives the chip's field, the diagnostic result is reported")
hub("new_nic_hub_parent", [(0, ID), (0, 0x55), (0, 0x66)], [0], [0], -1, 4, 1, False, 0, 0, 0x1234_5670, "a NIC the lookup misses is added; a hub parent; no debug lines, bit 28 clear, diagnostic 0")
hub("zero_nic_adds", [(0, 0xFFFF_0000_0000_0000), (0, 0x55), (0, 0x66)], [0], [0], 9, 2, 0, True, 0, 1, 0x0F0, "a NIC of zero skips the lookup; a parent of another type is not linked", idx=2)
hub("wait_then_answer", [(0, M64), (0, M64), (0, ID), (0, 1), (0, 2)], [0, 10, 20], [0, 0], 1, -1, 2, False, 1, 1, 0xA5A5, "the NIC word is all ones twice, the clock and the link poll allow waiting, then it answers")
hub("wait_timeout", [(0, M64), (0, 0x77), (0, 0x88)], [0, 500_000_000], [0], 5, 6, 1, True, 0, 0, 0x7777, "the wait runs out: the NIC word becomes 0 and a record for NIC 0 is added")
hub("wait_link_down", [(0, M64), (0, 0x77), (0, 0x88)], [0, 1], [1], 5, 6, 2, False, 1, 1, 0x1F00, "the link poll reports a change: the wait ends with NIC 0")
hub("add_fails", [(0, ID), (0, 1), (0, 2)], [0], [0], -1, -1, 1, False, 0, 1, 0x30, "the NIC is new and the table is full: -1")
hub("first_read_fails", [(-3, ID)], [0], [0], 1, 1, 1, False, 0, 1, 0x30, "the first read fails: a text is printed, -1")
hub("second_read_fails", [(0, ID), (-5, 1)], [0], [0], 1, 1, 1, False, 0, 0, 0x30, "the status read fails")
hub("third_read_fails", [(0, ID), (0, 1), (-7, 2)], [0], [0], 1, 1, 2, True, 1, 1, 0x30, "the status read after the diagnostic fails")


# 0x22984: (blk, idx, port, peer, h, chip, mode). The NIC read (0x21f44) answers the chip's word; its bits 60 and 59:56 and the register at 0x10 shape the tail.
def nic_word(code, val):
    """0x21f44: writes `val` at its second argument."""
    def fac(rng):
        def stub(m, a):
            m.model.write(a[1], (val & M64).to_bytes(8, "big"))
            return code & M64
        return stub
    return ("callrng", 2, fac)


def router(name, nibble, code, idw, found, added, kind, chip, diag, rows, dbg, note, idx=1, port=2, h38=0, tb=(0x31, 0x42)):
    def init(r, a):
        b = table(r, {idx: kind})
        for i in {found, added}:
            if 0 <= i < 6:
                struct.pack_into(">H", b, 512 * i + 38, h38)
        return [(TOPO, bytes(b))]
    fuzz("ip27_router_h4.fn_22984." + name, 0x22984, 1, lambda r: (TOPO, idx, port, 0x1234, 0x4A0, chip, 7),
         {0x238DC: ("call", 1, lambda m, a: nibble), 0x21F44: nic_word(code, idw), 0x21EEC: ("call", 2, lambda m, a: found & M64), 0x21E14: ("call", 2, lambda m, a: added & M64),
          0x21DAC: ("call", 1, lambda m, a: tb[0] + a[0]), 0x21DE0: ("call", 1, lambda m, a: tb[1] + a[0]), 0x53954: ("callrng", 4, reads(*rows)),
          0x21828: ("call", 7, lambda m, a: diag), 0x217B0: (3, "z"), 0x24008: (1, "s"), 0x569CC: PRINTF, 0x57844: PRINTF},
         init=init, patch=debug(dbg), out=[(TOPO, 3072)], ret_bits=64, noise=False, note=note)


OK6 = [(0, 0x11 * (k + 1)) for k in range(6)]
NID = 0x1234_5678_9ABC
PORTS = sum(1 << (29 + 3 * j) for j in range(6))     # the six per-port bits of the chip word
router("long_vector", 15, 0, NID, 3, 3, 2, 0x1000, 0, OK6, 1, "a vector of 15 or more nibbles is refused with a text")
router("nic_fails", 3, -4, NID, 3, 3, 2, 0x1000, 0, OK6, 1, "the NIC read fails: -1, no text")
router("found_kind1_diag", 3, 0, 0x1000_0000_0000_0000 | NID, 3, 3, 1, (3 << 46) | PORTS | 0xA00, 1, OK6 + [(0, 0x1B2)], 1, "a known record under a hub, bit 60 set: the fault report for a hub parent, the LEDs of the router side", h38=0)
router("found_kind2_diag", 3, 0, 0x1000_0000_0000_0000 | (5 << 56) | NID, 2, 2, 2, (1 << 46) | 0x0800 | 0x3FFF_E000, 1, OK6 + [(0, 0x40)], 0, "a router parent: its two ends are printed and both port LEDs set", h38=1, port=5)
router("kind2_no_diag", 3, 0, NID, 2, 2, 2, (6 << 46) | PORTS, 0, OK6 + [(0, 0xFFFF)], 0, "no fault: only the flag bytes are set, bit 60 clear", h38=0, port=1)
router("append_new", 3, 0, NID, -1, 4, 2, (2 << 46) | 0x0800 | 0x0A49_2400, 0, OK6 + [(0, 0)], 1, "the lookup misses and the record is appended; bit 11 set so the table is read by the other flag", h38=0)
router("append_fails", 3, 0, NID, -1, -1, 2, 0x1000, 0, OK6, 1, "the lookup misses and the table is full: -1")
router("other_kind_none", 3, 0, NID, 3, 3, 1, 0, 0, OK6 + [(0, 0)], 0, "chip zero: the port is 0 and every flag byte is cleared", port=1)
router("read_fails_mid", 3, 0, NID, 3, 3, 1, 0x1000, 0, [(0, 1), (0, 2), (-6, 3)], 1, "the third port register read fails")
router("last_read_fails", 3, 0, 0x1000_0000_0000_0000 | (9 << 56) | NID, 3, 3, 2, (4 << 46) | 0x6DB6_D000, 1, OK6 + [(-3, 0x55)], 0, "the status register read fails: it counts as 0", h38=1, port=3)


# 0x3b094: (blk, a, b, port). `a` and `b` are the addresses 32 bytes into records 0 and 1; the six port entries of a record are at +64 (neighbour half, flag byte at +67).
FOUND = TOPO + 5 * 512
OUTB = TOPO + 0x1000


def steps(n, items):
    """A callee of `n` arguments: its k-th call gives items[k] = (result, value for argument 2, value for argument 3), each written where the argument is not 0 (the last item repeats)."""
    def fac(rng):
        st = [None, 0]

        def stub(m, a):
            ret, w2, w3 = items[min(run_index(m, st), len(items) - 1)]
            if w2 is not None and a[2]:
                m.model.write(a[2], struct.pack(">Q", w2))
            if w3 is not None and a[3]:
                m.model.write(a[3], struct.pack(">Q", w3))
            return ret & M64
        return stub
    return ("callrng", n, fac)


def records(r, recs):
    """Six records of random bytes; `recs` maps an index to a dict: type (+32), w36 (+36), h38 (+38) and ents, six (neighbour, flag byte) pairs."""
    b = bytearray(rand_bytes(r, 6 * 512))
    for i, d in recs.items():
        o = 512 * i
        b[o + 32] = d.get("type", 1)
        struct.pack_into(">I", b, o + 36, d.get("w36", 0))
        struct.pack_into(">H", b, o + 38, d.get("h38", 0))
        for k, (n, fl) in enumerate(d.get("ents", [(-1, 0)] * 6)):
            struct.pack_into(">h", b, o + 64 + 16 * k, n)
            b[o + 67 + 16 * k] = fl
    return bytes(b)


NONE = [(-1, 0)] * 6
HUB = {"type": 1}


def connect(name, recs, node, part, note, port=2):
    fuzz("ip27_router_h4.fn_3b094." + name, 0x3B094, 1, lambda r: (TOPO, TOPO + 32, TOPO + 512 + 32, port),
         {0x3BA14: steps(4, node), 0x3AE4C: steps(6, part)},
         init=lambda r, a: [(TOPO, records(r, recs)), (OUTB, bytes(256))], out=[(TOPO, 3072), (OUTB, 256)], ret_bits=64, noise=False, note=note)


MARK = [(-1, 0), (-1, 2)] + [(-1, 0)] * 4      # port 2's flag byte (entry 1) has bit 1: the written entry is marked
HIT = (0, FOUND, OUTB)
connect("b_hub_found_then_a_hub", {0: dict(HUB, ents=[(4, 0)] + MARK[1:]), 1: dict(HUB, ents=[(2, 0)] + NONE[1:]), 2: HUB, 4: HUB, 5: HUB}, [HIT, HIT], [(0, FOUND, OUTB)],
        "a hub behind b's first port is found: the entry is stored for a's hub and marked")
connect("b_skipped_partition_then_hit", {0: dict(HUB, ents=[(4, 0)] + MARK[1:]), 1: dict(HUB, ents=[(2, 2), (3, 0)] + NONE[2:]), 2: HUB, 3: {"type": 2, "h38": 0, "ents": NONE}, 4: HUB, 5: HUB},
        [(7, 1, OUTB), (7, 1, OUTB)], [(0, FOUND, OUTB), (0, FOUND, OUTB)], "b's ports are skipped or lead nowhere, the partition table answers; a's hub is not found so the partition entry is stored")
connect("partition_has_it", {0: dict(HUB, ents=[(4, 0)] + NONE[1:]), 1: dict(HUB, ents=[(2, 0x2)] + NONE[1:]), 2: HUB, 4: HUB, 5: HUB}, [(7, 1, OUTB)], [(-3, FOUND, OUTB)],
        "no router in b's hubs and the partition table already has one: -1")
connect("b_router_inner_hit", {0: dict(HUB, ents=[(4, 0)] + MARK[1:]), 1: {"type": 1, "h38": 1, "ents": [(3, 0)] + NONE[1:]}, 3: {"type": 2, "h38": 0, "ents": [(-1, 0), (2, 0), (4, 0), (-1, 0), (-1, 0), (-1, 0)]},
                              2: {"type": 1, "w36": 0x8000_0000}, 4: HUB, 5: HUB}, [(5, 1, OUTB), (0, FOUND, OUTB), (0, FOUND, OUTB)], [(0, FOUND, OUTB)],
        "b's flag bit 0 and a router behind its port: the router's hubs are scanned (one with bit 31 passed over) until one is found")
connect("a_router_inner", {0: {"type": 2, "h38": 1, "ents": [(3, 0)] + MARK[1:]}, 1: dict(HUB, ents=[(-1, 0)] * 6), 3: {"type": 2, "h38": 0, "ents": [(-1, 0), (2, 0), (4, 0), (-1, 0), (-1, 0), (-1, 0)]},
                           2: {"type": 1, "w36": 0x8000_0000}, 4: HUB, 5: HUB}, [(0, 1, OUTB)], [(0, FOUND, OUTB), (0, FOUND, OUTB)],
        "a's port leads to a router with a's flag bit 0: its hubs are scanned (one with bit 31 passed over), the found one is stored and marked")
connect("a_partition_path", {0: dict(HUB, ents=[(2, 2)] + MARK[1:]), 1: dict(HUB, ents=NONE), 2: {"type": 1, "h38": 1, "ents": NONE}, 5: HUB},
        [(7, 1, OUTB)], [(0, FOUND, OUTB), (0, FOUND, OUTB), (0, FOUND, TOPO + 0x1800), (0, FOUND, OUTB), (0, FOUND, OUTB)],
        "a flagged port whose board has bit 0: two partition lookups store the router entries, then the final lookup")
connect("a_partition_path_misses", {0: dict(HUB, ents=[(2, 2), (3, 2)] + NONE[2:]), 1: dict(HUB, ents=NONE), 2: {"type": 1, "h38": 1, "ents": NONE}, 3: {"type": 1, "h38": 1, "ents": NONE}, 5: HUB},
        [(7, 1, OUTB)], [(0, FOUND, OUTB), (-1, None, None), (0, FOUND, 0), (0, FOUND, OUTB), (0, 0, OUTB), (0, FOUND, OUTB), (0, FOUND, OUTB)],
        "the partition lookups for a flagged port fail or find nothing: nothing stored, then the final lookup", port=1)
connect("flagged_without_partition", {0: dict(HUB, ents=[(2, 2)] + NONE[1:]), 1: dict(HUB, ents=NONE), 2: {"type": 1, "h38": 0, "ents": NONE}, 5: HUB}, [(7, 1, OUTB)], [(0, FOUND, OUTB)],
        "a flagged port whose board lacks bit 0 is passed over")
connect("nothing_final_fails", {0: dict(HUB, ents=NONE), 1: dict(HUB, ents=NONE), 5: HUB}, [(7, 1, OUTB)], [(0, FOUND, OUTB), (5, FOUND, OUTB)], "no hub behind a: the final lookup answers non-zero, -1")
connect("nothing_final_stores", {0: dict(HUB, ents=MARK), 1: dict(HUB, ents=NONE), 5: HUB}, [(7, 1, OUTB)], [(0, FOUND, OUTB), (0, FOUND, OUTB)], "no hub behind a: the final lookup stores the entry and marks it")
connect("hub_passed_over", {0: dict(HUB, ents=[(4, 0)] + NONE[1:]), 1: dict(HUB, ents=NONE), 4: {"type": 1, "w36": 0x8000_0000}, 5: HUB}, [(7, 1, OUTB)], [(0, FOUND, OUTB)],
        "a's hub with bit 31 is passed over and not counted: the final lookup runs")
connect("hub_with_board_bit", {0: dict(HUB, ents=[(4, 0)] + MARK[1:]), 1: dict(HUB, ents=NONE), 4: {"type": 1, "h38": 1, "ents": NONE}, 5: HUB}, [(0, 1, OUTB)], [(0, FOUND, OUTB)],
        "an unflagged port whose board has bit 0 is handled like any other")
connect("a_router_inner_unmarked", {0: {"type": 2, "h38": 1, "ents": [(3, 0)] + MARK[1:]}, 1: dict(HUB, ents=NONE), 3: {"type": 2, "h38": 0, "ents": [(-1, 0), (-1, 0), (4, 0), (-1, 0), (-1, 0), (-1, 0)]},
                              4: HUB, 5: HUB}, [(0, 1, OUTB)], [(0, FOUND, OUTB)], "as above for a port whose flag byte lacks bit 1: the entry is stored but not marked", port=1)
