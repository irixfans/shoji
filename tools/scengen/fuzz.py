"""Coverage-guided input generation for one routine, run on SGI's bytes.

An input is kept when it reaches an instruction or a branch outcome (taken, not taken) nothing before it reached. The corpus is
then reduced to a small covering set, topped up with random inputs, and each input cut down to the bytes the run read.
"""
import dataclasses

import mips
from inputs import ARENA_SIZE, Input, arena_of, ranges
from machine import Cov, Machine, StubSpec, stub_for
from rng import Rng

M32 = 0xFFFFFFFF
BASE_DICT = [0, 1, 2, 3, 4, 5, 7, 8, 9, 0xA, 0xF, 0x10, 0x1F, 0x20, 0x30, 0x39, 0x41, 0x5A, 0x61, 0x7A, 0x7F, 0x80, 0xFF, 0x100, 0x1FF, 0x400,
             0x1000, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFF00, 0xFFFF0000, 0x55555555, 0xAAAAAAAA]


@dataclasses.dataclass
class Ctx:
    image: object
    fn: int
    size: int
    cfg: object
    stubs: dict
    dictionary: list
    used: set
    name: str = ""
    globals: list = dataclasses.field(default_factory=list)    # (address, bytes, is_store) of the firmware data it touches by fixed address
    ptrs: set = dataclasses.field(default_factory=set)         # arguments it uses as the base of a load or store
    wide: bool = False                                         # an n64 image: 64-bit words, eight argument registers
    arena: int = 0x80200000                                    # the arena's address as a register holds it

    @property
    def mask(self):
        return 0xFFFFFFFFFFFFFFFF if self.wide else M32

    @property
    def wbytes(self):
        return 8 if self.wide else 4

    @property
    def nargs(self):
        return 8 if self.wide else 4

    @property
    def n_features(self):
        return len(self.cfg.insns) + 2 * len(self.cfg.branches)


def make_ctx(image, fn, arity_cache=None):
    size = image.sizes()[fn]
    names = image.names()
    cfg = mips.build_cfg(image.fetch, fn, size)
    cache = arity_cache if arity_cache is not None else {}
    entries = sorted(image.sizes())
    stubs = {}
    for t in (set(entries) & image.called()) | set(cfg.calls.values()):
        if t != fn:      # a routine that calls itself recurses for real, as the lifted build does
            stubs[t] = stub_for(image, t, cache)
    ar, used = mips.arity(image.fetch, fn, size, image.nargs)
    has_call = bool(cfg.calls or cfg.indirect)
    used = set(range(4, 4 + image.nargs)) if has_call or ar >= 3 else used | {4}
    consts = mips.constants(cfg, image.wide)
    gl = mips.global_refs(cfg, image.is_static, image.wide)
    dictionary = set(BASE_DICT) | set(consts)
    if image.wide:
        dictionary |= {v | 0xFFFFFFFF00000000 for v in BASE_DICT if v & 0x80000000} | {0x7FFFFFFFFFFFFFFF, 0x8000000000000000, 0xFFFFFFFFFFFFFFFF}
    return Ctx(image, fn, size, cfg, stubs, sorted(dictionary), {u - 4 for u in used}, names.get(fn) or "", gl, mips.pointer_args(cfg, image.nargs),
               image.wide, arena_of(image.wide))


# -- input generation

def text_chunk(rng, n):
    s = bytes(rng.choice(b"abcxyzABCXYZ019 .:/-_%") for _ in range(rng.randrange(1, max(2, n))))
    return s + b"\0"


