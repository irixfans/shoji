"""Package ip35-router-h8 of the IP35 PROM rebuild: the link state wait (0x44758), in ip35/prom/src/router.rs.

The Rust retires a different instruction count from SGI's, so these scenarios do not require the same count. The callees are stubs
that log their arguments (a stack address is never logged: the frames differ); the status register read is scripted per call.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


POOL = 0xC000_0000_1FC7_6FA8
TABLE = BUF + 0x2000
SHOWN = BUF + 0x6000
ID = 0x1234
UP = 1 << 13
BIT40 = 1 << 40
BIT35 = 1 << 35
# the print formats the function uses, with the arguments each takes
ARGS = {1024: 2, 1088: 0, 1092: 0, 1096: 2, 1168: 0, 1216: 2}


def print_view(m, a):
    return (a[0] - POOL,) + tuple(a[1:1 + ARGS.get(a[0] - POOL, 0)])


def banner_view(m, a):
    return (a[0] - POOL, a[1] - POOL, a[2] - POOL) + tuple(a[3:6])


def wait_case(tag, statuses, want=1, index=2, local=0, ident=ID, key=0, f0=0, shown=0, fail_at=None, note=""):
    """`statuses` are what the register read gives, one per call, the last repeated; a read number `fail_at` fails; `key` is what the
    interrupt key check gives (one value or a list per call); `f0` is the floating-point register 0 the check reads."""
    t = bytearray(0x1000)
    t[24:28] = local.to_bytes(4, "big")
    for i in range(4):
        e = 1024 * i
        t[e + 0x22:e + 0x24] = (0x8001 + i).to_bytes(2, "big")
        t[e + 0x24:e + 0x28] = (0x100 * (i + 1)).to_bytes(4, "big")
        t[e + 0x2E:e + 0x30] = (0xFFF0 + i).to_bytes(2, "big")
        t[e + 0x40:e + 0x48] = (0x0123_4567_89AB_0000 + i).to_bytes(8, "big")

    def read(m, a):
        n = m.model.calls[0x5CF3C] - 1
        if fail_at is not None and n == fail_at:
            return (-1) & M64
        m.model.write(a[3], dword(statuses[min(n, len(statuses) - 1)]))
        return 0

    def keycheck(m, a):
        n = m.model.calls[0x5C3C4] - 1
        return key[min(n, len(key) - 1)] if isinstance(key, list) else key

    add(Scenario(name="router_h8.wait_for_link_state.%s" % tag, function=0x44758, args=(TABLE, index, want, ident & M64), ram=RAM, regs={"gp": GP},
                 init=[(GP - 29056, dword(POOL)), (GP - 29048, dword(SHOWN)), (TABLE, bytes(t)), (SHOWN + 5408, word(shown))],
                 out=[(TABLE, 0x1000), (SHOWN + 5408, 4)],
                 stubs={0x67D4C: Stub(ret=0, args=6, view=banner_view), 0x5CF3C: Stub(ret=read, args=4, view=lambda m, a: a[:3]),
                        0x50B14: Stub(ret=0, args=1), 0x5C3C4: Stub(ret=keycheck, args=1, view=lambda m, a: ()),
                        0x3A20: Stub(ret=f0, args=0), 0x680CC: Stub(ret=0, args=3, view=print_view), 0x6B79C: Stub(ret=0, args=1)},
                 note=note))


mism = 0x77 << 19
wait_case("up_at_once", [UP | ID << 19], note="the first read is the wanted state and the id matches: no print")
wait_case("down_at_once", [ID << 19], want=0)
wait_case("read_fails", [0], fail_at=0, note="the register read fails: the failure text and -1")
wait_case("read_fails_later", [0, 0, 0], fail_at=2, want=1)
wait_case("id_mismatch", [UP | mism], note="the link reports another id: printed, the count goes up")
wait_case("id_mismatch_ninth", [UP | mism], shown=9, note="the tenth report adds the closing line")
wait_case("id_mismatch_silenced", [UP | mism], shown=10, note="ten reports were made: no more")
wait_case("id_zero", [UP | mism], ident=0, note="an id of 0 asks for no check")
wait_case("id_negative", [UP | mism], ident=-5)
wait_case("key_pressed", [0], key=1, note="not up, the interrupt key ends the wait")
wait_case("bit40_remote", [BIT40], index=3, local=1, note="bit 40 on a remote entry: its flags get 0x40010000")
wait_case("bit40_local", [BIT40], index=3, local=3, note="bit 40 on the local entry fails")
wait_case("bit40_f0_set", [BIT40 | BIT35], index=1, local=3, f0=1 << 56, note="$f0 bit 56 set: bit 40 is ignored, bit 35 takes over")
wait_case("bit35_remote", [BIT35], index=1, local=0, note="bit 35 on a remote entry: its flags get 0x10000")
wait_case("bit35_local", [BIT35], index=1, local=1)
wait_case("bit35_down_wanted", [BIT35], want=0, index=1, local=0, note="down wanted, not up already")
wait_case("bit40_then_up", [BIT40, UP | ID << 19], index=0, local=2, f0=1 << 56, note="bit 40 ignored for one pass, then the wanted state")
wait_case("slow_up", [0] * 250 + [UP | mism], note="100 polls print the first progress text, 200 the second, then the closing line")
wait_case("slow_down", [UP] * 100 + [ID << 19], want=0, ident=0, note="exactly 100 polls print one progress text")
wait_case("slow_key", [0], key=[0] * 100 + [1], note="the key ends a wait after the first progress text")
wait_case("down_wanted_key_polled_each_pass", [UP, UP, 0], want=0, key=[0, 0, 0])


# ---- 0x5a588: routers beside an id
CTX = BUF + 0x10000
ROUTE_RAM = [(BUF, BUF + 0x20000)]
IDS_TABLE = BUF + 0x2000
TEXT = 24144
LIMIT_TEXT = 24224
NONE = 0xFFFF


def router(idb=0xFF, flags=0, key=0, links=None, ports=None, flagbytes=None):
    """A type 2 entry: byte 193 is its id, +38 flags, +40 key, and eight 16-byte links from +64 (far index, port byte at +2, flag byte at +3)."""
    r = bytearray(1024)
    r[0x20] = 2
    r[0xC1] = idb
    r[0x26:0x28] = flags.to_bytes(2, "big")
    r[0x28:0x30] = key.to_bytes(8, "big")
    for j in range(8):
        far = (links or {}).get(j, NONE)
        r[0x40 + 16 * j:0x42 + 16 * j] = far.to_bytes(2, "big")
        r[0x42 + 16 * j] = (ports or {}).get(j, j + 1)
        r[0x43 + 16 * j] = (flagbytes or {}).get(j, 0)
    return r


def hub(idb=0, w24=0, key=0):
    """A type 1 entry: the word at +36 (bit 28 set: the hub's link register is read), the id byte at +40 and the key at +64."""
    r = bytearray(1024)
    r[0x20] = 1
    r[0x24:0x28] = w24.to_bytes(4, "big")
    r[0x28] = idb
    r[0x40:0x48] = key.to_bytes(8, "big")
    return r


def other(flags=0):
    """An entry of another type: it is a neighbour like a router, listed by its id byte and key."""
    r = router(flags=flags)
    r[0x20] = 3
    return r


def ids_view(m, a):
    return (a[0] - POOL,) + ((a[1],) if a[0] - POOL == TEXT else ())


def ids_case(tag, recs, ident=5, mask_fail=(), hub_reg=1 << 32, router_reg=None, note=""):
    """`mask_fail` are the numbers of the mask calls (from 1) that fail; `hub_reg` is what the hub link register 0x604200 gives (bit 32
    clear aborts the router), `router_reg` a function of the router handle for register 0x20."""
    t = b"".join(bytes(r) for r in recs)
    t = t[:8] + len(recs).to_bytes(4, "big") + t[12:]

    def lookup(m, a):
        return 0x7000 + a[2]

    def mask(m, a):
        return 1 if m.model.calls[0x528DC] in mask_fail else 0

    def regread(m, a):
        m.model.write(a[3], dword(hub_reg if a[2] == 0x604200 else (router_reg(a[0] - 0x7000) if router_reg else 0)))
        return 0

    add(Scenario(name="router_h8.propagate_router_id.%s" % tag, function=0x5A588, args=(IDS_TABLE, ident), ram=ROUTE_RAM, regs={"gp": GP}, budget=20_000_000,
                 init=[(GP - 28856, dword(CTX)), (GP - 28888, dword(POOL)), (IDS_TABLE, t)],
                 out=[(IDS_TABLE, len(t)), (CTX + 0x5B70, 0x10C0)],
                 real=(0x52ABC, 0x528A0, 0x52E08, 0x52784),
                 stubs={0x5306C: Stub(ret=lookup, args=4, view=lambda m, a: (a[1], a[2], a[3])),
                        0x528DC: Stub(ret=mask, args=5, view=lambda m, a: a[:5]),
                        0x680CC: Stub(ret=0, args=2, view=ids_view),
                        0x5875C: Stub(ret=regread, args=4, view=lambda m, a: a[:3])},
                 note=note))


# the unassigned router 1 has one link to the hub with the id: one bit, so the masks are 0xff and it is not queued
ids_case("single_match", [hub(5, key=0x11), router(links={0: 0, 1: 2}), router(7, key=0x22), router(5, key=0x33)],
         note="router 1 is unassigned and reaches the hub with the id; the router that has the id is flagged")
ids_case("two_matches", [hub(5, key=0x11), hub(5, key=0x12), router(links={0: 0, 3: 1, 5: 3}), router(7, key=0x22), router(9, key=0x44)],
         note="two matching links: the router is queued for the id and masks go by the ports")
ids_case("no_match", [router(9, key=0x40), router(links={0: 0, 1: 0})], ident=5)
ids_case("mask_fails_each", [hub(5, key=1), hub(5, key=2), router(links={0: 0, 1: 1})], mask_fail=(1, 2, 3))
ids_case("mask_fails_first", [hub(5, key=1), router(links={0: 0})], mask_fail=(1,))
ids_case("mask_fails_second", [hub(5, key=1), router(links={0: 0})], mask_fail=(2,))
ids_case("mask_fails_third", [hub(5, key=1), router(links={0: 0})], mask_fail=(3,))
ids_case("same_id_pair", [hub(5, key=0x10), router(5, key=0x20), router(links={0: 0, 1: 1}, key=0x99)],
         note="two neighbours with the same id byte: a record of the pair goes into the context list, flagged at the end")
ids_case("same_id_pair_other_id", [hub(5, key=0x10), router(5, key=0x20), router(links={0: 0, 1: 1}, key=0x99)], ident=7)
ids_case("hub_register_clear", [hub(5, w24=1 << 28, key=0x10), router(links={0: 0}), router(links={0: 0, 1: 2}, key=0x55), router(9, key=0x20)],
         hub_reg=0, note="a hub with bit 28 set whose register 0x604200 has bit 32 clear: the router is given up")
ids_case("hub_register_set", [hub(5, w24=1 << 28, key=0x10), router(links={0: 0, 1: 2}, key=0x55), router(5, key=0x20)], hub_reg=1 << 32)
ids_case("router_register_abort", [router(9, flags=4, key=0x10), router(links={0: 0}, ports={0: 3}, key=0x55)],
         router_reg=lambda route: (3 - 1) << 1, note="a neighbour router with bit 2 set whose register 0x20 names the link's port: given up")
ids_case("router_register_no_abort", [router(9, flags=4, key=0x10), router(links={0: 0}, ports={0: 3}, key=0x55), router(9, key=0x10)],
         router_reg=lambda route: 6)
ids_case("router_register_port_zero", [router(9, flags=4, key=0x10), router(links={0: 0}, ports={0: 0}, key=0x55)], router_reg=lambda route: 0xE << 1)
ids_case("other_type_neighbour", [other(), hub(5, key=3), router(links={0: 0, 1: 1}, key=0x66)])
ids_case("signed_id_byte", [router(0x85, key=1), router(0x85, key=2), router(links={0: 0, 1: 1})], ident=0xFFFF_FFFF_FFFF_FF85,
         note="the final list compares the id byte signed: -123 matches 0x85")
ids_case("empty_table", [], ident=5)
ids_case("duplicate_keys", [router(9, key=7), router(9, key=7), router(9, key=8), router(links={0: 0, 1: 1, 2: 2})])
ids_case("many_in_a_row", [router(9, key=k, links={}) for k in range(8)] + [router(links={j: j for j in range(8)}, key=0x100 + i) for i in range(4)],
         note="four unassigned routers each beside the same eight routers: pairs and thinned lists")
ids_case("list_full", [router(9, key=k) for k in range(8)] + [router(links={j: j for j in range(8)}, key=0x100 + i) for i in range(20)],
         note="more than 128 pair records: the message, and the rest of that router's pairs are dropped")


def random_ids(seed):
    import random
    rng = random.Random(0x5A588 + seed)
    n = rng.randrange(4, 12)
    recs = []
    for i in range(n):
        kind = rng.choice((1, 2, 2, 2, 2, 3))
        if kind == 1:
            recs.append(hub(rng.choice((5, 5, 7, 9)), rng.choice((0, 0, 1 << 28)), rng.randrange(1, 6)))
        else:
            links = {j: rng.randrange(n) for j in range(8) if rng.random() < 0.6}
            r = router(rng.choice((0xFF, 0xFF, 0xFF, 5, 7, 9, 0x85)), rng.choice((0, 0, 4, 12)), rng.randrange(1, 6), links,
                       {j: rng.randrange(8) for j in range(8)}, {j: rng.randrange(256) for j in range(8)})
            if kind == 3:
                r[0x20] = 3
            recs.append(r)
    ids_case("random_%d" % seed, recs, ident=rng.choice((5, 7, 9, 0x85)), mask_fail=tuple(rng.sample(range(1, 7), rng.randrange(0, 3))),
             hub_reg=rng.choice((0, 1 << 32, 1 << 32)), router_reg=lambda route, r=rng.randrange(16): r << 1)


for seed in range(16):
    random_ids(seed)
