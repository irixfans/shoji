"""Package ip35-router2-h7 of the IP35 PROM rebuild: the fat-tree route calculation (0x5c438) in ip35/prom/src/router.rs.

The Rust retires fewer instructions than SGI's and the function runs before no timed wait, so these scenarios do not require
the same count. Both callees (the print routines) are stubs; the log keeps only the arguments each format takes.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, RAM, dword, word

POOL = 0xC0000000_1FC6EFA8
TOPO = BUF + 0x20000
TABLE = BUF + 0x30000
DBG = BUF + 0x40000
FAT_RAM = RAM + [(TOPO, TOPO + 0x8000), (TABLE, TABLE + 0x400), (DBG, DBG + 0x2000)]
PRINT = {13800: 2, 13832: 3, 13920: 4, 13960: 3, 14016: 3, 14048: 1, 14088: 1}   # arguments after the format, by pool offset


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def view_print(m, a):
    n = PRINT.get(a[0] - POOL)
    return a[:1] if n is None else a[:1 + n]


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def topology(recs, count=None, routers=0, w20=0):
    """Records {index: (type, halfword at +38, {slot: (far, byte)})} of 1024 bytes; unlisted slots lead nowhere (-1)."""
    t = bytearray(0x8000)
    t[8:12] = word(len(recs) and max(recs) + 1 if count is None else count)
    t[16:20] = word(routers)
    t[20:24] = word(w20)
    for i in range(32):
        for j in range(8):
            t[(i << 10) + 64 + 16 * j:(i << 10) + 66 + 16 * j] = half(0xFFFF)
    for i, (kind, flags, ports) in recs.items():
        o = i << 10
        t[o + 32] = kind
        t[o + 38:o + 40] = half(flags)
        for j, (far, pb) in ports.items():
            t[o + 64 + 16 * j:o + 66 + 16 * j] = half(far)
            t[o + 66 + 16 * j] = pb
    return bytes(t)


def calc(tag, recs, w20, routers=8, flag=1, count=None, note=""):
    init = [(TOPO, topology(recs, count, routers, w20)), (GP - 28872, dword(POOL)), (GP - 28856, dword(TABLE)),
            (GP - 28848, dword(DBG)), (DBG + 0x1C48, word(flag))]
    add(Scenario(name="router2.fat_tree_routes.%s" % tag, function=0x5C438, args=(TOPO,), ram=FAT_RAM, regs={"gp": GP}, init=init,
                 out=[(TOPO, 0x3000), (TABLE, 0x180), (DBG + 0x1C48, 8)],
                 stubs={0x67D4C: Stub(ret=0, args=6, view=view_print), 0x680CC: Stub(ret=0, args=6, view=view_print)}, note=note))


def tree(leaves, spines, flags_leaf=0, flags_spine=1, extra=None):
    """Records 0..leaves-1 are routers, each linked to every spine through its slots 0..; the spines, records leaves..,
    link back to each leaf through their slots 0..."""
    recs = {}
    for l in range(leaves):
        recs[l] = (2, flags_leaf, {s: (leaves + s, l) for s in range(spines)})
    for s in range(spines):
        recs[leaves + s] = (2, flags_spine, {l: (l, s) for l in range(leaves)})
    recs.update(extra or {})
    return recs


calc("no_links_wanted", {}, 0, note="no links to place: the depth fix-up of an empty table, then 0")
calc("no_records", {}, 3, count=0, note="links wanted but no record: every depth is empty, the numbering never starts, 0")
calc("two_depths", tree(4, 2), 6, routers=8,
     note="four leaf routers under two spines: the spines get depth 1, the leaves' links down are numbered, 2 depths returned")
calc("two_depths_quiet", tree(4, 2), 6, routers=8, flag=0, note="the same with the PROM's trace flag clear")
calc("too_many_routers", tree(4, 2), 6, routers=64, note="a router count too large for the bits used: 0")
calc("links_left", tree(4, 2), 9, routers=8, note="links still unplaced after seven depths: reported, 0")
calc("one_depth_tiny", tree(2, 1), 3, routers=1,
     note="one spine and a router count of 1: the bits of the count are zero, the result is the depth count")
calc("one_depth_links_left", tree(2, 1), 2, routers=1, note="a single spine with links left over")

HUB = (1, 0, {})
calc("conflict", {0: (2, 0, {0: (2, 0)}), 1: (2, 0, {0: (3, 0)}), 2: (2, 1, {}), 3: HUB}, 4,
     note="two links of one slot lead to a router of unknown depth and to a hub: the slots disagree, 0")
calc("conflict_quiet", {0: (2, 0, {0: (2, 0)}), 1: (2, 0, {0: (3, 0)}), 2: (2, 1, {}), 3: HUB}, 4, flag=0,
     note="the same with the trace flag clear")
calc("other_kinds", {0: (2, 0, {0: (2, 0), 1: (3, 0), 2: (4, 0), 3: (5, 0)}), 1: (2, 0, {0: (2, 0), 1: (3, 0), 2: (4, 0), 3: (5, 0)}),
                     2: HUB, 3: (0x10, 0, {}), 4: (0x30, 0, {}), 5: (0x20, 0, {})}, 2,
     note="neighbours of kinds 1, 0x10, 0x30 and 0x20: each class of slot value, both links of a slot agreeing")
calc("same_depth_links", {0: (2, 0, {0: (1, 0)}), 1: (2, 0, {0: (0, 0)})}, 2,
     note="routers linked to each other at depth 0: class 3 slots are numbered")
calc("double_link", {0: (2, 0, {0: (1, 0), 1: (1, 0)}), 1: (2, 1, {0: (0, 0), 1: (0, 0)})}, 2, routers=2,
     note="two links to one router: the second slot repeats the first (class 1), and takes its value when that was numbered")
calc("search_gaps", {0: (2, 0, {1: (1, 0), 2: (2, 0)}), 1: (2, 1, {}), 2: (2, 1, {})}, 4,
     note="a first slot with no link, and a hub before the router: the slot search skips both")
calc("search_gaps_hub", {0: (2, 0, {0: (2, 0), 1: (1, 0)}), 1: (2, 1, {}), 2: HUB}, 3,
     note="a first slot to a hub (not followed) then a router: the hub's value stays")
calc("link_busy", {0: (2, 0, {0: (1, 0)}), 1: (2, 2, {0: (2, 0)}), 2: (2, 1, {})}, 4,
     note="a router with bit 1 set is not a source: its links are not walked (the depth count still counts it)")

CHAIN = {0: (2, 0, {0: (1, 0), 1: (3, 0)}), 1: (2, 3, {3: (2, 5)}), 2: (2, 3, {0: (3, 0)}), 3: (2, 1, {})}
calc("chain", CHAIN, 4, note="a link through two routers with bit 1 set (depth unknown): both get depth 1, the far router too, and the second slot finds it")
calc("chain_quiet", CHAIN, 4, flag=0, note="the same with the trace flag clear")
calc("chain_known_depth", {0: (2, 0, {0: (1, 0)}), 1: (2, 2, {3: (2, 0)}), 2: (2, 0, {})}, 3,
     note="a chain router whose depth is known: no depth is written")
calc("chain_broken", {0: (2, 0, {0: (1, 0)}), 1: (2, 3, {})}, 2, note="a chain router with no link where the route leaves: reported, 0")
calc("chain_to_hub", {0: (2, 0, {0: (1, 0)}), 1: (2, 3, {3: (2, 0)}), 2: HUB}, 3, note="a chain that leads to a hub: reported, 0")
calc("chain_known_search", {0: (2, 0, {0: (1, 2), 1: (3, 0)}), 1: (2, 2, {5: (2, 4)}), 2: (2, 2, {7: (3, 0)}), 3: (2, 1, {})}, 4,
     note="the slot search follows a chain of routers whose depth is known")

# three depths with a router at depth 2 linked straight to one at depth 0
BAD = {0: (2, 0, {0: (2, 0)}), 1: (2, 0, {0: (2, 1)}), 2: (2, 1, {0: (0, 0), 1: (1, 0), 2: (3, 0)}), 3: (2, 1, {0: (2, 2), 1: (0, 0)})}
calc("bad_depth", BAD, 5, note="a router two depths above one it links to: reported, 0")
calc("bad_depth_quiet", BAD, 5, flag=0, note="the same with the trace flag clear")
calc("three_depths", {**BAD, 3: (2, 1, {0: (2, 2)})}, 4, routers=4,
     note="the same tree without the bad link: three depths, the top router's link down is numbered")