def fill_arena(rng, ar, ctx):
    i = 0
    while i < len(ar):
        n = rng.choice((8, 16, 32, 64, 128))
        kind = rng.choice(("zero", "zero", "text", "small", "rand", "ptr", "ones", "ramp"))
        if kind == "text":
            t = text_chunk(rng, n)[:min(n, len(ar) - i)]
            ar[i:i + len(t)] = t
        elif kind == "small":
            for j in range(i, min(i + n, len(ar)) - 3, 4):
                ar[j:j + 4] = rng.choice((0, 1, 2, 3, 4, 8, 16, 0xFF, 0x100, rng.randrange(0, 64))).to_bytes(4, "big")
        elif kind == "rand":
            for j in range(i, min(i + n, len(ar))):
                ar[j] = rng.randrange(256)
        elif kind == "ptr":
            for j in range(i, min(i + n, len(ar)) - 3, ctx.wbytes):
                ar[j:j + ctx.wbytes] = (ctx.arena + rng.randrange(0, ARENA_SIZE, 4)).to_bytes(ctx.wbytes, "big")
        elif kind == "ones":
            ar[i:i + min(n, len(ar) - i)] = b"\xff" * min(n, len(ar) - i)
        elif kind == "ramp":
            for j in range(i, min(i + n, len(ar))):
                ar[j] = (j - i) & 0xFF
        i += n


def arena_ptr(rng, ctx):
    return ctx.arena + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200) + rng.choice((0, 0, 0, 0, 4, 8, 16))


def arg_value(rng, ctx, k=None):
    if k in ctx.ptrs and rng.random() < 0.8:
        return arena_ptr(rng, ctx)
    r = rng.random()
    if r < 0.30:
        return rng.choice(ctx.dictionary)
    if r < 0.60:
        return ctx.arena + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200) + rng.choice((0, 0, 0, 1, 2, 3, 4, 8))
    if r < 0.75:
        return (rng.choice(ctx.dictionary) + rng.choice((-1, 1, -4, 4))) & ctx.mask
    if r < 0.85:
        return rng.randrange(0, 0x100)
    return rng.getrandbits(32) if not ctx.wide else rng.getrandbits(64)


def ret_pair(rng, ctx):
    r = rng.random()
    if r < 0.6:
        return rng.choice(ctx.dictionary[:12] + [0, 1, 0xFFFFFFFF]), rng.choice((0, 0, 1))
    if r < 0.8:
        return ctx.arena + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200), 0
    return rng.getrandbits(32), rng.getrandbits(32)


def dev_value(rng, ctx):
    r = rng.random()
    if r < 0.6:
        return rng.choice(ctx.dictionary)
    if r < 0.8:
        return 1 << rng.randrange(32)
    return rng.getrandbits(32)


def global_value(rng, ctx, size):
    """What to put in a firmware global the routine loads: usually a pointer into the arena, since the image holds the zero its boot code fills in."""
    r = rng.random()
    v = (ctx.arena + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200)) if r < 0.55 else rng.choice(ctx.dictionary) if r < 0.9 else rng.getrandbits(32)
    if ctx.wide:
        return (v & ctx.mask).to_bytes(8, "big")[-size:]
    return (v & M32).to_bytes(4, "big").rjust(size, b"\0")[-size:] if size <= 4 else bytes(4) + (v & M32).to_bytes(4, "big")


def seed_globals(rng, ctx, inp):
    for ea, size, is_store in ctx.globals:
        if not is_store and rng.random() < 0.6:
            inp.fw[ea] = global_value(rng, ctx, size)


def fresh(rng, ctx):
    inp = Input()
    seed_globals(rng, ctx, inp)
    inp.args = [0] * ctx.nargs
    for k in range(ctx.nargs):
        inp.args[k] = arg_value(rng, ctx, k) if k in ctx.used else 0
    fill_arena(rng, inp.arena, ctx)
    n = rng.choice((0, 2, 4, 8))
    inp.dev = [dev_value(rng, ctx) for _ in range(n)]
    for t in ctx.stubs:
        if rng.random() < 0.8:
            inp.calls[t] = [ret_pair(rng, ctx) for _ in range(rng.choice((1, 2, 3)))]
    return inp


