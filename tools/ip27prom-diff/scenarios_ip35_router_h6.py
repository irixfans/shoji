"""Package ip35-router-h6 of the IP35 PROM rebuild: the neighbour id picker (0x52e98, a hole function) and the board maker for
each entry (0x5a204), in ip35/prom/src/router.rs.

Callees are stubs that log their arguments, except the ordered list insert (0x52e08), which runs. Neither function requires
SGI's instruction count: the Rust has its own frame and spills, and 0x52e98 runs from a hole behind a jump.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


TBL = BUF + 0x1000
FLAGW = BUF + 0x100


def record(t, i, kind=0, half34=0, flags=0, hi36=0, id40=0, key40=0, key64=0, link48=-1, id193=0, links=None):
    """One 1,024-byte entry of table `t`: kind +32, id halfword +34, flag halfword +38, flag word +36, byte +40, doubleword +40
    (routers) or +64 (hubs), hub link halfword +48, router id byte +193, and eight router links as (far index) halfwords from +64."""
    o = 1024 * i
    t[o + 32] = kind
    t[o + 34:o + 36] = half(half34)
    t[o + 36:o + 40] = word(hi36)
    t[o + 38:o + 40] = half(flags)
    t[o + 40:o + 48] = dword(key40) if kind != 1 else dword(0)
    if kind == 1:
        t[o + 40] = id40
        t[o + 64:o + 72] = dword(key64)
        t[o + 48:o + 50] = half(link48)
    t[o + 193] = id193 & 0xFF
    for j, far in enumerate(links or []):
        t[o + 64 + 16 * j:o + 66 + 16 * j] = half(far)


# ---- 0x52e98: the id two neighbours share
def compare(m, a):
    x = int.from_bytes(m.model.read(a[0], 8), "big", signed=True)
    y = int.from_bytes(m.model.read(a[1], 8), "big", signed=True)
    return ((x > y) - (x < y)) & M64


def pick_case(tag, recs, links, flags=0, flagw=0, note=""):
    """`recs`: far entries (index 2 and up) as record() keyword dicts; `links`: the far indexes of entry 1's eight links (-1 unused)."""
    t = bytearray(1024 * (len(recs) + 2))
    record(t, 1, kind=2, flags=flags, links=list(links) + [-1] * (8 - len(links)))
    for i, r in enumerate(recs, 2):
        record(t, i, **r)
    add(Scenario(name="router_h6.pick_common_link_id.%s" % tag, function=0x52E98, args=(TBL, 1), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28928, dword(FLAGW)), (FLAGW, word(flagw)), (TBL, bytes(t))], real=(0x52E08,),
                 stubs={0x52784: Stub(ret=compare, args=2)}, note=note))


def hub(id40, key64):
    return dict(kind=1, id40=id40, key64=key64)


def router(id193, key40, flags=0):
    return dict(kind=2, id193=id193, key40=key40, flags=flags)


pick_case("no_links", [], [])
pick_case("one_hub", [hub(7, 100)], [2], note="a single entry: its id")
pick_case("two_hubs_differ", [hub(7, 100), hub(8, 50)], [2, 3], note="no two neighbours share an id: the first in order")
pick_case("two_hubs_same", [hub(7, 100), hub(7, 50)], [2, 3], note="adjacent entries with one id")
pick_case("hub_other_kind", [dict(kind=3), hub(9, 1)], [2, 3], note="a far entry of neither kind adds nothing")
pick_case("conflict_clear", [hub(7, 1), hub(7, 2), hub(8, 3), hub(8, 4)], [2, 3, 4, 5], note="two pairs with different ids: the first pair's")
pick_case("conflict_set", [hub(7, 1), hub(7, 2), hub(8, 3), hub(8, 4)], [2, 3, 4, 5], flags=1, note="the same with bit 0 of the record's flags: -1")
pick_case("pairs_same_id", [hub(7, 1), hub(7, 2), hub(7, 3)], [2, 3, 4], note="two pairs of one id")
pick_case("equal_keys", [hub(7, 5), hub(8, 5)], [2, 3], note="equal keys: the second is not listed")
pick_case("negative_id", [hub(0xFE, 1), hub(0xFE, 2)], [2, 3], note="an id byte of 0xfe is -2")
pick_case("router_both_flags", [router(4, 10), router(4, 20)], [2, 3], flags=3, note="bits 0 and 1 of the record's flags: routers are listed")
pick_case("router_bit0_far_clear", [router(4, 10), router(5, 20)], [2, 3], flags=1, note="bit 0 only: a router whose bit 0 is clear is listed")
pick_case("router_bit0_far_set", [router(4, 10, 1), router(4, 20, 1)], [2, 3], flags=1, note="a router whose bit 0 is set is not (and is no hub): nothing listed")
pick_case("router_no_flags", [router(4, 10), router(4, 20)], [2, 3], flags=0, note="no flag bits: routers are not listed")
pick_case("level_below", [router(4, 10, 0x1000), router(4, 20, 0x1000)], [2, 3], flags=0x3000, flagw=1, note="the PROM's flag word set and the far level below this record's")
pick_case("level_equal", [router(4, 10, 0x3000), router(4, 20, 0x3000)], [2, 3], flags=0x3000, flagw=1, note="an equal level does not count")
pick_case("level_flag_clear", [router(4, 10, 0x1000), router(4, 20, 0x1000)], [2, 3], flags=0x3000, flagw=0, note="the flag word clear: levels are not looked at")
pick_case("level_zero_record", [router(4, 10, 0x1000), router(4, 20, 0x1000)], [2, 3], flags=0, flagw=1, note="level 0 here: no router is below it")
pick_case("mixed", [router(3, 30), hub(3, 10), hub(5, 20)], [2, 3, 4, 2], flags=3, note="eight links, a router, two hubs and a repeat of the first")
pick_case("link_negative_index", [hub(6, 1)], [-1, 2, -1, 2], note="unused links are skipped")

