"""Package ip35-router2-h6 of the IP35 PROM rebuild: the router configuration check (0x58eac) and the link pass (0x59f20) in
ip35/prom/src/router.rs.

The Rust retires fewer instructions than SGI's, so these scenarios do not require the same count. Every callee is a stub; one
that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000
POOL = 0xC0000000_1FC6EFA8
MAGIC = 0x1234_5678_9ABC_DEF0
TBL = BUF + 0x20000
TBL_RAM = [(TBL, TBL + 0x8000)]
NODE = 5
PRINT = {24264: 2, 24328: 0, 24456: 0}      # arguments after the format, by pool offset


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def block(n):
    return KSEG + (n << 33)


def hub_block(n, magic=True, region=0, chain=(), first=True):
    """The configuration block of node n: the header's offset, its magic, the chain of record kinds and the region word."""
    b = block(n)
    init = [(b + 0x2048, dword(0x4000)), (b + 0x4000, dword(MAGIC if magic else MAGIC ^ 1)),
            (b + 0x4014, word(0x6000 if chain and first else 0)), (b + 0x8000, dword(region))]
    for k, kind in enumerate(chain):
        rec = bytearray(0x40)
        rec[0:4] = word(0x6000 + 0x100 * (k + 1) if k + 1 < len(chain) else 0)
        rec[5] = kind
        init.append((b + 0x6000 + 0x100 * k, bytes(rec)))
    return init


def chain_rec(n, k):
    return block(n) + 0x6000 + 0x100 * k


HUBS = [1, 2, 3]
NEG = (KSEG + 0x8000 - (1 << 33)) & M64        # where the region word of hub -1 would be read
HUB_RAM = [(block(n), block(n) + 0x10000) for n in HUBS] + [(NEG, NEG + 0x10)]


def table(count, w20, recs):
    """Table bytes: header fields, then records {index: dict(type, hub, flags, node, ports=[(slot, far)], extra={offset: bytes})}."""
    t = bytearray(0x4000)
    t[8:12] = word(count)
    t[20:24] = word(w20)
    t[0x28] = NODE
    for i, r in recs.items():
        o = i << 10
        t[o + 32] = r.get("type", 0)
        t[o + 34:o + 36] = half(r.get("hub", 0))
        t[o + 36:o + 40] = word(r.get("flags", 0))
        t[o + 40] = r.get("node", NODE)
        if "key" in r:
            t[o + 40:o + 48] = struct.pack(">Q", r["key"])
        if "kind_node" in r:
            t[o + 0xC1] = r["kind_node"]
        for j in range(8):
            t[o + 64 + 16 * j:o + 66 + 16 * j] = half(0xFFFF)
        for j, far in r.get("ports", []):
            t[o + 64 + 16 * j:o + 66 + 16 * j] = half(far)
    return bytes(t)


def view_print(m, a):
    return a[:1 + PRINT.get(a[0] - POOL, 0)] if (a[0] - POOL) in PRINT else a[:1]


# ---- 0x58eac: the router configuration check
REGION = BUF + 0x3000


def check(tag, code, recs, count=None, w20=2, region=0, hubs=(), hits=(), status=0, note=""):
    count = len(recs) if count is None else count
    init = [(TBL, table(count, w20, recs)), (GP - 32648, dword(KSEG + 0x8000)), (GP - 32624, dword(REGION)),
            (GP - 32024, dword(MAGIC)), (GP - 28888, dword(POOL)), (REGION, dword(region))]
    for h in hubs:
        init += h
    out = [(TBL, 0x100)] + [(block(n) + 0x6000, 0x300) for n in HUBS]

    def read_code(m, a):
        m.model.write(a[1], word(code))
        return status & M64

    add(Scenario(name="router2.check_router_config.%s" % tag, function=0x58EAC, args=(TBL,), ret_bits=0, ram=RAM + TBL_RAM + HUB_RAM,
                 regs={"gp": GP}, init=init, out=[(REGION, 8)],
                 stubs={0x6B5D0: Stub(ret=0x31, args=0), 0x44BA4: Stub(ret=read_code, args=2, view=lambda m, a: a[:1]),
                        0x44B34: Stub(ret=lambda m, a: a[0], args=2), 0x5F778: Stub(ret=lambda m, a: int(a[0] in hits), args=2),
                        0x680CC: Stub(ret=0, args=3, view=view_print), 0x67D4C: Stub(ret=0, args=4),
                        0x3AD4: Stub(ret=0x77, args=0), 0x68D20: Stub(ret=0, args=2), 0x68AD8: Stub(ret=0, args=2),
                        0x65670: Stub(ret=0, args=1)},
                 note=note))


