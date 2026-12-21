"""Coverage-guided input generation for one routine, run on SGI's bytes.

An input is kept when it reaches an instruction or a branch outcome (taken, not taken) nothing before it reached. The corpus is
then reduced to a small covering set, topped up with random inputs, and each input cut down to the bytes the run read.
"""
import dataclasses
import random
import re

import mips
from inputs import ARENA, ARENA_SIZE, Input, ranges
from machine import Cov, Machine, StubSpec

M32 = 0xFFFFFFFF
PRINTF = re.compile(r"printf|scanf")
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

    @property
    def n_features(self):
        return len(self.cfg.insns) + 2 * len(self.cfg.branches)


def make_ctx(image, fn, arity_cache=None):
    size = image.sizes()[fn]
    names = image.names()
    cfg = mips.build_cfg(image.fetch, fn, size)
    cache = arity_cache if arity_cache is not None else {}
    sizes = image.sizes()
    entries = sorted(sizes)
    stubs = {}
    targets = set(entries) | set(cfg.calls.values())
    for t in targets:
        if t == fn and t not in cfg.calls.values():
            continue
        if t not in cache:
            ssz = sizes.get(t)
            if ssz is None:
                nxt = [e for e in entries if e > t]
                ssz = min((nxt[0] - t) if nxt else 0x100, 0x400)
            try:
                cache[t] = mips.arity(image.fetch, t, ssz)[0] if image.base <= t < image.base + image.size else 4
            except Exception:
                cache[t] = 4
        stubs[t] = StubSpec(cache[t], bool(PRINTF.search(names.get(t) or "")))
    ar, used = mips.arity(image.fetch, fn, size)
    has_call = bool(cfg.calls or cfg.indirect)
    used = {4, 5, 6, 7} if has_call or ar >= 3 else used | {4}
    consts = mips.constants(cfg)
    gl = mips.global_refs(cfg, lambda ea: image.code_end <= ea < image.base + image.size or (ea & 0x1FFFFFFF) < 0x10000)
    return Ctx(image, fn, size, cfg, stubs, sorted(set(BASE_DICT) | set(consts)), {u - 4 for u in used}, names.get(fn) or "", gl, mips.pointer_args(cfg))


# -- input generation

def text_chunk(rng, n):
    s = bytes(rng.choice(b"abcxyzABCXYZ019 .:/-_%") for _ in range(rng.randrange(1, max(2, n))))
    return s + b"\0"


def fill_arena(rng, ar):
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
            for j in range(i, min(i + n, len(ar)) - 3, 4):
                ar[j:j + 4] = (ARENA + rng.randrange(0, ARENA_SIZE, 4)).to_bytes(4, "big")
        elif kind == "ones":
            ar[i:i + min(n, len(ar) - i)] = b"\xff" * min(n, len(ar) - i)
        elif kind == "ramp":
            for j in range(i, min(i + n, len(ar))):
                ar[j] = (j - i) & 0xFF
        i += n


def arena_ptr(rng):
    return ARENA + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200) + rng.choice((0, 0, 0, 0, 4, 8, 16))


def arg_value(rng, ctx, k=None):
    if k in ctx.ptrs and rng.random() < 0.8:
        return arena_ptr(rng)
    r = rng.random()
    if r < 0.30:
        return rng.choice(ctx.dictionary)
    if r < 0.60:
        return ARENA + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200) + rng.choice((0, 0, 0, 1, 2, 3, 4, 8))
    if r < 0.75:
        return (rng.choice(ctx.dictionary) + rng.choice((-1, 1, -4, 4))) & M32
    if r < 0.85:
        return rng.randrange(0, 0x100)
    return rng.getrandbits(32)


