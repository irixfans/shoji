"""Seeded scenarios for 0x3e824, 0x451ac, 0x4b1e8, 0x4c81c, 0x4cfa8 and 0x4ed34.

The two register routines run on random device reads. The record-table routines get a table of 512-byte records in RAM and
scripted callees, one scenario per branch: the exclusion marks and cut links, the NASID refresh, the node group check and
the module number vote."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_nw05 import seq

NEG1 = M64
BLK = FZ + 0x4000
OTHER = FZ + 0x8000
MACHINE = 0x9000_0000_1000_0090
HEADLESS = 0x1_0000
EXCLUDED = 0x1000_0000


def table(r, base, recs, count=None):
    """`recs` is a list of dicts: kind, flags (word at +36), nasid (+34), key (+64), module (+44), links (up to six (target, bits))."""
    out = [(base, rand_bytes(r, 512 * 6)), (base + 8, struct.pack(">i", len(recs) if count is None else count))]
    for i, d in enumerate(recs):
        e = base + 512 * i
        out.append((e + 32, bytes([d.get("kind", 1)])))
        out.append((e + 36, struct.pack(">I", d.get("flags", 0))))
        if "nasid" in d:
            out.append((e + 34, struct.pack(">h", d["nasid"])))
            out.append((e + 36, struct.pack(">I", d.get("flags", 0))))
        if "key" in d:
            out.append((e + 64, struct.pack(">Q", d["key"])))
        if "module" in d:
            out.append((e + 44, bytes([d["module"]])))
        for p, (to, bits) in enumerate(d.get("links", ())):
            out.append((e + 64 + 16 * p, struct.pack(">h", to)))
            out.append((e + 67 + 16 * p, bytes([bits])))
    return out


# ---- 0x3e824: the second IOC3 UART's set-up ----
for i, base in enumerate((0x9200_0000_0000_0000, 0x9200_0008_0860_0000, 0x9200_0003_0000_0000)):
    fuzz("ip27unkh1.fn_3e824.program_ioc3_uart_b.%d" % i, 0x3E824, 1, lambda r, b=base: (b,), {}, ret_bits=0, noise=False,
         note="the divisor, line and FIFO writes, then three reads of the other UART's registers")

# ---- 0x451ac: clear a node's request buffers ----
for i, nasid in enumerate((0, 1, 0x7F, 0x1FF)):
    fuzz("ip27unkh1.fn_451ac.clear_io_request_buffers.%d" % i, 0x451AC, 1, lambda r, n=nasid: (n,), {}, ret_bits=0, noise=False,
         note="sixty doubleword stores in entry order on the node's window")


# ---- 0x4b1e8: exclusion marks and cut links ----
def isolate(tag, recs, machine, note, count=None):
    fuzz("ip27unkh1.fn_4b1e8.isolate_excluded_entries." + tag, 0x4B1E8, 1, lambda r: (BLK,), {},
         init=lambda r, a: table(r, BLK, recs, count), dev=lambda r, a: {MACHINE: machine}, ret_bits=64, out=[(BLK, 512 * 6)],
         noise=False, note=note)


isolate("empty", [], 1, "no entries: nothing is touched", count=0)
isolate("hubs_old", [dict(flags=0), dict(flags=EXCLUDED), dict(flags=EXCLUDED | HEADLESS)], 0,
        "hubs: byte +40 follows bit 28; a machine word of zero leaves halfword +48 alone")
isolate("hubs_new", [dict(flags=0), dict(flags=EXCLUDED)], 5, "a non-zero machine word sets halfword +48 of each hub to -1")
isolate("router_excluded", [dict(kind=2, flags=4, links=[(1, 0)]), dict(kind=1)], 0,
        "a router with bit 2 gets byte +161 of 255 and its links are left alone")
isolate("router_links", [dict(kind=2, flags=0, links=[(1, 0xff), (2, 0x0), (3, 0x02), (4, 0x0d), (5, 0xff), (-1, 0x55)]),
                         dict(kind=1, flags=EXCLUDED), dict(kind=1, flags=0), dict(kind=2, flags=4), dict(kind=2, flags=2),
                         dict(kind=0, flags=0xffffffff)], 1,
        "each kind of target: an excluded hub and a router with bit 2 are cut, a hub, a router and another kind are kept with bit 1 cleared, -1 is skipped")
isolate("router_other_kind", [dict(kind=3, flags=0, links=[(0, 3), (0, 0xff)]), dict(kind=2, flags=0, links=[(0, 2)])], 0,
        "an entry of a kind that is neither 1 nor 2 is handled as a router")
isolate("mixed", [dict(kind=1, flags=EXCLUDED), dict(kind=2, flags=1, links=[(0, 1), (2, 1), (3, 0)]), dict(kind=1, flags=HEADLESS),
                  dict(kind=2, flags=4)], 7, "a small machine of both kinds")


# ---- 0x4c81c: refresh each hub's NASID ----
def refresh(tag, recs, others, finds, routes, reads, note, same=False, count=None):
    def read_stub(r):
        key = object()

        def run(m, args):
            k = m.state[key] = m.state.get(key, 0) + 1
            code, word = reads[min(k, len(reads)) - 1]
            m.model.write(args[3], struct.pack(">Q", word))
            return code
        return run

    fuzz("ip27unkh1.fn_4c81c.update_hub_nasids." + tag, 0x4C81C, 1, lambda r: (BLK, BLK if same else OTHER),
         {0x46D68: ("callrng", 2, lambda r: seq(finds)), 0x46B84: ("callrng", 4, lambda r: seq(routes)), 0x53954: ("callrng", 4, read_stub),
          0x57844: "printf"},
         init=lambda r, a: table(r, BLK, recs, count) + table(r, OTHER, others), ret_bits=64, out=[(BLK, 512 * 6)], noise=False, note=note)


OTH = [dict(kind=1, nasid=0x11, key=5), dict(kind=1, nasid=0x22, key=6), dict(kind=1, nasid=0x33, key=7)]
refresh("same_table", [dict(kind=1, nasid=3)], OTH, [1], [1], [(0, 0)], "the same table twice: nothing runs", same=True)
refresh("empty", [], OTH, [1], [1], [(0, 0)], "no entries", count=0)
refresh("no_hubs", [dict(kind=2), dict(kind=0)], OTH, [1], [1], [(0, 0)], "no hub entry: no callee runs")
refresh("key_found", [dict(kind=2), dict(kind=1, nasid=9, key=6)], OTH, [1], [1], [(0, 0)],
        "a keyed hub takes the NASID of the matching entry of the other table")
refresh("route_read", [dict(kind=1, nasid=9, key=0), dict(kind=1, nasid=9, key=7)], OTH, [NEG1], [4, 5], [(0, 0x1234_5678_9A00), (0, 0xFFFF_FFFF_FFFF_FFFF)],
        "no key, or no match: the NASID is bits 8 to 16 of the register word read through the route")
refresh("read_fails", [dict(kind=1, nasid=9, key=0), dict(kind=1, nasid=9, key=0)], OTH, [NEG1], [4], [(NEG1, 0x77), (3, 0x7700)],
        "a failed read leaves the NASID, a later hub still reads")
refresh("no_route", [dict(kind=1, nasid=9, key=0), dict(kind=1, nasid=9, key=0)], OTH, [NEG1], [NEG1, 6], [(0, 0x5500)],
        "no route prints the line and the answer is -1 even when the next hub reads")
refresh("lookup_misses", [dict(kind=1, nasid=9, key=99)], OTH, [NEG1], [NEG1], [(0, 0)], "a key with no match and no route")


# ---- 0x4cfa8: the node group check ----
def hubs(*nasids, **kw):
    return [dict(kind=1, nasid=n, flags=kw.get("flags", 0)) for n in nasids]


def groups(tag, recs, note, names=(0,), slots=(0x15,), count=None):
    fuzz("ip27unkh1.fn_4cfa8.check_node_groups." + tag, 0x4CFA8, 1, lambda r: (BLK,),
         {0x58438: (2, "z"), 0x46DC0: ("callrng", 1, lambda r: seq(list(names))), 0x5485C: ("callrng", 1, lambda r: seq(list(slots))),
          0x57844: "printf", 0x5340: (3, "z")},
         init=lambda r, a: table(r, BLK, recs, count), ret_bits=0, out=[(BLK, 512 * 6)], noise=False, note=note)


groups("empty", [], "no entries: nothing printed", count=0)
groups("whole_groups", hubs(*range(8)) + hubs(*range(24, 32)), "a whole low half and a whole high half: no report")
groups("whole_high", hubs(*range(8, 16)) + [dict(kind=2, nasid=3)], "a whole high half and a router entry that is not counted")
groups("low_partial", hubs(0, 1, 2), "a low half with three hubs: range 0 to 7")
groups("high_partial", hubs(8, 9), "an empty low half and a high half with two: range 8 to 15")
groups("both_partial", hubs(0, 9, 255, 16, 17, 18, 19, 20, 21, 22, 23), "both halves partial and a later group whole")
groups("low_whole_high_partial", hubs(*range(8)) + hubs(9), "a whole low half and a partial high half: range 8 to 15")
groups("high_whole_low_partial", hubs(*range(8, 16)) + hubs(3), "a whole high half and a partial low half: range 0 to 15")
groups("headless_named", hubs(*range(8)) + [dict(kind=1, nasid=40, flags=HEADLESS)] + hubs(*range(8, 16)),
       "a hub without a processor is named and the machine stops, though every group is whole", names=(0xC000_0000_1FC6_5FE8,))
groups("headless_unnamed", [dict(kind=1, nasid=2, flags=HEADLESS | EXCLUDED), dict(kind=1, nasid=3, flags=HEADLESS)] + hubs(*range(4, 8)),
       "two headless hubs, the first has no name, the second has", names=(0, 0xC000_0000_1FC6_0000), slots=(0x1F, 0x23))


# ---- 0x4ed34: vote for a module number ----
def vote(tag, listed, recs, found, note):
    def lister(r):
        def run(m, args):
            m.model.write(args[2], b"".join(struct.pack(">i", v) for v in listed))
            return 0
        return run

    def words(m, args):
        return (args[0], tuple(struct.unpack(">%di" % args[0], m.model.read(args[1], 4 * args[0]))))

    fuzz("ip27unkh1.fn_4ed34.vote_module_number." + tag, 0x4ED34, 1, lambda r: (BLK, 2),
         {0x46E08: ("callrng", 3, lister), 0x3D4B4: ("callrngview", 2, lambda r: seq(found), words)},
         init=lambda r, a: table(r, BLK, recs), ret_bits=64, noise=False, note=note)


REC = [dict(module=4), dict(module=4), dict(module=9), dict(module=4, flags=HEADLESS), dict(module=9), dict(module=7)]
vote("nothing", [-1] * 6, REC, [1], "an empty list: -1 without a vote")
vote("only_headless", [3, -1, -1, -1, -1, -1], REC, [1], "a list of one entry with bit 16 set keeps none: -1")
vote("first_wins", [0, 1, 2, -1, -1, -1], REC, [1], "the first kept entry's number wins; its comparison list is 1, 1, 0")
vote("second_wins", [2, -1, 0, 3, 5, 1], REC, [0, 1], "the second entry wins after the first fails; headless entries and holes are dropped")
vote("no_majority", [0, 2, 4, 5, -1, -1], REC, [0], "no vote ever wins: -1 after every entry has been tried")
vote("single", [5, -1, -1, -1, -1, -1], REC, [1], "one kept entry, the vote of one")