H1 = dict(type=1, hub=1, node=NODE)
check("read_fails", 0x37, {}, status=-5, note="a failed controller id read is printed with its status and ends the check")
check("empty_table", 0x37, {}, count=0, w20=1, note="no records: code 0x37 lists routers only when the count is 2 or more")
check("empty_table_many", 0x37, {}, count=0, w20=3, note="code 0x37 with 3 routers wanted: the second loop has no records")
check("hub_found_listed", 0x38, {1: H1, 2: dict(H1, hub=2), 3: dict(type=1, hub=3, node=NODE)}, count=4, w20=5, hits=(chain_rec(1, 1),),
      hubs=[hub_block(1, chain=(0x10, 0x20, 0x30)), hub_block(2, chain=(1,)), hub_block(3)],
      note="a hub whose second chain entry has the kind 0x2f ends the search; 5 routers and code 0x38 list the routers")
check("hub_found_few", 0x38, {1: H1}, count=2, w20=4, hits=(chain_rec(1, 0),), hubs=[hub_block(1, chain=(7,))],
      note="a hit with only 4 routers: nothing is listed")
check("hub_not_found", 0x37, {1: H1, 2: dict(H1, hub=2)}, count=3, w20=2, hubs=[hub_block(1, chain=(5, 6)), hub_block(2, chain=(7,))],
      note="chains without the kind end at their last entry; code 0x37 lists with 2 routers; the router records are listed")
check("hub_second_chain", 0x39, {1: H1, 2: dict(H1, hub=2)}, count=3, w20=2, region=0x8000, hits=(chain_rec(2, 2),),
      hubs=[hub_block(1, chain=(5, 6)), hub_block(2, chain=(7, 8, 9))],
      note="a hit in the third entry of the second hub; the region word 0x8000 lists, code 0x39 prints the names")
check("bad_magic", 0x51, {1: H1, 2: dict(H1, hub=2, node=9)}, count=3, w20=1, hubs=[hub_block(1, magic=False, chain=(5,)), hub_block(2)],
      note="a block with the wrong magic is reported and skipped; code 0x51 lists one router")
check("skips", 0x51, {1: dict(H1, flags=0x10000000), 2: dict(H1, hub=2, flags=0x80000000), 3: dict(H1, hub=3, node=9),
                      4: dict(type=1, hub=0xFFFF, node=NODE), 5: dict(type=2, hub=1), 6: dict(H1, hub=1, flags=0x40)},
      count=7, w20=0, hubs=[hub_block(1, region=0xC000, chain=(5,)), hub_block(2, chain=(5,)), hub_block(3, chain=(5,))],
      note="records that are not usable hubs are skipped in the first loop; code 0x51 with no routers lists nothing")
check("hub_region_skip", 0x51, {1: H1}, count=2, w20=3, hubs=[hub_block(1, region=0xC000, chain=(5,))],
      note="a hub whose region word is 0xc000 is skipped; code 0x51 lists with routers")
check("other_code", 0x44, {1: H1}, count=2, w20=9, hubs=[hub_block(1, chain=(5,))], note="an id that sets no flag: the region word 0x8000 is needed", region=0)
check("other_code_region", 0x44, {1: H1}, count=2, w20=2, region=0x8000, hubs=[hub_block(1, chain=())], note="an id that sets no flag, the region word 0x8000 lists routers")
check("list_skipped_records", 0x39, {1: dict(type=1, hub=1, node=NODE), 2: dict(type=1, hub=2, node=NODE, flags=0x10000000),
                                      3: dict(type=1, hub=3, node=9), 4: dict(type=2, node=NODE)},
      count=5, w20=2, region=0x8000, hubs=[hub_block(1), hub_block(2), hub_block(3)],
      note="the listing skips records of another kind, with bit 28 or of another node")

check("found_not_listed", 0x39, {1: H1}, count=2, w20=9, hits=(chain_rec(1, 0),), hubs=[hub_block(1, chain=(7,))],
      note="a hit with code 0x39 and no region word: the routers are not listed whatever their count")
