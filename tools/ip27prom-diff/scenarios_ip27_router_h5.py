"""Seeded scenarios for package ip27-router-h5: the router port type assignment (0x21140). Every callee is a stub."""
import struct

from fuzz import fuzz, rand_bytes
from harness import M64
from scenarios_ae import sprintf_view
from scenarios_bd import FLASH, PRINTF, TOPO, VERBOSE
from scenarios_nw06 import seq

PT = TOPO + 0x1000      # the port type bytes: port n at PT + n, and the word the function sets at PT + 0x40
NONE = 0xFFFF
BAD = 0x7                # the verdict 0x203d8 gives when a router link's port code disagrees


def table(r, recs, modules):
    """Six 512-byte records of random bytes; `recs` maps an index to type, h34, h38 (+34 and +38), links {j: record}, far {j: byte}, flags {j: byte}, b162."""
    b = bytearray(rand_bytes(r, 6 * 512))
    struct.pack_into(">I", b, 20, modules)
    for i in range(6):
        d = recs.get(i, {})
        o = 512 * i
        b[o + 32] = d.get("type", 3)
        struct.pack_into(">h", b, o + 34, d.get("h34", -1))
        struct.pack_into(">H", b, o + 38, d.get("h38", 0))
        b[o + 162] = d.get("b162", 0)
        for j in range(6):
            struct.pack_into(">h", b, o + 144 - 16 * j, d.get("links", {}).get(j, -1))
            b[o + 146 - 16 * j] = d.get("far", {}).get(j, 0)
            b[o + 147 - 16 * j] = d.get("flags", {}).get(j, 0)
    return bytes(b)


def ports(name, recs, pt, verbose=1, modules=0, cmp=(0,), diff=(0,), f0=0, note="", idx=0):
    """`pt` gives the port bytes for ports 1 to 6; `cmp` the verdicts 0x203d8 answers in turn, `diff` what 0x202b4 answers, `f0` the control word."""
    init = lambda r, a: [(TOPO, table(r, recs, modules)), (PT, bytes([0]) + bytes(pt) + bytes(0x39)), (VERBOSE - FLASH, struct.pack(">I", verbose))]
    fuzz("ip27_router_h5.fn_21140." + name, 0x21140, 1, lambda r: (TOPO, idx, PT, PT + 0x40),
         {0x569CC: PRINTF, 0x581B4: ("view", 8, sprintf_view), 0x20CA4: (4, "z"), 0x203D8: seq(2, list(cmp)), 0x202B4: seq(2, list(diff)),
          0x3F80: ("call", 0, lambda m, a: f0 & M64)},
         init=init, out=[(TOPO, 3072), (PT, 0x50)], ret_bits=64, noise=False, note=note)


def rtr(links, far=None, **kw):
    """A router at slot 0 whose port j (0 first) leads to record links[j]; the far port of each is 6 - j unless `far` says."""
    far = dict(far) if far else {}
    return dict(type=2, h34=0, links=links, far={j: far.get(j, 6 - j) for j in links}, **kw)