def ret_pair(rng, ctx):
    r = rng.random()
    if r < 0.6:
        return rng.choice(ctx.dictionary[:12] + [0, 1, 0xFFFFFFFF]), rng.choice((0, 0, 1))
    if r < 0.8:
        return ARENA + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200), 0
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
    v = (ARENA + 0x200 * rng.randrange(0, ARENA_SIZE // 0x200)) if r < 0.55 else rng.choice(ctx.dictionary) if r < 0.9 else rng.getrandbits(32)
    return (v & M32).to_bytes(4, "big").rjust(size, b"\0")[-size:] if size <= 4 else bytes(4) + (v & M32).to_bytes(4, "big")


def seed_globals(rng, ctx, inp):
    for ea, size, is_store in ctx.globals:
        if not is_store and rng.random() < 0.6:
            inp.fw[ea] = global_value(rng, ctx, size)


def fresh(rng, ctx):
    inp = Input()
    seed_globals(rng, ctx, inp)
    for k in range(4):
        inp.args[k] = arg_value(rng, ctx, k) if k in ctx.used else 0
    fill_arena(rng, inp.arena)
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
        dst = (dst + rng.choice((0, 0, 0, 1, -1))) & M32
        sites = [("a", i) for i, v in enumerate(inp.args) if v & M32 == src]
        sites += [("c", (t, i)) for t, lst in inp.calls.items() for i, (v0, v1) in enumerate(lst) if v0 & M32 == src]
        sites += [("d", i) for i, v in enumerate(inp.dev) if v & M32 == src]
        for g in reads:
            if ARENA <= g < ARENA + ARENA_SIZE:
                o = g - ARENA
                for w, size in ((src.to_bytes(4, "big"), 4), (src.to_bytes(4, "big")[2:], 2), (src.to_bytes(4, "big")[3:], 1)):
                    if src < (1 << (8 * size)):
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
        else:
            o, size = at
            inp.arena[o:o + size] = (dst & ((1 << (8 * size)) - 1)).to_bytes(size, "big")
        return True
    if ctx.used:
        inp.args[rng.choice(sorted(ctx.used))] = (rng.choice((x, y)) + rng.choice((0, 1, -1))) & M32
        return True
    return False


def repair(rng, inp, bad, reads):
    """A load or store faulted through a register holding `bad`: put an arena pointer wherever the input holds that value."""
    sites = [("a", i) for i, v in enumerate(inp.args) if v & M32 == bad]
    sites += [("c", (t, i)) for t, lst in inp.calls.items() for i, (v0, v1) in enumerate(lst) if v0 & M32 == bad]
    sites += [("f", a) for a, b in inp.fw.items() if len(b) == 4 and int.from_bytes(b, "big") == bad]
    for g in reads:
        if ARENA <= g < ARENA + ARENA_SIZE:
            o = g - ARENA
            for off in (0, 4):
                if int.from_bytes(inp.arena[o + off:o + off + 4], "big") == bad:
                    sites.append(("m", o + off))
    if not sites:
        return False
    kind, at = rng.choice(sites)
    p = arena_ptr(rng)
    if kind == "a":
        inp.args[at] = p
    elif kind == "c":
        t, i = at
        inp.calls[t][i] = (p, inp.calls[t][i][1])
    elif kind == "f":
        inp.fw[at] = p.to_bytes(4, "big")
    else:
        inp.arena[at:at + 4] = p.to_bytes(4, "big")
    return True


def mutate(rng, ctx, parent, reads, eas=(), cmps=(), fault=None):
    inp = parent.copy()
    if fault and rng.random() < 0.6 and repair(rng, inp, fault[1], reads):
        return inp
    if cmps and rng.random() < 0.4:
        input_to_state(rng, ctx, inp, cmps, reads)
        if rng.random() < 0.6:
            return inp
    for _ in range(rng.choice((1, 1, 2, 3))):
        k = rng.randrange(9)
        if k == 0 and ctx.used:
            i = rng.choice(sorted(ctx.used))
            inp.args[i] = arg_value(rng, ctx, i)
        elif k == 1 and ctx.used:
            i = rng.choice(sorted(ctx.used))
            v = inp.args[i]
            inp.args[i] = rng.choice((v + 1, v - 1, v ^ (1 << rng.randrange(32)), v + 4, v - 4, v >> 1, v << 1, ~v)) & M32
        elif k in (2, 3):
            # a pointer argument's slot or the granules the last run read
            anchors = [a - ARENA for a in inp.args if ARENA <= a < ARENA + ARENA_SIZE] + [g - ARENA for g in reads if ARENA <= g < ARENA + ARENA_SIZE]
            off = (rng.choice(anchors) if anchors else rng.randrange(ARENA_SIZE)) + rng.choice((0, 0, 1, 2, 3, 4, 8, 16, -4, -8))
            off = max(0, min(ARENA_SIZE - 8, off))
            if k == 2:
                inp.arena[off] = rng.choice((0, 0xFF, rng.randrange(256), (inp.arena[off] + rng.choice((1, -1))) & 0xFF))
            else:
                inp.arena[off:off + 4] = (rng.choice(ctx.dictionary) if rng.random() < 0.7 else ARENA + 0x200 * rng.randrange(16)).to_bytes(4, "big")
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
            cand = [(ea, n) for ea, n in eas if ctx.image.code_end <= ea < ctx.image.base + ctx.image.size or (ea & 0x1FFFFFFF) < 0x10000] + [(ea, n) for ea, n, st in ctx.globals if not st]
            if cand:
                ea, n = rng.choice(cand)
                inp.fw[ea] = global_value(rng, ctx, n)
        elif k == 8:
            inp.dev = []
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


def features(cov):
    return frozenset(cov.pcs) | frozenset(("b", a, t) for a, t in cov.branches)


def execute(machine, ctx, inp, budget=20000):
    cov = Cov()
    res = machine.run_sgi(inp, ctx.fn, ctx.size, ctx.stubs, budget, ctx.cfg, cov)
    return res, cov


def campaign(machine, ctx, seed, max_execs=500, patience=250, extra=()):
    """Run the loop; return (entries kept, number of executions). `extra` are inputs to try first (symbolic or hand-written)."""
    rng = random.Random((seed << 32) ^ ctx.fn)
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
            inp, src = mutate(rng, ctx, parent.inp, parent.reads, parent.eas, parent.cmps, parent.result.fault), "fuzz"
        execs += 1
        res, cov = execute(machine, ctx, inp)
        f = features(cov)
        new, new_clean = f - seen, res.clean and (f - seen_clean)
        if new or new_clean:
            seen |= f
            if res.clean:
                seen_clean |= f
            entries.append(Entry(inp, res, cov, f, res.clean, frozenset(cov.reads), src, frozenset(cov.eas), frozenset(cov.cmps)))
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
    rng = random.Random((seed << 32) ^ ctx.fn ^ 0x5EED)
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
    keep = {g for g in e.reads if ARENA <= g < ARENA + ARENA_SIZE}
    mem = [(a, b) for a, b in ranges(keep, inp.arena, ARENA) if any(b)]
    n_dev = sum(1 for x in ev if x[0] == "R")
    n_calls = {}
    for x in ev:
        if x[0] == "C":
            n_calls[x[1]] = n_calls.get(x[1], 0) + 1
    small = Input(list(inp.args), bytearray(ARENA_SIZE), {a: b for a, b in inp.fw.items() if any(g in e.reads for g in range(a & ~7, a + len(b), 8))},
                  inp.dev[:n_dev], {k: v[:n] for k, n in n_calls.items() for v in [inp.calls.get(k)] if v}, list(inp.stack), dict(inp.regs))
    for a, b in mem:
        small.arena[a - ARENA:a - ARENA + len(b)] = b
    res, _ = execute(machine, ctx, small)
    if res.events == e.result.events and res.v0 == e.result.v0 and res.end == e.result.end:
        return small, mem, res
    return None
