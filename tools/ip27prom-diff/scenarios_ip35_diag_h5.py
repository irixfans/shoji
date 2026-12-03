"""Package ip35-diag-h5 of the IP35 PROM rebuild: the dynamic-Huffman block decoder (0x2ed64) and the router link error growth check (0x25088).

Callees are stubs; the table builder's view logs the code lengths it is given and the register reads their target and register.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, GP, M64, RAM as RAM64, dword, word
from scenarios_ip35_decompress_1 import GET_BYTE, RAM, TD, TL, entry, state
from scenarios_ip35_diag_r5 import POOL, TBL, gp_table


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def bits_of(fields):
    """Packs (value, width) fields least significant bit first, as a byte list."""
    acc = n = 0
    for v, w in fields:
        acc |= v << n
        n += w
    return [(acc >> (8 * i)) & 0xFF for i in range((n + 7) // 8)]


def builder(bl0, results):
    """Three calls: the code-length table (code lengths 0 to 15 and runs 16 to 18), then the two decoding tables."""
    def view(m, a):
        return (bytes(m.model.read(a[0], 4 * a[1])), a[1], a[2], a[3], a[4], bytes(m.model.read(a[6], 4)))

    def ret(m, a):
        i = m.state.get("build", 0)
        m.state["build"] = i + 1
        m.model.write(a[5], dword((TL, TL + 0x1000, TD)[i]))
        m.model.write(a[6], word((bl0, 9, 6)[i]))
        return results[min(i, len(results) - 1)]
    return Stub(ret=ret, args=7, view=view)


def code_table(rng, bl, kinds):
    return b"".join(entry(rng.randint(1, 3), rng.randint(1, bl), val=rng.choice(kinds)) for _ in range(1 << bl))


def dynamic(name, seed, nl, nd, nb, kinds, results, k=0, tail=60, bl0=None, note="", exact=False):
    rng = random.Random(seed)
    bl0 = bl0 or rng.randint(1, 7)
    head = [(nl - 257, 5), (nd - 1, 5), (nb - 4, 4)] + [(rng.randint(0, 7), 3) for _ in range(nb)]
    body = [(0, 0)]
    if exact:
        # a two-bit code: 0 is a literal length, 1 a short zero run, 2 a repeat, 3 a long zero run; the lengths add up to nl + nd
        kinds, bl0, left = (5, 17, 16, 18), 2, nl + nd
        while left:
            c = rng.choice((0, 1, 2, 3)) if left > 11 else rng.choice((0, 1, 2))
            n, f = ((1, [(0, 2)]), (min(left, 3 + rng.randint(0, 7)), None), (min(left, 3 + rng.randint(0, 3)), None), (min(left, 11 + rng.randint(0, 127)), None))[c]
            if c == 1 and n < 3 or c == 2 and n < 3:
                c, n, f = 0, 1, [(0, 2)]
            if f is None:
                f = [(c, 2), (n - (3, 3, 11)[c - 1], (3, 2, 7)[c - 1])]
            body += f
            left -= n
    data = bits_of(head + body) + [rng.getrandbits(8) for _ in range(tail)]
    init = [(TL, b"".join(entry(e, bl0, val=v) for e, v in zip((0, 0, 0, 0), kinds)) if exact else code_table(rng, bl0, kinds))]
    add(Scenario(name="decompress.dynamic_block.%s" % name, function=0x2ED64, ram=RAM, init=init,
                 patch=state(bit_count=k, bit_buf=rng.getrandbits(k)),
                 stubs={GET_BYTE: Stub(ret=data, args=0), 0x2E3B4: builder(bl0, results),
                        0x2DE40: Stub(ret=[0x77 + seed], args=4)},
                 note=note))


LITERALS = tuple(range(16))
RUNS = (0, 3, 15, 16, 17, 18, 16, 17, 18, 5, 16)

for s in range(3):
    dynamic("lengths.%d" % s, 10 + s, 257 + 5 * s, 3 + s, 4 + 5 * s, LITERALS, [0],
            note="code-length code lengths (border order, the rest zeroed), literal lengths only, all three tables built, decoder called")
for s in range(12):
    dynamic("runs.%d" % s, 20 + s, 260 + 3 * s, 2 + s, 19 - s % 8, RUNS, [0], k=(0, 3, 5, 9, 16, 27)[s % 6],
            note="repeat previous (16), short zero run (17), long zero run (18); a run past the total fails with -2")
for s in range(3):
    dynamic("count.%d" % s, 40 + s, (287, 288, 260)[s], (3, 3, 31)[s], 8, LITERALS, [0],
            note="more than 286 literal codes or 30 distance codes: -2 before any table is built")
for i, res in enumerate([[1], [M64], [5], [0, 1], [0, M64], [0, 0, 1], [0, 0, M64], [0, 0, M64 - 3], [0, 0, 1 << 63]]):
    dynamic("build.%d" % i, 50 + i, 258, 4, 10, LITERALS, res,
            note="the builder's result: nonzero is returned when negative, else -2, for each of the three tables")
for s in range(6):
    dynamic("exact.%d" % s, 70 + s, 257 + 5 * s, 1 + 3 * s, 4 + 2 * s, (), [0], exact=True, k=0,
            note="runs that end exactly at the total: a repeat after a zero run copies zero, after a literal copies it; all three tables built")

# ---- 0x25088: the link error growth check
ERR_REG = 0x9200000001680100
GROWTH_GP = gp_table({-31608: POOL, -32496: ERR_REG})


def growth_case(name, ports, far0, near0, far1, near1, byte32=1, near=0x1111, mode=0, fail_at=None, port=3, rec_a=1, rec_b=2, junk=0):
    direct = byte32 == 1 and near == 0
    count = lambda c: (c << 8) | (junk & 0xFFFFFFFFFFFF00FF)
    seq = [ports << 52, count(far0)] + ([] if direct else [count(near0)]) + [count(0)] * 64 + [count(far1)] + ([] if direct else [count(near1)])

    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_at:
            return (-1 - n % 9) & M64
        m.model.write(a[3], dword(seq[n]))
        return 0

    base = TBL + (rec_a << 10)
    init = [(base + 32, bytes([byte32])), (base + 36, word(0x1234)), (base + 192, b"\x81")]
    dev = {ERR_REG: [count(near0), count(near1)]} if direct else {}
    add(Scenario(name="diag_h5.router_link_error_growth_diag." + name, function=0x25088, args=(mode, TBL, rec_a, port, rec_b, near, 0x2222), ram=RAM,
                 regs={"gp": GP}, init=init + GROWTH_GP, dev=dev, out=[(TBL, 4096)],
                 stubs={0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x34ABC: Stub(ret=lambda m, a: 150 + (a[0] & 0xFF), args=1),
                        0x6280C: Stub(ret=lambda m, a: (a[0] << 16) | a[1], args=2), 0x69728: Stub(ret=lambda m, a: 0x7000 + (a[0] & 0xFF), args=1),
                        0x6967C: Stub(ret=0, args=3), 0x64258: Stub(ret=0, args=2)},
                 note="counts read from the far then the near side around 64 reads of 0x100; growth of 6 or more is reported, marks the records and returns a code"))


growth_case("mode2", 4, 0, 0, 0, 0, mode=2)
for i, (f0, n0, f1, n1) in enumerate([(0, 0, 0, 0), (5, 9, 10, 14), (5, 9, 11, 14), (5, 9, 10, 15), (5, 9, 11, 15), (255, 0, 255, 0), (0, 200, 0, 206),
                                      (10, 10, 4, 4), (250, 3, 255, 3), (0, 0, 6, 0), (0, 0, 5, 6)]):
    for byte32 in (1, 0, 7):
        for near in (0, 0x1111):
            growth_case("count%d.b%d.n%d" % (i, byte32, near != 0), (i * 3 + 1) % 16, f0, n0, f1, n1, byte32=byte32, near=near, port=i,
                        junk=0xFF000000FFFF0000 if i % 2 else 0)
for k in list(range(0, 8)) + [30, 65, 66, 67, 68]:
    for byte32, near in ((1, 0x1111), (0, 0x1111), (1, 0)):
        growth_case("fail%d.b%d.n%d" % (k, byte32, near != 0), 5, 3, 4, 3, 4, byte32=byte32, near=near, fail_at=k)
growth_case("same_record", 1, 1, 1, 9, 1, rec_a=2, rec_b=2)
growth_case("same_record_near", 2, 1, 1, 1, 9, rec_a=2, rec_b=2, byte32=0)
growth_case("port31", 15, 1, 1, 1, 9, byte32=0, port=31)
growth_case("port35", 0, 1, 1, 9, 1, byte32=0, port=35)