FILL = [0x80] * 6
HUBS = {i: {"type": 1} for i in range(1, 6)}
ports("quiet_verbose", {0: rtr({})}, FILL, note="no ports linked: 0, the entry line printed")
ports("quiet_silent", {0: rtr({})}, FILL, verbose=0, note="the debug print off")
ports("hub_fills_slot", {0: rtr({5: 1}, h38=0), **HUBS}, FILL, modules=2, note="a hub on port 1: the byte becomes 0x41 and the fill is printed (record's flag bit clear)")
ports("hub_fills_slot_meta", {0: rtr({5: 1}, h38=1), **HUBS}, FILL, modules=2, note="the same under a record with the metarouter flag: the other fill text, and a hub there is an error (mask of the port)")
ports("hub_fills_silent", {0: rtr({4: 2}), **HUBS}, FILL, verbose=0, modules=2, note="the same with no debug print")
ports("hub_slot_matches", {0: rtr({5: 1}), **HUBS}, [0x41] + FILL[1:], modules=2, note="the byte already holds the type 0x41: left alone")
ports("hub_slot_clash", {0: rtr({5: 1}), **HUBS}, [0x42] + FILL[1:], modules=2, note="a fixed byte that differs: the text, -1")
ports("hub_slot_clash_silent", {0: rtr({5: 1}), **HUBS}, [0x42] + FILL[1:], verbose=0, modules=2, note="the same with the debug print off")
ports("hub_slot_other_nibble", {0: rtr({3: 1}), **HUBS}, [0x80, 0x81, 0x83, 0x85, 0x80, 0x80], modules=2, note="a byte with bit 7 and a non-zero low nibble is not filled")
ports("three_hubs", {0: rtr({0: 1, 1: 2, 2: 3}), **HUBS}, [0x41] * 6, modules=3, note="three hubs and three modules: the count error")
ports("three_hubs_small", {0: rtr({0: 1, 1: 2, 2: 3}), **HUBS}, [0x41] * 6, modules=2, note="three hubs and two modules: fine")
ports("hub_under_meta", {0: rtr({5: 1}, h38=1), **HUBS}, [0x41] + FILL[1:], modules=1, note="a hub under a metarouter: the mask of the hub ports")
ports("router_sets_code", {0: rtr({5: 1}), 1: rtr({}, h38=0, b162=0)}, FILL, cmp=[5], note="a router link: 0x203d8's verdict is stored and printed, the pair is counted")
ports("router_sets_code_silent", {0: rtr({5: 1}), 1: rtr({})}, FILL, verbose=0, cmp=[5], note="the same without the print")
ports("router_code_matches", {0: rtr({5: 1}), 1: rtr({})}, [0x05] + FILL[1:], cmp=[5], note="a low byte that already holds the verdict: nothing stored")
ports("router_code_clash", {0: rtr({5: 1}), 1: rtr({})}, [0x07] + FILL[1:], cmp=[BAD - 3], note="a verdict that differs from the stored byte: its text and 0x20ca4, then the walk goes on")
ports("router_code_negative", {0: rtr({5: 1}), 1: rtr({})}, FILL, cmp=[-1], note="a negative verdict is ignored")
ports("router_no_vector", {0: dict(rtr({5: 1}), h34=-1), 1: rtr({})}, FILL, cmp=[5], note="the record has no vector: the verdict is not asked")
ports("router_far_no_vector", {0: rtr({5: 1}), 1: dict(rtr({}), h34=-1)}, FILL, cmp=[5], note="the far router has no vector: the verdict is not asked")
ports("router_type_clash", {0: rtr({5: 1}), 1: rtr({})}, [0x41] + FILL[1:], cmp=[5], note="a fixed type byte that disagrees with the computed 0x42: -1")
ports("router_type_matches", {0: rtr({5: 1}), 1: rtr({})}, [0x42] + FILL[1:], cmp=[5], note="a fixed type byte that agrees: nothing stored")
ports("router_far_port_wrong", {0: rtr({5: 1}, far={5: 4}), 1: rtr({})}, FILL, cmp=[5], note="the far port is not this port's number: the text, 1")
ports("router_ids_differ_first", {0: rtr({5: 1}, b162=1), 1: rtr({}, b162=2)}, FILL, cmp=[5], diff=[1], note="the first mismatching pair is the one the search names: marked as seen, no flag")
ports("router_ids_differ_other", {0: rtr({5: 1}, b162=1), 1: rtr({}, b162=2)}, FILL, cmp=[5], diff=[3], note="the search names another record: both ends flagged, the type gets bit 4")
ports("router_ids_differ_twice", {0: rtr({5: 1, 4: 2}, b162=1), 1: rtr({}, b162=2), 2: rtr({}, b162=3)}, FILL, cmp=[5, 5], diff=[1, 2], modules=2,
      note="two mismatching pairs: the first is seen, the second flagged; one flagged pair is no error")
ports("router_ids_differ_report", {0: rtr({5: 1, 4: 2}, b162=1), 1: rtr({}, b162=2), 2: rtr({}, b162=3)}, FILL, cmp=[5, 5], diff=[3, 3], modules=2, f0=0,
      note="two flagged pairs and the control word's bit 59 clear: the error, 1")
ports("router_ids_differ_f0", {0: rtr({5: 1, 4: 2}, b162=1), 1: rtr({}, b162=2), 2: rtr({}, b162=3)}, FILL, cmp=[5, 5], diff=[3, 3], modules=2, f0=1 << 59,
      note="the control word's bit 59 set: no error, 0")
ports("router_ids_differ_modules", {0: rtr({5: 1}, b162=1), 1: rtr({}, b162=2)}, FILL, cmp=[5], diff=[3], modules=9, note="a flagged pair and nine modules: the error")
ports("meta_neighbour", {0: rtr({5: 1}), 1: rtr({}, h38=1)}, FILL, cmp=[5], note="a router with the metarouter flag: the byte gets 0x20, one counts")
ports("two_meta_neighbours", {0: rtr({5: 1, 4: 2}), 1: rtr({}, h38=1), 2: rtr({}, h38=1)}, FILL, cmp=[5, 5], note="two metarouter links from a plain router: the error with their mask")
ports("meta_router_many_pairs", {0: rtr({5: 1, 4: 2}, h38=1), 1: rtr({}), 2: rtr({})}, FILL, cmp=[5, 5], note="a metarouter with two plain pairs: the word is set")
ports("meta_router_one_pair", {0: rtr({5: 1}, h38=1), 1: rtr({})}, FILL, cmp=[5], note="a metarouter with one pair: the word stays")
ports("hub_and_unlinked_slots", {0: rtr({5: 1, 3: 4, 1: 5}, h38=0), 1: {"type": 0}, 4: {"type": 3}, 5: rtr({})}, [0x80, 0x45, 0x80, 0x80, 0x80, 0x80], cmp=[BAD], modules=1,
      note="records of another kind are skipped; a fixed byte under a kind 0 neighbour")