check("one_router_listed", 0x51, {1: H1}, count=1, w20=1, region=0x8000, hubs=[hub_block(1)],
      note="code 0x51 with the region word and one router wanted; the table's record count 1 leaves nothing to list")
check("no_router_region", 0x51, {1: H1}, count=2, w20=0, region=0x8000, hubs=[hub_block(1)], note="code 0x51 with the region word but no router: nothing wanted")


# ---- 0x59f20: the link pass
FOUND = BUF + 0x3100


def link(tag, recs, count=None, node=NODE, hubs=(), ready=(), fresh=(), note=""):
    """`ready`: router record addresses whose hubs-ready check answers nonzero; `fresh`: answers of 0x51a98 in call order."""
    count = len(recs) if count is None else count
    init = [(TBL, table(count, 0, recs)), (FOUND, bytes(0x40))] + [x for h in hubs for x in h]

    def find(m, a):
        n = m.state.get("fresh", 0)          # the count lives in the run, so each of the two runs starts at the first answer
        m.state["fresh"] = n + 1
        r = fresh[n] if n < len(fresh) else 1
        m.model.write(a[2], dword(FOUND))
        return r

    add(Scenario(name="router2.link_pass.%s" % tag, function=0x59F20, args=(TBL, node), ram=RAM + TBL_RAM + HUB_RAM, init=init,
                 out=[(FOUND, 0x40)] + [(block(n) + 0x6000, 0x300) for n in HUBS],
                 stubs={0x52188: Stub(ret=lambda m, a: int(a[1] - 32 in ready), args=3), 0x518C8: Stub(ret=0, args=2),
                        0x51BFC: Stub(ret=0, args=2), 0x51BA8: Stub(ret=0, args=1),
                        0x51A98: Stub(ret=find, args=4, view=lambda m, a: (a[0], a[1], a[3]))},
                 note=note))


R = lambda **kw: dict(type=2, kind_node=NODE, **kw)
HUBREC = dict(type=1, node=NODE)
link("empty", {}, count=0, note="no records: only the link walk runs")
link("hubs", {0: dict(HUBREC, hub=1), 1: dict(HUBREC, hub=2), 2: dict(HUBREC, hub=3, node=9), 3: dict(HUBREC, hub=1, flags=0x80000000),
              4: dict(type=0)},
     hubs=[hub_block(1, chain=(0x11, 5, 0x11)), hub_block(2, chain=(5, 0x11)), hub_block(3, chain=(0x11,))],
     note="chain entries of kind 0x11 of the node's hubs get units, last module and the node byte; other nodes and flagged hubs are skipped")
link("hub_empty_chain", {0: dict(HUBREC, hub=1)}, hubs=[hub_block(1)], note="a hub with an empty chain")
link("router_flag_set", {0: R(flags=0x1)}, note="a router record with bit 0 of the halfword at +38 set is skipped")
link("router_not_ready", {0: R(flags=0x0, ports=[(0, 1)]), 1: dict(HUBREC, hub=1)}, ready=(TBL,),
     note="a router whose hubs are not all ready is skipped")
link("router_other_node", {0: dict(R(flags=0x0, ports=[(0, 1), (1, 2)]), kind_node=9), 1: dict(HUBREC), 2: dict(HUBREC)},
     note="a router of another node is skipped")
PORTS = [(0, 1), (1, 0xFFFF), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6), (7, 7)]
LINKED = {0: R(flags=0x0, key=0x5555AAAA_0F0F0F0F, ports=PORTS), 1: dict(HUBREC, hub=1), 2: dict(HUBREC, hub=2),
          3: dict(HUBREC, hub=3, flags=0x80000000), 4: dict(type=2, hub=4), 5: dict(HUBREC, hub=5, node=9), 6: dict(HUBREC, hub=6),
          7: dict(HUBREC, hub=7)}
link("router_links", LINKED, fresh=[0, 1], note="the first usable hub is passed over; the second gets its record's bit 2 set, the third finds none")
link("router_links_all_fail", LINKED, fresh=[1, 1], note="the record lookup fails for every later hub")
link("router_one_link", {0: R(flags=0x0, key=7, ports=[(3, 1)]), 1: dict(HUBREC, hub=1)}, fresh=[0], note="a single usable hub: the lookup never runs")
link("router_no_links", {0: R(flags=0x0, key=7)}, note="a router with all eight link slots unused")
