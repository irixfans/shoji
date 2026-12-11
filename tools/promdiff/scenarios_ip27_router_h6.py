"""Scenarios for package ip27-router-h6: the router dimension numbering walk (0x204d4). The queue, bitmap and walk-mark routines run as code; the printers, the
link-nibble verdict, the port-mask check and the error report are stubs."""
import struct

from fuzz import fuzz
from scenarios_bd import FLASH, PRINTF, TOPO, VERBOSE
from scenarios_nw06 import pick, seq

PT = TOPO + 0x1000      # the plain port codes (bytes 1 to 6 are read) and, 0x20 on, the metarouter's
MP = PT + 0x20
REAL = (0x20178, 0x20150, 0x2013C, 0x200FC, 0x20070, 0x200AC)    # the walk-mark reset, the queue routines and the bitmap test run as code


def table(recs, n):
    """`n` 512-byte records; `recs` maps an index to type, id (+34), flags (+38), hub (+48), links {port: record} and pf {port: flag byte}; port 0 is the one at +144."""
    b = bytearray(512 * n)
    struct.pack_into(">I", b, 8, n)
    for i in range(n):
        d = recs.get(i, {})
        o = 512 * i
        b[o + 32] = d.get("type", 0)
        struct.pack_into(">h", b, o + 34, d.get("id", -1))
        struct.pack_into(">H", b, o + 38, d.get("flags", 0))
        struct.pack_into(">h", b, o + 48, d.get("hub", -1))
        for k in range(6):
            struct.pack_into(">h", b, o + 144 - 16 * k, d.get("links", {}).get(k, -1))
            b[o + 147 - 16 * k] = d.get("pf", {}).get(k, 0)
    return bytes(b)


def walk(name, recs, n, cmp=(-1,), masks=(0,), plain=(1, 2, 3, 4, 5, 6), meta=(0x40,) * 6, mask=0, verbose=1, note=""):
    """Hub 0 plugs into the router in its +48 half. `cmp` is what 0x203d8 answers in turn, `masks` what 0x1ffcc answers; `plain` and `meta` are bytes 1 to 6 of the two code tables."""
    init = lambda r, a: [(TOPO, table(recs, n)), (PT, bytes([0]) + bytes(plain)), (MP, bytes([0]) + bytes(meta))]
    fuzz("ip27_router_h6.fn_204d4." + name, 0x204D4, 1, lambda r: (TOPO, 0, PT, MP, mask),
         {0x569CC: PRINTF, 0x57844: PRINTF, 0x203D8: seq(2, list(cmp)), 0x1FFCC: seq(2, list(masks)), 0x20CA4: (4, "z")},
         init=init, out=[(TOPO, 512 * n), (PT, 0x40)], ret_bits=64, noise=False, note=note, real=REAL,
         patch=lambda r, a: [(VERBOSE - FLASH, struct.pack(">I", verbose))])


HUB = {"type": 1}


def rtr(links=None, **kw):
    return dict(type=2, links=links or {}, **kw)


# Plain routers: a hub, two routers and two more hubs; the neighbour's number is the router's xor the port's bit.
CHAIN = {0: dict(HUB, hub=1), 1: rtr({0: 2, 1: 3, 2: 4}, id=-1), 2: rtr({0: 1, 1: 5}), 3: HUB, 4: HUB, 5: HUB}
walk("plain_chain", CHAIN, 6, cmp=[-1], note="a router with a router and two hubs behind it: its number 0 is fixed, the router's is derived, the hubs count up")
walk("plain_chain_quiet", CHAIN, 6, cmp=[-1], verbose=0, note="the same with the debug print off")
walk("plain_start_numbered", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=5), 2: rtr({0: 1})}, 3, cmp=[-1], plain=[0, 3, 0, 0, 0, 0], note="a router that already has a number keeps it; the neighbour is numbered from it")
walk("plain_agree", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=3), 2: rtr({0: 1}, id=3)}, 3, cmp=[2], note="a verdict of 0 or more means the neighbour already agrees: nothing stored; its number is already used, so the walk stops")
walk("plain_nb_meta", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=3), 2: rtr({0: 1}, flags=1)}, 3, cmp=[-1], note="a plain router's metarouter neighbour takes its number")
walk("express_skipped", {0: dict(HUB, hub=1), 1: rtr({0: 2, 1: 3, 2: 4}, id=1, pf={0: 0x10, 1: 0x10}), 2: rtr({0: 1}), 3: rtr({0: 1}), 4: HUB}, 5, cmp=[-1, -1],
     note="a port with the express bit is not walked, a hub is not walked")
walk("neighbour_queued", {0: dict(HUB, hub=1), 1: rtr({0: 2, 1: 3}, id=1), 2: rtr({0: 1}, flags=0x10, id=4), 3: rtr({0: 1}, flags=0x20, id=7)}, 4, cmp=[-1, -1],
     note="a neighbour already queued (state 1) or done (state 2) is not pushed again; the state is reset by the walk start, so only the order shows")