# ---- 0x5a204: boards for each entry with the wanted id
POOL = 0xC000_0000_1FC7_6FA8
BOARD, SLOT = BUF + 0x6000, BUF + 0x6100
WANT = 5
PRINT = lambda m, a: (a[0] - POOL, a[1]) if a[0] >= POOL else (a[0], a[1])


def boards_case(tag, recs, flagw=0, ready=1, make=BOARD, make_local=None, shrink_by=None, note=""):
    """`recs`: entry 0 and up as record() keyword dicts. `ready`: the answer of 0x52188. `make`: 0x5260C's answer (0: nothing made)."""
    t = bytearray(1024 * len(recs) + 1024)
    t[8:12] = word(len(recs))
    for i, r in enumerate(recs):
        record(t, i, **r)
    mk = make_local if make_local is not None else make
    answers = {}

    def board(m, a):
        return (mk if a[3] == 0x31 and a[2] != 0 else mk) & M64

    def cut(m, a):
        if shrink_by is not None:
            m.model.write(TBL + 8, word(shrink_by))
        return 0

    stubs = {0x67D4C: Stub(ret=0, args=3, view=PRINT), 0x680CC: Stub(ret=0, args=2, view=PRINT),
             0x525B4: Stub(ret=cut, args=3, view=lambda m, a: (a[0] - TBL, a[1], a[2])),
             0x5236C: Stub(ret=cut, args=3, view=lambda m, a: (a[0] - TBL, a[1], a[2])),
             0x52208: Stub(ret=cut, args=3, view=lambda m, a: (a[0] - TBL, a[1], a[2])),
             0x52188: Stub(ret=ready, args=3, view=lambda m, a: (a[0] - TBL, a[1] - TBL, a[2])),
             0x5260C: Stub(ret=board, args=5, view=lambda m, a: (a[0] - TBL, a[1], a[2] - TBL, a[3], a[4])),
             0x5F778: Stub(ret=SLOT, args=2, view=lambda m, a: (a[0] - BOARD, a[1])),
             0x6B5D0: Stub(ret=0x3B, args=0)}
    add(Scenario(name="router_h6.make_boards_for_each_entry.%s" % tag, function=0x5A204, args=(TBL, WANT), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28888, dword(POOL)), (GP - 28880, dword(FLAGW)), (FLAGW, word(flagw)), (TBL, bytes(t)), (BOARD, bytes(32)), (SLOT, bytes(8))],
                 out=[(BOARD, 32), (SLOT, 8), (TBL + 8, 4)], stubs=stubs, note=note))


def hubrec(id40=WANT, link=2, hi36=0, half34=0x41):
    return dict(kind=1, id40=id40, link48=link, hi36=hi36, half34=half34)


def rtr(id193=WANT, flags=0, key=0x1234_5678_9ABC, half34=0x42):
    return dict(kind=2, id193=id193, flags=flags, key40=key, half34=half34)


boards_case("empty", [])
boards_case("hub_router", [dict(), hubrec(), rtr()], note="a hub whose link leads to a router with the id: boards made, the router's byte stored in the first")
boards_case("hub_router_high_half", [dict(), hubrec(half34=0x8001), rtr(id193=0xFE if False else WANT)], note="a negative halfword is passed as is")
boards_case("hub_bit31", [dict(), hubrec(hi36=0x8000_0000), rtr()], note="bit 31 of the word at +36: skipped")
boards_case("hub_link_unused", [dict(), hubrec(link=-1), rtr()], note="a link of -1 is skipped")
boards_case("hub_far_hub", [dict(), hubrec(link=3), hubrec(id40=9), hubrec()], note="a link to a hub is skipped")
boards_case("hub_far_other_id", [dict(), hubrec(), rtr(id193=9)], note="a router with another id is skipped")
boards_case("hub_other_id", [dict(), hubrec(id40=9), rtr()], note="a hub with another id is skipped")
boards_case("hub_make_fails", [dict(), hubrec(), rtr()], make=0, note="no board: a message and -1")
boards_case("router_fat_tree", [rtr(flags=0x1000)], flagw=1, note="the flag word set and level bits in the router's flags: the fat-tree board")
boards_case("router_fat_tree_no_word", [rtr(flags=0x1002)], flagw=0, note="the flag word clear: the repeater board by bit 1")
boards_case("router_repeater", [dict(), rtr(flags=2)], note="bit 1: the repeater board")
boards_case("router_meta", [dict(), rtr(flags=1)], note="bit 0: the meta router board")
boards_case("router_not_ready", [dict(), rtr()], ready=0, note="the hubs behind its links are not ready: nothing")
boards_case("router_ready_made", [dict(), rtr()], note="ready: boards for the local node, bit 6 set in the slot of kind 9")
boards_case("router_ready_not_made", [dict(), rtr()], make=0, note="no board: a message with the key and the local byte, and the walk goes on")
boards_case("router_other_id", [dict(), rtr(id193=9, flags=2)], note="another id: skipped")
boards_case("other_kind", [dict(kind=3, id40=WANT, id193=WANT)], note="an entry of another kind is skipped")
boards_case("count_shrinks", [dict(), rtr(flags=2), rtr(flags=2), rtr(flags=2)], shrink_by=2, note="the count is read again after the board call: the walk ends early")
boards_case("count_one", [rtr(flags=1)], note="a single entry")