def input_to_state(rng, ctx, inp, cmps, reads):
    """Make a compare the run saw come out the other way: find an operand's value in the input (an argument, a callee result, a device
    value, an arena byte or word that was read) and put the other operand there."""
    cmps = sorted(cmps)
    if not cmps:
        return False
    x, y = rng.choice(cmps)
    for src, dst in rng.sample([(x, y), (y, x)], 2):
        mask = ctx.mask
        dst = (dst + rng.choice((0, 0, 0, 1, -1))) & mask
        sites = [("a", i) for i, v in enumerate(inp.args) if v & mask == src]
        sites += [("c", (t, i)) for t, lst in inp.calls.items() for i, (v0, v1) in enumerate(lst) if v0 & mask == src]
        sites += [("d", i) for i, v in enumerate(inp.dev) if v & mask == src]
        sites += [("e", (a, s, i)) for a, st in inp.devat.items() for s, vs in st.items() for i, v in enumerate(vs) if v & mask == src]
        for g in reads:
            if ctx.arena <= g < ctx.arena + ARENA_SIZE:
                o = g - ctx.arena
                for size in ((8, 4, 2, 1) if ctx.wide else (4, 2, 1)):
                    if src < (1 << (8 * size)):
                        w = src.to_bytes(size, "big")
                        for off in range(0, 8 - size + 1):
                            if inp.arena[o + off:o + off + size] == w and (src or size == 4):
                                sites.append(("m", (o + off, size)))
        if not sites:
            continue
        kind, at = rng.choice(sites)
        if kind == "a":
            inp.args[at] = dst
        elif kind == "c":
            t, i = at
            inp.calls[t][i] = (dst, inp.calls[t][i][1])
        elif kind == "d":
            inp.dev[at] = dst
        elif kind == "e":
            inp.devat[at[0]][at[1]][at[2]] = dst
        else:
            o, size = at
            inp.arena[o:o + size] = (dst & ((1 << (8 * size)) - 1)).to_bytes(size, "big")
        return True
    if ctx.used:
        inp.args[rng.choice(sorted(ctx.used))] = (rng.choice((x, y)) + rng.choice((0, 1, -1))) & mask
        return True
    return False


def repair(rng, ctx, inp, bad, reads):
    """A load or store faulted through a register holding `bad`: put an arena pointer wherever the input holds that value."""
    mask, wb = ctx.mask, ctx.wbytes
    sites = [("a", i) for i, v in enumerate(inp.args) if v & mask == bad]
    sites += [("c", (t, i)) for t, lst in inp.calls.items() for i, (v0, v1) in enumerate(lst) if v0 & mask == bad]
    sites += [("f", a) for a, b in inp.fw.items() if len(b) == wb and int.from_bytes(b, "big") == bad]
    for g in reads:
        if ctx.arena <= g < ctx.arena + ARENA_SIZE:
            o = g - ctx.arena
            for off in ((0,) if ctx.wide else (0, 4)):
                if int.from_bytes(inp.arena[o + off:o + off + wb], "big") == bad:
                    sites.append(("m", o + off))
    if not sites:
        return False
    kind, at = rng.choice(sites)
    p = arena_ptr(rng, ctx)
    if kind == "a":
        inp.args[at] = p
    elif kind == "c":
        t, i = at
        inp.calls[t][i] = (p, inp.calls[t][i][1])
    elif kind == "f":
        inp.fw[at] = p.to_bytes(wb, "big")
    else:
        inp.arena[at:at + wb] = p.to_bytes(wb, "big")
    return True


def devlog(events):
    """[(address, device writes so far, index among the reads of that address in that state)] for each device read of a run: the keys of an
    input's `devat`."""
    writes, reads, out = 0, {}, []
    for e in events:
        if e[0] == "W":
            writes += 1
        elif e[0] == "R":
            s = writes
            out.append((e[1], s, reads.get((e[1], s), 0)))
            reads[(e[1], s)] = reads.get((e[1], s), 0) + 1
    return tuple(out)


