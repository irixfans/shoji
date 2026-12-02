"""Package ip35-router-r9 of the IP35 PROM rebuild: the router key wait (0x25784), the discovered router record builder (0x264f0),
the chip id read (0x26ca4), the discovery queue walk (0x26e18) and the register 0x118 clear (0x527dc) in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Vector register
accesses are stubs that log their arguments and fail at a chosen access; the ring routines of the queue walk run as SGI's code.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


POOL = 0xC000_0000_1FC6_EFA8
DBG_A, DBG_B, WORD = BUF + 0x7000, BUF + 0x7010, BUF + 0x7020      # the debug words 0x26ca4 and 0x264f0 read, and a PROM data word
KEYBUF, RECS, QUEUE = BUF + 0x1000, BUF + 0x2000, BUF + 0x6000
N = 4


def gpinit(dbg_a=0, dbg_b=0, wordval=0x1234_5678_9ABC_DEF0):
    return [(GP - 31560, dword(POOL)), (GP - 31512, dword(POOL)), (GP - 31520, dword(DBG_A)), (GP - 31536, dword(DBG_B)),
            (GP - 32488, dword(WORD)), (DBG_A, word(dbg_a)), (DBG_B, word(dbg_b)), (WORD, dword(wordval))]


def code_text(m, a):
    return POOL + 0x100 + 8 * (a[0] & 0xFF)


def args_of(table, default=0):
    """A print view: the format and as many arguments as the message (its pool offset in `table`) takes."""
    return lambda m, a: a[:1 + table.get(a[0] - POOL, default)]


# ---- 0x527dc: register 0x118 cleared
for i, (route, res) in enumerate([(0x9100_0000_1234_0000, 0), (5, M64), (0, (-7) & M64), (M64, 3)]):
    add(Scenario(name="router9.clear_router_register_118.%d" % i, function=0x527DC, args=(route,), ram=RAM,
                 stubs={0x58714: Stub(ret=res, args=4)}, note="register 0x118 of the route written with 0 and the write's result returned"))

# ---- 0x26ca4: the chip id read, retried once, then the router record marked
PRINT_CHIP = {14736: 3, 14776: 2, 14832: 2}


def chip_case(tag, results, dbg, kind, bit, index=1, route=0x9100_0000_00AB_0000):
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        m.model.write(a[3], dword(0xC0DE_0000_0000_0000 + n))
        return results[min(n, len(results) - 1)] & M64

    recs = bytearray(random.Random(0x26CA4 + len(tag)).getrandbits(8) for _ in range(N * 1024))
    recs[index * 1024 + 0x20] = kind
    add(Scenario(name="router9.read_chip_id.%s" % tag, function=0x26CA4, args=(RECS, index, bit, 0xAAAA, route, KEYBUF), ram=RAM,
                 regs={"gp": GP}, init=gpinit(dbg_a=dbg) + [(RECS, bytes(recs))], out=[(RECS, N * 1024), (KEYBUF, 8)],
                 stubs={0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x67D4C: Stub(ret=0, args=4, view=args_of(PRINT_CHIP)),
                        0x27B70: Stub(ret=code_text, args=1), 0x680CC: Stub(ret=0, args=3, view=args_of(PRINT_CHIP))},
                 note="the id read at register 0x600000, a failure printed and the read repeated once, the record marked after two"))


chip_case("ok", [0], 0, 2, 3)
chip_case("ok.debug", [0], 1, 2, 3)
chip_case("retry_ok.debug", [-5, 0], 1, 2, 3)
chip_case("fail_twice.router", [-5, -6], 0, 2, 3)
chip_case("fail_twice.router.bit7", [-5, -1], 1, 2, 7, index=3)
chip_case("fail_twice.shift_wraps", [-2, -4], 0, 0, 35)
chip_case("fail_twice.node", [-5, -6], 1, 1, 2, index=2)

# ---- 0x26e18: the discovery queue
QUEUE_PRINT = {17232: 2}


def queue_case(tag, tail, head, seed, links=None):
    rng = random.Random(0x26E18 + seed)
    recs = bytearray(rng.getrandbits(8) for _ in range(N * 1024))
    for r in range(N):
        recs[r * 1024 + 38:r * 1024 + 40] = half((rng.choice([1, 1, 0, 2, 3]) << 4) | (rng.getrandbits(16) & 0xFF0F))
        for k in range(8):
            recs[r * 1024 + 0x43 + 16 * k] = rng.choice([0, 1, 1, 3, 0x10, 0x81]) if links is None else links
    ring = bytearray(8 + 24 * 128)
    ring[0], ring[1] = tail, head
    for e in range(128):
        o = 8 + 24 * e
        ring[o:o + 4] = word(rng.randrange(N))
        ring[o + 8:o + 24] = rng.getrandbits(64).to_bytes(8, "big") + rng.getrandbits(64).to_bytes(8, "big")
    add(Scenario(name="router9.discover_queued_routers.%s" % tag, function=0x26E18, args=(RECS, QUEUE, 0x5151), ram=RAM, regs={"gp": GP},
                 init=gpinit() + [(RECS, bytes(recs)), (QUEUE, bytes(ring))], out=[(RECS, N * 1024), (QUEUE, 16)], real=(0x26DC4, 0x26E04),
                 stubs={0x26F34: Stub(ret=0, args=6), 0x680CC: Stub(ret=0, args=3, view=args_of(QUEUE_PRINT))}, ret_bits=64,
                 note="entries taken until the ring's two bytes meet, each new router record walked through its flagged ports and marked, others printed"))


queue_case("empty", 5, 5, 0)
queue_case("three", 3, 0, 1)
queue_case("wraps", 2, 126, 2)
queue_case("all_ports", 4, 1, 3, links=1)
queue_case("no_ports", 4, 1, 4, links=0x10)
queue_case("mixed", 9, 0, 5)

# ---- 0x25784: the key wait and the assignment
KEY_PRINT = {15272: 3, 15336: 2, 15392: 3, 15456: 3, 15520: 3, 15616: 3, 15680: 3, 15760: 3, 15840: 2, 15928: 3}


def key_case(tag, keys, clock, stop=(1,), fail_at=None, clear=0, id_result=0x55, assign=0, seed=0, debug_data=0x0123_4567_89AB_CDEF):
    """`keys`: the values register 0x100 reads back in turn (the last repeats); `clock`: what the counter reads in turn;
    `stop`: what 0x52800 answers in turn; `fail_at`: the vector access (reads and writes counted together) that fails."""
    rng = random.Random(0x25784 + seed)
    regs = {0x108: rng.getrandbits(64), 0x28: rng.getrandbits(64)}

    def access(m, a, write):
        n = m.state.get("acc", 0)
        m.state["acc"] = n + 1
        if n == fail_at:
            return (-3 - n) & M64
        if not write:
            reg = a[2]
            if reg == 0x100:
                k = m.state.get("keys", 0)
                m.state["keys"] = k + 1
                v = keys[min(k, len(keys) - 1)]
            else:
                v = regs[reg]
            m.model.write(a[3], dword(v))
        return 0

    def seq(name):
        def f(m, a):
            n = m.state.get(name, 0)
            m.state[name] = n + 1
            return {"clock": clock, "stop": stop}[name][min(n, len({"clock": clock, "stop": stop}[name]) - 1)]
        return f

    def assigned(m, a):
        m.model.write(a[2], dword(0x0000_0000_BEEF_0042 + seed))
        return assign

    add(Scenario(name="router9.read_or_assign_router_key.%s" % tag, function=0x25784, args=(0x9100_0000_0000_0042, KEYBUF), ram=RAM,
                 regs={"gp": GP}, init=gpinit(wordval=debug_data) + [(KEYBUF, dword(0xFFFF_0000_0000_0000 | seed))], out=[(KEYBUF, 8)],
                 stubs={0x5875C: Stub(ret=lambda m, a: access(m, a, False), args=4, view=lambda m, a: a[:3]),
                        0x58714: Stub(ret=lambda m, a: access(m, a, True), args=4), 0x6B73C: Stub(ret=seq("clock"), args=0),
                        0x52800: Stub(ret=seq("stop"), args=3), 0x6B79C: Stub(ret=0, args=1), 0x3AD4: Stub(ret=7, args=0),
                        0x68724: Stub(ret=0x4242, args=1), 0x27B70: Stub(ret=code_text, args=1), 0x6B5D0: Stub(ret=3, args=0),
                        0x25018: Stub(ret=id_result, args=2), 0x24EF0: Stub(ret=assigned, args=3, view=lambda m, a: a[:2]), 0x527DC: Stub(ret=clear, args=1),
                        0x680CC: Stub(ret=0, args=4, view=args_of(KEY_PRINT))},
                 note="the key read until nonzero or ten seconds, a missing key assigned from registers 0x108, 0x28 and 0x100"))


T0 = 1000
LATE = T0 + 10_000_001
key_case("present", [0x1234], [T0])
key_case("read_fails", [0], [T0], fail_at=0)
key_case("timeout", [0], [T0, LATE])
key_case("timeout.exact", [0], [T0, T0 + 10_000_000])
key_case("polls_then_stops", [0, 0, 0, 0x77], [T0, T0 + 5, T0 + 9, T0 + 11, T0 + 12], stop=(1, 1, 0))
key_case("late_key", [0, 0, 9], [T0], stop=(0,))
key_case("late_key.clear_fails", [0, 0, 9], [T0], stop=(0,), clear=-7)
key_case("late_read_fails", [0, 0], [T0], stop=(0,), fail_at=1)
key_case("assign", [0, 0], [T0], stop=(0,))
key_case("assign.id_fails", [0, 0], [T0], stop=(0,), id_result=-2)
key_case("assign.id_fails.small_word", [0, 0], [T0], stop=(0,), id_result=-2, debug_data=0xFFFF_FFFF_FFFF_FFFF, seed=3)
key_case("assign.24ef0_fails", [0, 0], [T0], stop=(0,), assign=5, seed=4)
key_case("assign.clear_fails", [0, 0], [T0], stop=(0,), clear=-1, seed=5)
for k in range(2, 7):
    key_case("assign.fail_at.%d" % k, [0, 0], [T0], stop=(0,), fail_at=k, seed=k)
key_case("assign.fail_at.6.clear_fails", [0, 0], [T0], stop=(0,), fail_at=6, clear=-2, seed=9)

# ---- 0x264f0: a router found behind a port
ADD_PRINT = {15992: 2, 16032: 1, 16088: 2, 16144: 0, 16184: 0, 16216: 0, 16264: 1, 16288: 2, 16336: 2, 16376: 1}


def add_case(tag, seed, near_kind=2, port=3, dbg=0, diag=0, hops=3, found=1, append=2, key_ok=0, fail_read=None, bit63=None, from_index=0,
             seen_fails=False, id_word=None):
    rng = random.Random(0x264F0 + seed)
    idw = rng.getrandbits(64) if id_word is None else id_word
    word0 = (rng.getrandbits(64) & 0x7FFF_FFFF_FFFF_FFFF) | ((1 << 63) if (seed % 2 if bit63 is None else bit63) else 0)
    recs = bytearray(rng.getrandbits(8) for _ in range(N * 1024))
    recs[from_index * 1024 + 0x20] = near_kind
    regs = {0x50: rng.getrandbits(64), 0x10: rng.getrandbits(64), 0x108: rng.getrandbits(64)}

    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_read or (seen_fails and a[2] == 0x10):
            return (-4 - n) & M64
        reg = a[2]
        v = regs.get(reg, ((reg + seed) * 0x9E37_79B9_7F4A_7C15) & M64)
        m.model.write(a[3], dword(v))
        return 0

    def key(m, a):
        m.model.write(a[1], dword(word0))
        return key_ok

    add(Scenario(name="router9.add_discovered_router.%s" % tag, function=0x264F0,
                 args=(RECS, from_index, port, 0xAA55, 0x9100_0000_0000_0077, idw, 0xBB66), ram=RAM, regs={"gp": GP},
                 init=gpinit(dbg_b=dbg) + [(RECS, bytes(recs))], out=[(RECS, N * 1024)],
                 stubs={0x27484: Stub(ret=hops, args=1), 0x25784: Stub(ret=key, args=2, view=lambda m, a: a[:1]), 0x2572C: Stub(ret=found, args=2),
                        0x2565C: Stub(ret=append, args=2), 0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]),
                        0x25088: Stub(ret=diag, args=7), 0x27B70: Stub(ret=code_text, args=1),
                        0x67D4C: Stub(ret=0, args=3, view=args_of(ADD_PRINT)), 0x680CC: Stub(ret=0, args=3, view=args_of(ADD_PRINT))},
                 note="the router's key found or appended, its record filled from registers, linked to the near record, flags set per port"))


add_case("router_near", 1)
add_case("node_near.debug", 2, near_kind=1, port=5, dbg=1, from_index=2)
add_case("diag_prints.router_near", 3, diag=1, port=6, dbg=1)
add_case("diag_prints.node_near", 4, near_kind=1, diag=1)
add_case("too_long", 5, hops=15)
add_case("hops_14", 6, hops=14, bit63=1)
add_case("key_fails", 7, key_ok=-1 & M64)
add_case("appended", 8, found=-1 & M64, append=3)
add_case("append_fails", 9, found=-1 & M64, append=-1 & M64)
add_case("seen_fails", 10, seen_fails=True, bit63=1)
for k in (0, 1, 2, 5, 9):
    add_case("read_fails.%d" % k, 20 + k, fail_read=k)
add_case("ports_all_set", 30, id_word=M64, bit63=1)
add_case("ports_none_set", 31, id_word=0, bit63=0)
add_case("ports_alternate", 32, id_word=0x0000_02AA_AAAA_AAAA << 3, bit63=1)
