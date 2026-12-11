"""Package ip35-router-r6 of the IP35 PROM rebuild: the route word field reader, the router walk reset, the cycle check over
the router links, the link count matrix and the next-hop matrix in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
The queue routines and the record comparison run as SGI's code; the print routine and the single-link cycle check are stubs.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


POOL = 0xC000_0000_1FC6_EFA8
POOL2 = 0xC000_0000_1FC7_6FA8
FLAG, SHIFTP, DEBUG = BUF + 0x1300, BUF + 0xC000, BUF + 0x1100
RECS, HOPS, NEXT, GROUPS, DIVS, TAB, LINKS, QUEUE = (BUF + 0x8000, BUF + 0x2000, BUF + 0x4000, BUF + 0x6000, BUF + 0x6100,
                                                    BUF + 0x6200, BUF + 0x6400, BUF + 0x6800)
NODES = 6

# ---- 0x27444: a four-bit field of a route word
rng = random.Random(0x27444)
for i, (w, n) in enumerate([(0x76543210, 0), (0x76543210, 3), (M64, 15), (M64, 16), (M64, 17), (0x1234, 64), (1 << 63, 15), (0xF0, 2)]
                           + [(rng.getrandbits(64), rng.getrandbits(rng.choice([4, 8, 64]))) for _ in range(12)]):
    add(Scenario(name="router.route_nibble.%d" % i, function=0x27444, args=(w, n),
                 note="field n of the route word counted in nibbles from the low end, the shift count taken modulo 64"))

# ---- 0x23578: reset the flags of every router record, then start the walk at one
for i in range(24):
    rng = random.Random(0x23578 + i)
    n = [0, 1, 2, 3, 4, 5, 6][i % 7]
    data = bytearray(rng.getrandbits(8) for _ in range(NODES * 1024))
    for r in range(NODES):
        data[r * 1024 + 32] = rng.choice([2, 2, 2, 1, 0])
    start = rng.randrange(NODES)
    add(Scenario(name="router.start_router_walk.%d" % i, function=0x23578, args=(RECS, QUEUE, start), ram=RAM, ret_bits=0,
                 init=[(RECS, bytes(data[:NODES * 1024])), (RECS + 8, word(n)), (QUEUE, bytes(rng.getrandbits(8) for _ in range(512)))],
                 out=[(RECS, NODES * 1024), (QUEUE, 512)], real=(0x23550, 0x23470),
                 note="bits 11:8 of the halfword at +38 set and the link flags cleared of each type-2 record, the start record marked, the queue restarted"))

# ---- 0x22a58: the cycle check over the links of the router records
for i in range(36):
    rng = random.Random(0x22A58 + i)
    n = [0, 1, 2, 3, NODES][i % 5]
    recs = bytearray(NODES * 1024)
    for r in range(NODES):
        o = r * 1024
        recs[o + 32] = rng.choice([2, 2, 2, 1])
        for p in range(8):
            recs[o + 64 + 16 * p:o + 66 + 16 * p] = half(rng.choice([-1, -1, rng.randrange(NODES), rng.randrange(NODES)]))
    recs[8:12] = word(n)
    table = bytes(rng.choice([0, 1, 1, 3]) for _ in range(NODES * 9 + 1))
    trigger = (rng.randrange(NODES), rng.randrange(1, 9)) if i % 3 == 0 else None
    code = rng.choice([1, 2, 7, 0x1000])

    def verdict(m, a, trigger=trigger, code=code):
        return code if trigger == (a[1], a[2]) else 0

    add(Scenario(name="router.check_routes_for_cycles.%d" % i, function=0x22A58, args=(RECS, TAB, LINKS), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31608, dword(POOL2)), (GP - 31560, dword(POOL)), (RECS, bytes(recs)), (TAB, table)],
                 stubs={0x67D4C: Stub(ret=0, args=3, view=lambda m, a: a[:3] if a[0] == POOL2 + 22320 else a[:2]),
                        0x20BE4: Stub(ret=verdict, args=7)},
                 note="a link that carries no traffic reported, else the cycle check on it, the first failure reported and returned as -1"))


# ---- 0x2270c: the link count matrix
def link_records(rng, n=NODES, flag_bits=True):
    recs = bytearray(n * 1024)
    for r in range(n):
        o = r * 1024
        recs[o + 32] = rng.choice([2, 2, 2, 2, 1])
        recs[o + 36] = rng.choice([0, 0, 0, 1])
        recs[o + 38:o + 40] = half(rng.getrandbits(16) if flag_bits else 0)
        for p in range(8):
            e = o + 64 + 16 * p
            recs[e:e + 2] = half(rng.choice([-1, rng.randrange(n), rng.randrange(n), rng.randrange(n)]))
            recs[e + 2] = rng.choice([0, 1, 0, 255])
    recs[8:12] = word(n)
    return recs


for i in range(60):
    rng = random.Random(0x2270C + i)
    n = NODES if i % 10 else rng.choice([0, 1, 2])
    recs = link_records(rng, NODES)
    recs[8:12] = word(n)
    kind = i % 2
    init = (i // 2) % 2
    flag = 0 if i % 3 else rng.choice([1, 5])
    groups = b"".join(word(rng.choice([1, 2, 2, 3])) for _ in range(NODES))
    hops = b"".join(word(rng.choice([0, 1, -1, 2, 3, -1])) for _ in range(NODES * 256))
    add(Scenario(name="router.compute_router_hop_counts.%d" % i, function=0x2270C, args=(RECS, kind, init, HOPS, GROUPS), ram=RAM, ret_bits=0,
                 regs={"gp": GP}, budget=400000,
                 init=[(GP - 31576, dword(FLAG)), (FLAG, word(flag)), (RECS, bytes(recs)), (GROUPS, groups), (HOPS, hops)],
                 out=[(HOPS, NODES * 1024)],
                 note="the matrix started when asked, a 1 for each link between two records of the kind, then the paths closed shortest first"))


# ---- 0x220a8: the next-hop matrix
def graph(rng, n, density):
    adj = [[False] * n for _ in range(n)]
    for a in range(n):
        for b in range(a + 1, n):
            if rng.random() < density:
                adj[a][b] = adj[b][a] = True
    return adj


def distances(adj, n):
    d = [[-1] * n for _ in range(n)]
    for s in range(n):
        d[s][s] = 0
        queue = [s]
        for v in queue:
            for w in range(n):
                if adj[v][w] and d[s][w] < 0:
                    d[s][w] = d[s][v] + 1
                    queue.append(w)
    return d


def matrix_bytes(rows, n):
    out = bytearray()
    for r in range(NODES):
        for c in range(256):
            out += word(rows[r][c] if r < n and c < n else -1)
    return bytes(out)


def i32(v):
    v &= 0xFFFFFFFF
    return v - (1 << 32) if v & 0x80000000 else v


def sx16(v):
    return v - 65536 if v & 0x8000 else v


def next_hops_model(n, types, w38, ids, dist, nxt, kind, flag, init, pick, divs, shift):
    """What 0x220a8 should leave in the next-hop matrix, or None where SGI's code would read what it never wrote or divide
    by zero (no neighbour passes its checks), which no scenario can ask about."""
    nxt = [row[:] for row in nxt]
    if init:
        nxt = [[i if i == j else -1 for j in range(n)] for i in range(n)]

    def kind_of(r):
        return 1 if flag == 0 and w38[r] & 1 else 0

    ok = [types[r] == 2 and kind_of(r) == kind for r in range(n)]
    for i in range(n):
        for j in range(n):
            if ok[i] and ok[j] and dist[i][j] == 1:
                nxt[i][j] = j
    for d in range(2, n):
        for i in range(n):
            for j in range(n):
                if dist[i][j] != d or not (ok[i] and ok[j]):
                    continue
                best, cands = -1, []
                for m in range(n):
                    if dist[i][m] != 1 or dist[m][j] != d - 1:
                        continue
                    path, at = [], m
                    while True:
                        path.append(at)
                        if not 0 <= at < n or len(path) > 12:
                            return None
                        at = nxt[at][j]
                        if at == j:
                            break
                    last = path[-1]
                    cur = nxt[i][last]
                    if path[0] != cur:
                        continue
                    k = 0
                    while True:
                        want = path[k + 1] if k + 1 < len(path) else -100
                        k += 1
                        if not 0 <= cur < n or k > 14:
                            return None
                        cur = nxt[cur][last]
                        if want != cur:
                            break
                    if k != len(path):
                        continue
                    score = i32(1 << shift) if (w38[i] ^ w38[m]) & 1 else sx16(ids[i]) ^ sx16(ids[m])
                    if best < score:
                        best, cands = score, [m]
                    elif score == best:
                        if not cands:
                            return None
                        cands.append(m)
                sel = 0 if flag == 0 else (w38[i] >> 12) & 7
                if not cands:
                    return None
                q = int(i32(pick) / divs[sel])
                r = q - int(q / len(cands)) * len(cands)
                if not 0 <= r < len(cands):
                    return None
                nxt[i][j] = cands[r]
    return nxt


def next_hop_scenario(i, name, kind, flag, debug, init, n):
    for attempt in range(400):
        rng = random.Random((0x220A8 * 8 + i) * 1000 + attempt)
        adj = graph(rng, n, rng.choice([0.3, 0.45, 0.6, 0.8]))
        dist = distances(adj, n)
        types = [2 if rng.random() < 0.9 else rng.choice([1, 2]) for _ in range(NODES)]
        w38 = [(rng.randrange(8) << 12) | (rng.getrandbits(8) << 1) | (kind if flag == 0 and rng.random() > 0.1 else rng.randrange(2)) for _ in range(NODES)]
        ids = [rng.choice([0x0001, 0x0002, 0x0003, 0x0102, 0x0080, 0xFF80, 0x0001, 0x0002]) for _ in range(NODES)]
        nxt = [[-1] * n for _ in range(n)]
        for c in range(n):
            order = list(range(n))
            rng.shuffle(order)
            order.remove(c)
            order.insert(0, c)
            for k, a in enumerate(order):
                nxt[a][c] = c if k == 0 else rng.choice(order[:k])
        divs = [rng.choice([1, 2, 3, 5, 7]) for _ in range(8)]
        pick = rng.choice([0, 1, 5, 12, 100, 0x7FFFFFFF, 0xFFFFFFFF, rng.getrandbits(32), rng.getrandbits(8)])
        shift = rng.choice([7, 5, 3, 30, 31])
        if next_hops_model(n, types, w38, ids, dist, nxt, kind, flag, init, pick, divs, shift) is None:
            continue
        recs = bytearray(NODES * 1024)
        for r in range(NODES):
            o = r * 1024
            recs[o + 32] = types[r]
            recs[o + 34:o + 36] = half(ids[r])
            recs[o + 38:o + 40] = half(w38[r])
        recs[8:12] = word(n)
        init_blob = [(GP - 31576, dword(FLAG)), (FLAG, word(flag)), (GP - 31528, dword(SHIFTP)), (SHIFTP + 7244, word(shift)),
                     (GP - 31536, dword(DEBUG)), (DEBUG, word(debug)), (GP - 31560, dword(POOL)), (GP - 31608, dword(POOL2)),
                     (RECS, bytes(recs)), (HOPS, matrix_bytes(dist, n)), (DIVS, b"".join(word(v) for v in divs)),
                     (NEXT, matrix_bytes(nxt, n))]
        return Scenario(name=name, function=0x220A8, args=(RECS, kind, init, HOPS, NEXT, pick, DIVS), ram=RAM, ret_bits=0, regs={"gp": GP},
                        budget=1_500_000, init=init_blob, out=[(NEXT, NODES * 1024)], real=(0x21934,),
                        stubs={0x67D4C: Stub(ret=0, args=4, view=lambda m, a: a[:4] if a[0] == POOL2 + 21768 else a[:2] if a[0] == POOL + 9408 else a[:1])},
                        note="the hop of each pair one link apart set, then of each pair d links apart chosen among the neighbours d-1 links from the far record")
    return None


for i in range(72):
    rng = random.Random(0xAA + i)
    n = [NODES, NODES, 5, 4, 3, 2, 1, 0, NODES][i % 9]
    flag = 0 if i % 4 else rng.choice([1, 9])
    scn = next_hop_scenario(i, "router.compute_router_next_hops.%d" % i, rng.randrange(2) if flag == 0 else (0 if i % 8 else 1), flag, (i // 3) % 2,
                            i % 2, n)
    if scn:
        add(scn)