def mutate(rng, ctx, parent, reads, eas=(), cmps=(), fault=None, devs=()):
    inp = parent.copy()
    if fault and rng.random() < 0.6 and repair(rng, ctx, inp, fault[1], reads):
        return inp
    if cmps and rng.random() < 0.4:
        input_to_state(rng, ctx, inp, cmps, reads)
        if rng.random() < 0.6:
            return inp
    for _ in range(rng.choice((1, 1, 2, 3))):
        k = rng.randrange(10)
        if k == 0 and ctx.used:
            i = rng.choice(sorted(ctx.used))
            inp.args[i] = arg_value(rng, ctx, i)
        elif k == 1 and ctx.used:
            i = rng.choice(sorted(ctx.used))
            v = inp.args[i]
            inp.args[i] = rng.choice((v + 1, v - 1, v ^ (1 << rng.randrange(8 * ctx.wbytes)), v + 4, v - 4, v >> 1, v << 1, ~v)) & ctx.mask
        elif k in (2, 3):
            # a pointer argument's slot or the granules the last run read
            anchors = [a - ctx.arena for a in inp.args if ctx.arena <= a < ctx.arena + ARENA_SIZE] + [g - ctx.arena for g in reads if ctx.arena <= g < ctx.arena + ARENA_SIZE]
            off = (rng.choice(anchors) if anchors else rng.randrange(ARENA_SIZE)) + rng.choice((0, 0, 1, 2, 3, 4, 8, 16, -4, -8))
            off = max(0, min(ARENA_SIZE - 8, off))
            if k == 2:
                inp.arena[off] = rng.choice((0, 0xFF, rng.randrange(256), (inp.arena[off] + rng.choice((1, -1))) & 0xFF))
            else:
                inp.arena[off:off + ctx.wbytes] = ((rng.choice(ctx.dictionary) if rng.random() < 0.7 else ctx.arena + 0x200 * rng.randrange(16)) & ctx.mask).to_bytes(ctx.wbytes, "big")
        elif k == 4:
            off = rng.randrange(0, ARENA_SIZE - 64)
            n = rng.choice((8, 16, 32, 64))
            src = rng.randrange(0, ARENA_SIZE - n)
            inp.arena[off:off + n] = inp.arena[src:src + n]
        elif k == 5:
            if inp.dev and rng.random() < 0.7:
                inp.dev[rng.randrange(len(inp.dev))] = dev_value(rng, ctx)
            else:
                inp.dev.insert(rng.randrange(len(inp.dev) + 1), dev_value(rng, ctx))
                del inp.dev[16:]
        elif k == 6 and ctx.stubs:
            t = rng.choice(sorted(ctx.stubs))
            lst = inp.calls.setdefault(t, [])
            if lst and rng.random() < 0.7:
                lst[rng.randrange(len(lst))] = ret_pair(rng, ctx)
            else:
                lst.append(ret_pair(rng, ctx))
                del lst[8:]
        elif k == 7:
            cand = [(ea, n) for ea, n in eas if ctx.image.is_static(ea)] + [(ea, n) for ea, n, st in ctx.globals if not st]
            if cand:
                ea, n = rng.choice(cand)
                inp.fw[ea] = global_value(rng, ctx, n)
        elif k == 8:
            inp.dev = []
        elif k == 9 and devs:
            a, st, i = rng.choice(devs)
            lst = inp.devat.setdefault(a, {}).setdefault(st, [])
            lst.extend(dev_value(rng, ctx) for _ in range(i + 1 - len(lst)))
            lst[i] = dev_value(rng, ctx)
            del lst[16:]
    return inp


# -- the campaign

@dataclasses.dataclass
class Entry:
    inp: Input
    result: object
    cov: Cov
    feats: frozenset
    clean: bool
    reads: frozenset
    src: str = "fuzz"
    eas: frozenset = frozenset()
    cmps: frozenset = frozenset()
    devs: tuple = ()


def features(cov):
    return frozenset(cov.pcs) | frozenset(("b", a, t) for a, t in cov.branches)


def execute(machine, ctx, inp, budget=20000):
    cov = Cov()
    res = machine.run_sgi(inp, ctx.fn, ctx.size, ctx.stubs, budget, ctx.cfg, cov)
    return res, cov


