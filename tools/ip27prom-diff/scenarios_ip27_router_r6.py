"""Seeded scenarios for package ip27-router-r6: the chip ID field write (0x240b8), the meta port count (0x3cd10), the router board lookup (0x3ba14), the neighbour ring walk (0x2326c) and the neighbour identification (0x23388). Every callee is a stub bar 0x3cb68."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM
from scenarios_bd import BUF, PRINTF, TOPO
from scenarios_ip27_router_r4 import reads
from scenarios_nw06 import run_index, seq

# 0x240b8: (handle, value). The read and the write answer in turn.
for nm, rd, wr, v in (("read_fails", -3, 0, 0x12), ("both_work", 0, 0, 0x12), ("write_fails", 0, -5, 0x34), ("write_positive", 0, 7, 0x1_2345_6789), ("zero_value", 0, 0, 0)):
    fuzz("ip27_router_r6.fn_240b8." + nm, 0x240B8, 1, lambda r, v=v: (0x4A0, v),
         {0x53954: ("callrng", 4, reads((rd, 0xABCD_EF01_2345_6789))), 0x5390C: ("callrng", 4, lambda rng, c=wr: (lambda m, a: c & M64))},
         ret_bits=64, noise=False, note="the read failing, the write failing or giving a positive code, the value shifted into bit 8 and up")


# 0x3cd10: (blk, rec, module). 0x3cbac writes the mask of matching ports at its fourth argument and answers whether there were any.
def ports(found, mask):
    def fac(rng):
        def stub(m, a):
            m.model.write(a[3], (mask & M64).to_bytes(8, "big"))
            return found
        return stub
    return ("callrng", 4, fac)


for nm, found, mask in (("none_found", 0, 0), ("found_empty_mask", 1, 0), ("one_port", 1, 0x10), ("two_ports", 1, 0x14), ("top_and_bottom", 1, 1 << 63 | 1),
                        ("all_ports", 1, 0x3F), ("top_only", 1, 1 << 63), ("not_found_with_mask", 0, 0x3)):
    fuzz("ip27_router_r6.fn_3cd10." + nm, 0x3CD10, 1, lambda r: (TOPO, r.getrandbits(64), 7), {0x3CBAC: ports(found, mask)}, real=(0x3CB68,),
         ret_bits=64, noise=False, note="no ports, none, one or several ports in the mask: 1 only for two or more")


# 0x3ba14: (nasid, slot, board_out, entry_out). The node's table at the hub window holds an offset (+0x2048) to the pointer word (+0x14).
def board(name, nasid, slot, off, w, found, entry, outs, note):
    base = NODE_RAM + (nasid << 32)

    def init(r, a):
        return [(base + 0x2048, struct.pack(">Q", off | (r.getrandbits(24) << 40))), (base + off + 0x14, struct.pack(">I", w & 0xFFFFFFFF)), (BUF, bytes(16))]
    fuzz("ip27_router_r6.fn_3ba14." + name, 0x3BA14, 1, lambda r: (nasid, slot & M64, BUF if outs[0] else 0, BUF + 8 if outs[1] else 0),
         {0x45884: ("call", 2, lambda m, a: found), 0x3AC70: ("call", 1, lambda m, a: found), 0x474A8: ("call", 3, lambda m, a: entry)},
         init=init, out=[(BUF, 16)], ret_bits=64, noise=False, note=note)


board("by_kind_both_out", 0, -1, 0x10000, 0x20000, 0x9600000000123400, 0x9600000000123500, (1, 1), "slot -1: the board of kind 0x31 and its type 9 entry, both stored")
board("by_kind_no_list", 0, -1, 0x10000, 0, 0x9600000000123400, 0x9600000000123500, (1, 1), "no board list pointer: the lookup gets 0")
board("by_kind_negative_pointer", 2, -1, 0x30000, 0xFFFFFF00, 0x9600000200000100, 0x9600000200000200, (1, 1), "a pointer word with the sign bit set, node 2")
board("by_slot_board_only", 0, 3, 0x10000, 0x20000, 0x9600000000123400, 0x9600000000123500, (1, 0), "another slot: the other lookup; only the board stored")
board("by_slot_entry_only", 2, 0, 0x20000, 0x8000, 0x9600000200123400, 0x9600000200123500, (0, 1), "only the entry stored")
board("by_slot_no_list", 0, 5, 0x10000, 0, 0x9600000000123400, 0x9600000000123500, (0, 0), "no list pointer with the other lookup, nothing to store to")
board("no_board", 0, -1, 0x10000, 0x20000, 0, 0x9600000000123500, (1, 1), "no board found: -1, nothing stored")
board("no_board_by_slot", 0, 2, 0x10000, 0x20000, 0, 0x9600000000123500, (1, 1), "no board found by slot: -1")
board("no_entry", 0, -1, 0x10000, 0x20000, 0x9600000000123400, 0, (1, 1), "a board without a type 9 entry: -1, nothing stored")

# 0x2326c: (blk, ring, flags). The ring answers empty or not in turn and hands out entries (a word, two doublewords) in turn.
RING = FZ + 0x800


def rec_bytes(r, recs):
    """Six 512-byte records of random bytes; `recs` maps an index to (state, port flag bits): the state is in bits 7:4 of the half at +38."""
    b = bytearray(rand_bytes(r, 6 * 512))
    for i, (st, flags) in recs.items():
        h = struct.unpack_from(">H", b, 512 * i + 38)[0]
        struct.pack_into(">H", b, 512 * i + 38, (h & 0xFF0F) | (st << 4))
        for k in range(6):
            b[512 * i + 0x43 + 16 * k] = (b[512 * i + 0x43 + 16 * k] & ~1) | ((flags >> k) & 1)
    return bytes(b)


def take(*items):
    """0x2321c: the k-th call writes item k (word, doubleword, doubleword) at its second argument."""
    def fac(rng):
        st = [None, 0]

        def stub(m, a):
            i, x, y = items[min(run_index(m, st), len(items) - 1)]
            m.model.write(a[1], struct.pack(">IIQQ", i & 0xFFFFFFFF, 0, x, y))
            return 0
        return stub
    return ("callrng", 2, fac)


def chain(name, empties, items, recs, note):
    fuzz("ip27_router_r6.fn_2326c." + name, 0x2326C, 1, lambda r: (TOPO, RING, r.getrandbits(64)),
         {0x23258: seq(1, empties), 0x2321C: take(*items), 0x23388: (6, "g"), 0x57844: PRINTF},
         init=lambda r, a: [(TOPO, rec_bytes(r, recs))], out=[(TOPO, 3072)], ret_bits=64, noise=False, note=note)


chain("empty_ring", [1], [(0, 0, 0)], {}, "an empty ring: nothing taken, 0 given")
chain("router_all_ports", [0, 1], [(1, 0xAAAA, 0xBBBB)], {1: (1, 0x3F)}, "a router record in state 1 with all six port flags: six identifications, the state becomes 2")
chain("router_some_ports", [0, 1], [(2, 0x1111, 0x2222)], {2: (1, 0x2A)}, "ports 2, 4 and 6 flagged")
chain("router_no_ports", [0, 1], [(0, 0x1111, 0x2222)], {0: (1, 0)}, "state 1 with no flag: only the state changes")
chain("other_state_prints", [0, 1], [(3, 0x3333, 0x4444)], {3: (2, 0x3F)}, "a record already in state 2 is printed, not walked")
chain("state_zero_prints", [0, 1], [(4, 0x5555, 0x6666)], {4: (0, 0x3F)}, "a record in state 0 is printed")
chain("two_entries", [0, 0, 1], [(1, 0x11, 0x12), (5, 0x13, 0x14)], {1: (1, 0x05), 5: (3, 0x3F)}, "a router walked, then a record printed")
chain("three_routers", [0, 0, 0, 1], [(0, 0x21, 0x22), (1, 0x23, 0x24), (2, 0x25, 0x26)], {0: (1, 0x01), 1: (1, 0x20), 2: (1, 0x3F)}, "three routers in a row")


# 0x23388: (blk, idx, port, peer, ring, flags). The chip ID read answers, its value's low nibble picks the hub, router or other path.
def chip_read(code, val):
    def fac(rng):
        def stub(m, a):
            m.model.write(a[5], (val & M64).to_bytes(8, "big"))
            return code & M64
        return stub
    return ("callrng", 6, fac)


def log_view(m, a):
    """0x228f0: the ring and the entry the caller built: its word and doublewords (the half of the first doubleword the caller does not write is not read)."""
    return (a[0], int.from_bytes(m.model.read(a[1], 4), "big"), int.from_bytes(m.model.read(a[1] + 8, 8), "big"), int.from_bytes(m.model.read(a[1] + 16, 8), "big"))


def ident(name, code, val, hub=0, router=0, state=0, note=""):
    def init(r, a):
        b = bytearray(rand_bytes(r, 6 * 512))
        if router >= 0:
            h = struct.unpack_from(">H", b, 512 * max(router, 0) + 38)[0]
            struct.pack_into(">H", b, 512 * max(router, 0) + 38, (h & 0xFF0F) | (state << 4))
        return [(TOPO, bytes(b))]
    fuzz("ip27_router_r6.fn_23388." + name, 0x23388, 1, lambda r: (TOPO, 1, 2, r.getrandbits(64), RING, r.getrandbits(64)),
         {0x46F2C: ("call", 2, lambda m, a: 0x4A0), 0x230FC: chip_read(code, val), 0x22DCC: ("call", 7, lambda m, a: hub), 0x22984: ("call", 7, lambda m, a: router),
          0x228F0: ("view", 2, log_view), 0x57844: PRINTF},
         init=init, out=[(TOPO, 3072)], ret_bits=64, noise=False, note=note)


ident("read_fails", -4, 0x1, note="the chip ID read fails: a text is printed and the code given back")
ident("hub", 0, 0x0000_1234_5678_9AB0, hub=3, note="low nibble 0: the hub routine's result is given")
ident("hub_negative", 0, 0x10, hub=-1, note="the hub routine failing: -1 given")
ident("router_new", 0, 0x1234_5678_9AB1, router=2, state=0, note="low nibble 1: a new router record (state 0) is queued on the ring and marked state 1")
ident("router_known", 0, 0x1234_5678_9AB1, router=2, state=1, note="a router record already past state 0 is not queued again")
ident("router_failed", 0, 0x1234_5678_9AB1, router=-1, note="the router routine failing: -1 given, nothing queued")
ident("router_first_record", 0, 0xF0F0_F0F0_F0F1, router=0, state=0, note="record 0, state 0")
ident("other_chip", 0, 0x1234_5678_9AB7, note="any other low nibble: printed, 0 given")
ident("other_chip_nibble_f", 0, 0xFFFF_FFFF_FFFF_FFFF, note="a nibble of 15")
