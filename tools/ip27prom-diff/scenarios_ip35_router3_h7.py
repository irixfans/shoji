"""Package ip35-router3-h7 of the IP35 PROM rebuild: the router-to-router port connection (0x51110) in ip35/prom/src/router.rs.

Callees are stubs that log their arguments (null or not for an output pointer, never a stack pointer) and write what they are
scripted to through the output pointers. The function runs after no timed wait, so SGI's instruction count is not required.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

TBL = BUF + 0x1000
HREC = BUF + 0x7000            # hub board records: 0x100 bytes each, the halfword at +32 is 0x100 + index
SLOTS = BUF + 0x7800           # board slots: 0x200 bytes each
N = 12


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def entry(t, i, kind, bit31=False, half34=0, flag38=0, key=0, ident=0, links=()):
    """Table entry i: its rec-view is at +32; links are (index, flags) for the eight 16-byte link slots from +64."""
    o = 1024 * i
    t[o + 32] = kind
    t[o + 36:o + 40] = word(0x8000_0000 if bit31 else 0)
    t[o + 34:o + 36] = half(half34)
    t[o + 38:o + 40] = half(flag38)
    t[o + 40:o + 48] = dword(key)
    t[o + 193] = ident
    for j in range(8):
        idx, flags = links[j] if j < len(links) else (-1, 0)
        t[o + 64 + 16 * j:o + 66 + 16 * j] = half(idx)
        t[o + 67 + 16 * j] = flags


def hub_lookup(results):
    """0x51a98: results maps a halfword to (code, record index, slot index); a code 0 stores them through the pointers."""
    def f(m, a):
        code, rec, slot = results.get(a[0] & 0xFFFF, (1, 0, 0))
        if code == 0:
            if a[2]:
                m.model.write(a[2], dword(HREC + 0x100 * rec))
            if a[3]:
                m.model.write(a[3], dword(SLOTS + 0x200 * slot))
        return code
    return f


def find_script(steps):
    """0x50ec8: one (code, first, second) per call (the last repeats); first and second are record and slot indexes or None."""
    def f(m, a):
        n = m.state.get("fs", 0)
        m.state["fs"] = n + 1
        code, first, second = steps[min(n, len(steps) - 1)]
        if first is not None and a[2]:
            m.model.write(a[2], dword(HREC + 0x100 * first))
        if second is not None and a[3]:
            m.model.write(a[3], dword(SLOTS + 0x200 * second))
        return code
    return f


def case(tag, ents, lookups=None, finds=((0, 0, 0),), port=3, note=""):
    """Entry 0 is `rec`, entry 1 is `far`; `ents` maps an index to the keywords of `entry`."""
    t = bytearray(1024 * N)
    t[8:12] = word(N)
    for i, kw in ents.items():
        entry(t, i, **kw)
    t[1024 * 0 + 32 + 0xA1] = 0x81
    t[1024 * 1 + 32 + 0xA1] = 0x82
    hrec = bytearray(0x100 * 8)
    for k in range(8):
        hrec[0x100 * k + 32:0x100 * k + 34] = half(0x100 + k)
    add(Scenario(name="router3_h7.connect_router_port_to_router.%s" % tag, function=0x51110,
                 args=(TBL, TBL + 32, TBL + 1024 + 32, port), ram=RAM,
                 init=[(TBL, bytes(t)), (HREC, bytes(hrec)), (SLOTS, bytes(0x200 * 6))], out=[(SLOTS, 0x200 * 6)],
                 stubs={0x51A98: Stub(ret=hub_lookup(lookups or {}), args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1], a[2] != 0, a[3] != 0)),
                        0x50EC8: Stub(ret=find_script(list(finds)), args=6,
                                      view=lambda m, a: (a[0], a[1], a[2] != 0, a[3] != 0, a[4], a[5]))},
                 note=note))


HUB, ROUTER = 1, 2
RT = dict(kind=ROUTER, key=0x70)

# ---- the far side: a hub on a far link, one a router further on, or what 0x50ec8 finds

case("far_direct", {
    0: dict(RT, links=[(2, 0)]),
    1: dict(RT, links=[(-1, 0), (3, 2), (4, 0), (5, 0), (6, 0)]),
    2: dict(kind=HUB, half34=0x20),
    3: dict(kind=HUB, half34=0x21), 4: dict(kind=HUB, half34=0x22, bit31=True), 5: dict(kind=3), 6: dict(kind=HUB, half34=0x23),
}, lookups={0x20: (0, 1, 1), 0x23: (0, 2, 2)}, port=3,
    note="a far link of kind other, flagged, -1 or bit 31 is skipped; the first hub found ends the far search and is written on the near hub")
case("far_direct_flag", {
    0: dict(RT, links=[(2, 0), (-1, 0), (-1, 0), (-1, 0), (-1, 0)]),
    1: dict(RT, links=[(2, 0)]), 2: dict(kind=HUB, half34=0x20),
}, lookups={0x20: (0, 1, 1)}, port=1, note="the same with the near router's port-1 link flags clear: no mark")
case("far_nested", {
    0: dict(RT, flag38=1, links=[(2, 0), (3, 0)]),
    1: dict(RT, flag38=1, links=[(4, 0), (5, 0)]),
    2: dict(kind=HUB, half34=0x20), 3: dict(kind=HUB, half34=0x24),
    4: dict(kind=ROUTER, links=[(-1, 0), (6, 0), (7, 0), (8, 0), (9, 0)]),
    5: dict(kind=HUB, half34=0x25),
    6: dict(kind=HUB, bit31=True, half34=0x26), 7: dict(kind=3), 8: dict(kind=HUB, half34=0x27), 9: dict(kind=HUB, half34=0x28),
}, lookups={0x20: (0, 3, 1), 0x24: (0, 3, 2), 0x25: (1, 0, 0), 0x28: (0, 4, 3)}, port=2,
    note="a router far link is searched when far bit 0 of +6 is set: a failed lookup goes on, the first success ends the search")
case("far_nested_unflagged", {
    0: dict(RT, links=[(2, 0)]), 1: dict(RT, flag38=0, links=[(4, 0)]),
    2: dict(kind=HUB, half34=0x20), 4: dict(kind=ROUTER, links=[(5, 0)]), 5: dict(kind=HUB, half34=0x25),
}, lookups={0x20: (0, 1, 1), 0x25: (0, 2, 2)}, finds=((1, None, None),),
    note="far bit 0 clear: the router link is not searched, 0x50ec8 is asked and fails")
case("far_nothing_found", {
    0: dict(RT, links=[(2, 0)]), 1: dict(RT, links=[(3, 0), (4, 0)]),
    2: dict(kind=HUB, half34=0x20), 3: dict(kind=HUB, half34=0x21), 4: dict(kind=HUB, half34=0x22),
}, lookups={0x20: (0, 1, 1)}, finds=((1, None, None),), note="every far lookup fails: 0x50ec8 fails too and the result is -1")
case("far_by_key", {
    0: dict(RT, links=[(2, 0)]), 1: dict(RT, links=[(3, 0)]),
    2: dict(kind=HUB, half34=0x20), 3: dict(kind=HUB, half34=0x21),
}, lookups={0x20: (0, 1, 1)}, finds=((0, 2, None), (0, 0, 0)), port=4,
    note="every far lookup fails, 0x50ec8 finds a record by the far key and it is written on the near hub")

# ---- the near side: hubs of the near router, and one router further on

case("near_failed_lookup", {
    0: dict(RT, links=[(2, 0), (3, 0)]), 1: dict(RT, links=[(4, 0)]),
    2: dict(kind=HUB, half34=0x20), 3: dict(kind=HUB, half34=0x21), 4: dict(kind=HUB, half34=0x22),
}, lookups={0x22: (0, 1, 1), 0x21: (0, 2, 2)}, finds=((0, 3, 4),), port=2,
    note="a failed near lookup is remembered: the slot 0x50ec8 finds gets the record too")
case("near_failed_final_fails", {
    0: dict(RT, links=[(2, 0)]), 1: dict(RT, links=[(4, 0)]),
    2: dict(kind=HUB, half34=0x20), 4: dict(kind=HUB, half34=0x22),
}, lookups={0x22: (0, 1, 1)}, finds=((1, None, None),), note="a failed near lookup and a failed 0x50ec8: -1")
case("near_no_hub", {
    0: dict(RT, links=[(2, 0), (3, 0)]), 1: dict(RT, links=[(4, 0)]),
    2: dict(kind=HUB, half34=0x20, bit31=True), 3: dict(kind=3), 4: dict(kind=HUB, half34=0x22),
}, lookups={0x22: (0, 1, 1)}, finds=((0, 2, 3),), port=5,
    note="no near hub is counted: 0x50ec8 supplies the slot, with the port flag of the near link")
case("near_counted", {
    0: dict(RT, flag38=1, links=[(2, 0), (3, 0), (5, 0), (-1, 0)]),
    1: dict(RT, links=[(4, 0)]),
    2: dict(kind=HUB, half34=0x20), 3: dict(kind=ROUTER, links=[(6, 0), (-1, 0), (7, 0), (8, 0), (9, 0)]),
    4: dict(kind=HUB, half34=0x22),
    5: dict(kind=3),
    6: dict(kind=HUB, half34=0x30), 7: dict(kind=HUB, half34=0x31, bit31=True), 8: dict(kind=3), 9: dict(kind=HUB, half34=0x32),
}, lookups={0x22: (0, 1, 1), 0x20: (0, 2, 1), 0x30: (0, 3, 2), 0x32: (1, 0, 0)}, port=1,
    note="hubs of the near router and of a router link (bit 0 of +6 set) are written; a failure in a router link is not remembered")
case("near_router_unflagged", {
    0: dict(RT, links=[(3, 0)]), 1: dict(RT, links=[(4, 0)]),
    3: dict(kind=ROUTER, links=[(6, 0)]), 4: dict(kind=HUB, half34=0x22), 6: dict(kind=HUB, half34=0x30),
}, lookups={0x22: (0, 1, 1), 0x30: (0, 2, 2)}, finds=((0, 3, 3),), note="near bit 0 clear: a router link is not searched")

case("near_only_nested", {
    0: dict(RT, flag38=1, links=[(3, 0)]), 1: dict(RT, links=[(4, 0)]),
    3: dict(kind=ROUTER, links=[(6, 0)]), 4: dict(kind=HUB, half34=0x22), 6: dict(kind=HUB, half34=0x30),
}, lookups={0x22: (0, 1, 1), 0x30: (0, 2, 2)}, finds=((1, None, None),), port=2,
    note="a hub found only through a router link counts: no 0x50ec8 call follows")

# ---- the near links that are flagged: records found by 0x50ec8 are written for the far side


def special(tag, finds, flag38=1, link_flags=2, kind=HUB, far_flag=0):
    case("special_" + tag, {
        0: dict(RT, links=[(2, link_flags), (3, 2), (-1, 2)], flag38=far_flag), 1: dict(RT, links=[(4, 0)]),
        2: dict(kind=kind, flag38=flag38, key=0x44), 3: dict(kind=HUB, flag38=0, half34=0x30), 4: dict(kind=HUB, half34=0x22),
    }, lookups={0x22: (0, 1, 1)}, finds=finds, port=2,
        note="a flagged near link whose entry has bit 0 of +38 set asks 0x50ec8 three times; each result gates the next write")


ALLOK = ((0, 5, 5), (0, 5, 0), (0, 5, 5), (0, 5, 5))
special("all_written", ALLOK)
special("not_marked_by_flag", ALLOK, link_flags=0)
special("first_fails", ((1, None, None), (0, 6, 6)))
special("first_no_record", ((0, None, None), (0, 6, 6)))
special("no_second", ((0, 5, 5), (0, None, 0), (0, 6, 6)))
special("no_slot", ((0, 5, None), (0, 5, 0), (0, 6, 6)))
special("no_second_slot", ((0, 5, 5), (0, 5, 0), (0, 6, 6)))
special("third_fails", ((0, 5, 3), (0, 6, 0), (1, 7, 4)))
special("third_no_record", ((0, 5, 3), (0, 6, 0), (0, None, 4), (0, 7, 7)))
special("third_no_slot", ((0, 5, 3), (0, 6, 0), (0, 7, None)))
special("flag_clear", ALLOK, flag38=0)
special("far_flagged_hub", ALLOK, far_flag=1, kind=HUB)