walk("no_free_hub", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=2), 2: rtr({0: 1}, id=2)}, 3, cmp=[1], note="two routers with one number: bit_clear says no, -1")
walk("start_not_router", {0: dict(HUB, hub=1), 1: HUB}, 2, note="the start record is not a router: the first text, -1")
walk("port_mask", CHAIN, 6, cmp=[-1], masks=[0x24], note="a router whose port mask is wrong: the report and -1")
walk("port_mask_second", CHAIN, 6, cmp=[-1], masks=[0, 5], note="the second router fails the mask")
# Metarouters: ports with code bit 6 take the lowest free number.
META = {0: dict(HUB, hub=1), 1: rtr({0: 2, 1: 3, 3: 4}, id=2, flags=1), 2: rtr({0: 1}), 3: rtr({0: 1}, flags=1), 4: HUB}
walk("meta_numbers", META, 5, cmp=[3, 1, -1, -1], mask=0b10101, note="a metarouter: the ports it links take codes from 0x203d8 and then the free numbers of the mask, 3 and 5 on, the neighbours get theirs")
walk("meta_quiet", META, 5, cmp=[3, 1, -1, -1], mask=0b10101, verbose=0, note="the same with the debug print off")
walk("meta_negative_code", META, 5, cmp=[-1, 1, 2, -1], mask=0xFFF0, note="a negative code leaves the port byte alone")
walk("meta_to_plain", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=0x31, flags=1), 2: rtr({0: 1})}, 3, cmp=[2, -1], meta=[0x40, 0x40, 0x40, 0x40, 0x40, 0x45], mask=0, note="a metarouter's plain neighbour: the number from the port code and its level")
walk("meta_to_meta", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=9, flags=1), 2: rtr({0: 1}, flags=1)}, 3, cmp=[4, -1], mask=0, note="two metarouters: the neighbour's number is the router's xor the port code's bit")
walk("meta_not_flagged", {0: dict(HUB, hub=1), 1: rtr({0: 2, 1: 3}, id=9, flags=1), 2: rtr({0: 1}), 3: HUB}, 4, cmp=[1, -1], meta=[0x00, 0x40, 0x40, 0x00, 0x00, 0x00], mask=0x3, note="ports without the code bit and a hub port are passed over")
walk("meta_negative_mask", META, 5, cmp=[15, 1, -1, -1], mask=0xFFFF0000, note="a verdict of 15 sets bit 15, which sign-extends the mask")
walk("plain_high_bit", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=0), 2: rtr({0: 1})}, 3, cmp=[-1], plain=[1, 2, 3, 4, 5, 15], note="a new number with bit 15 set: the print shows it sign-extended")
walk("meta_to_plain_wrap", {0: dict(HUB, hub=1), 1: rtr({0: 2}, id=0x7FF5, flags=1), 2: rtr({0: 1})}, 3, cmp=[-1], meta=[0, 0, 0, 0, 0, 0x0F], note="a metarouter's plain neighbour: the number's level part carries into bit 15")


def random_walk(r, a):
    """A table of three to seven records with random kinds, numbers, states, links and port codes, built from the scenario's seed."""
    n = r.randrange(3, 8)
    recs = {0: dict(HUB, hub=r.randrange(1, n))}
    for i in range(1, n):
        kind = r.choice((2, 2, 2, 1, 0))
        recs[i] = dict(type=kind, id=r.choice((-1, 0, 1, 2, 5, 40)), flags=r.choice((0, 0, 1, 1, 0x10, 0x11, 0x20, 0x21)),
                       links={k: r.randrange(-1, n) for k in range(6) if r.randrange(3)}, pf={k: r.choice((0, 0, 0x10, 0x40)) for k in range(6)})
    recs[recs[0]["hub"]]["type"] = 2
    return [(TOPO, table(recs, n)), (PT, bytes([0]) + bytes(r.randrange(0, 16) for _ in range(6))),
            (MP, bytes([0]) + bytes(r.choice((0x00, 0x40, 0x40, 0x41, 0x4F)) for _ in range(6)))]


for i in range(8):
    fuzz("ip27_router_h6.fn_204d4.random%d" % i, 0x204D4, 1, lambda r: (TOPO, 0, PT, MP, r.choice((0, 0x5, 0x11, 0xA0, 0x7F))),
         {0x569CC: PRINTF, 0x57844: PRINTF, 0x203D8: pick(2, [-1, -1, -1, 0, 1, 2, 5, 15]), 0x1FFCC: pick(2, [0, 0, 0, 0, 0x21]), 0x20CA4: (4, "z")},
         init=random_walk, out=[(TOPO, 512 * 7), (PT, 0x40)], ret_bits=64, noise=False, real=REAL, budget=400000,
         patch=lambda r, a: [(VERBOSE - FLASH, struct.pack(">I", r.choice((0, 1, 1))))], note="a table drawn from the seed: random kinds, numbers, states, links and codes")