def campaign(machine, ctx, seed, max_execs=500, patience=250, extra=()):
    """Run the loop; return (entries kept, number of executions). `extra` are inputs to try first (symbolic or hand-written)."""
    rng = Rng((seed << 32) ^ ctx.fn)
    seen, seen_clean, entries, execs = set(), set(), [], 0
    total = ctx.n_features
    last_gain = 0
    todo = list(extra)
    while execs < max_execs:
        if todo:
            inp, src = todo.pop(0), "angr"
        elif not entries or rng.random() < 0.15:
            inp, src = fresh(rng, ctx), "fuzz"
        else:
            parent = entries[-1] if rng.random() < 0.4 else rng.choice(entries)
            inp, src = mutate(rng, ctx, parent.inp, parent.reads, parent.eas, parent.cmps, parent.result.fault, parent.devs), "fuzz"
        execs += 1
        res, cov = execute(machine, ctx, inp)
        f = features(cov)
        new, new_clean = f - seen, res.clean and (f - seen_clean)
        if new or new_clean:
            seen |= f
            if res.clean:
                seen_clean |= f
            entries.append(Entry(inp, res, cov, f, res.clean, frozenset(cov.reads), src, frozenset(cov.eas), frozenset(cov.cmps), devlog(res.events)))
            last_gain = execs
        if len(seen_clean) >= total:
            break
        if execs - last_gain >= patience and execs >= 100:
            break
    return entries, execs


def select(entries, cap=24):
    """A small set of clean entries with the same coverage: greedy by new features."""
    pool = [e for e in entries if e.clean]
    covered, out = set(), []
    while pool and len(out) < cap:
        best = max(pool, key=lambda e: len(e.feats - covered))
        if not (best.feats - covered):
            break
        out.append(best)
        covered |= best.feats
        pool.remove(best)
    return out


def topup(machine, ctx, chosen, seed, want, have_keys, tries=200):
    """Add plain random clean inputs until `want` entries exist: a routine with one path still sees several values."""
    rng = Rng((seed << 32) ^ ctx.fn ^ 0x5EED)
    out = list(chosen)
    keys = set(have_keys) | {e.inp.key() for e in out}
    for _ in range(tries):
        if len(out) >= want:
            break
        inp = fresh(rng, ctx)
        if inp.key() in keys:
            continue
        res, cov = execute(machine, ctx, inp)
        if res.clean:
            keys.add(inp.key())
            out.append(Entry(inp, res, cov, features(cov), True, frozenset(cov.reads), "random", frozenset(cov.eas), frozenset(cov.cmps)))
    return out


def minimize(machine, ctx, e):
    """The input cut down to what the run used: the arena granules it read (nonzero ones), the firmware overrides it read, the device values
    and callee results it consumed. None when the cut changes the run."""
    inp, ev = e.inp, e.result.events
    keep = {g for g in e.reads if ctx.arena <= g < ctx.arena + ARENA_SIZE}
    mem = [(a, b) for a, b in ranges(keep, inp.arena, ctx.arena) if any(b)]
    n_dev = sum(1 for x in ev if x[0] == "R")
    n_calls = {}
    for x in ev:
        if x[0] == "C":
            n_calls[x[1]] = n_calls.get(x[1], 0) + 1
    small = Input(list(inp.args), bytearray(ARENA_SIZE), {a: b for a, b in inp.fw.items() if any(g in e.reads for g in range(a & ~7, a + len(b), 8))},
                  inp.dev[:n_dev], {k: v[:n] for k, n in n_calls.items() for v in [inp.calls.get(k)] if v}, list(inp.stack), dict(inp.regs),
                  {a: {s: list(v) for s, v in st.items()} for a, st in inp.devat.items() if any(x[0] == "R" and x[1] == a for x in ev)})
    for a, b in mem:
        small.arena[a - ctx.arena:a - ctx.arena + len(b)] = b
    res, _ = execute(machine, ctx, small)
    if res.events == e.result.events and res.v0 == e.result.v0 and res.end == e.result.end:
        return small, mem, res
    return None
