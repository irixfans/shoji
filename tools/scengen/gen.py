"""Generate, replay and score the scenario files of a set of routines."""
import json
import multiprocessing
import os
import time

import fuzz
import image as imagemod
import inputs
import scenario
from inputs import ARENA, ARENA_SIZE, Input, ranges
from machine import Machine

MIN_DEV, MIN_HELD = 6, 4          # a routine with one path still gets this many inputs (different values)
CAP_DEV, CAP_HELD = 24, 12

_G = {}


def _init(bench, chips):
    """Per process: a machine on the image (loaded once in the parent for a pool, so a bad path fails there and not in a respawn loop)."""
    if "image" not in _G:
        _G["image"] = imagemod.load_o2fw(bench, chips)
    _G["machine"] = Machine(_G["image"])
    _G["arity"] = {}


def _full_arena(inp):
    g = {a for a in range(ARENA, ARENA + ARENA_SIZE, 8) if any(inp.arena[a - ARENA:a - ARENA + 8])}
    return ranges(g, inp.arena, ARENA)


def finalize(machine, ctx, entries, set_, prefix):
    out = []
    for i, e in enumerate(entries):
        m = fuzz.minimize(machine, ctx, e)
        if m is None:
            inp, mem, res = e.inp, _full_arena(e.inp), e.result
        else:
            inp, mem, res = m
        out.append(scenario.scenario("%s%d" % (prefix, i), set_, e.src, inp, mem, res))
    return out


def distinct(scenarios):
    seen, out = set(), []
    for s in scenarios:
        k = json.dumps(s["input"], sort_keys=True)
        if k not in seen:
            seen.add(k)
            out.append(s)
    return out


def generate_routine(fn, seed=1, max_execs=500, patience=250, symbolic=0.0):
    """The scenario file (a dict) of the routine at `fn`: the development set, then a held-out set from an independent campaign."""
    img, m = _G["image"], _G["machine"]
    ctx = fuzz.make_ctx(img, fn, _G["arity"])
    t0 = time.time()
    ents, n1 = fuzz.campaign(m, ctx, seed, max_execs, patience)
    extra = []
    if symbolic:
        import symbolic as sym
        extra = sym.paths(img, ctx, ents, symbolic)
        if extra:
            more, n = fuzz.campaign(m, ctx, seed + 7, len(extra) + 1, len(extra) + 1, extra=extra[0::2])
            ents += more
    dev = fuzz.topup(m, ctx, fuzz.select(ents, CAP_DEV), seed, MIN_DEV, ())
    dev_keys = {e.inp.key() for e in dev}
    ents2, n2 = fuzz.campaign(m, ctx, seed + 1000003, max_execs // 2, patience // 2, extra=extra[1::2][:8])
    held = [e for e in fuzz.select(ents2, CAP_HELD) if e.inp.key() not in dev_keys]
    held = fuzz.topup(m, ctx, held, seed + 1000003, MIN_HELD, dev_keys)
    scenarios = finalize(m, ctx, dev, "dev", "dev-") + finalize(m, ctx, held, "held", "held-")
    scenarios = distinct(scenarios)       # two inputs that minimize to the same one are one scenario, and never in both sets
    names = img.names()
    used = set(ctx.cfg.calls.values()) | {x[1] for e in dev + held for x in e.result.events if x[0] == "C"}
    return {"schema": scenario.SCHEMA, "image": img.name, "image_sha256": img.source["sha256"], "chips": img.source["chips"],
            "fn": "%08x" % fn, "size": ctx.size, "name": ctx.name,
            "callees": {"%08x" % t: {"arity": s.arity, **({"fmt": True} if s.fmt else {}), **({"name": names[t]} if names.get(t) else {})}
                        for t, s in sorted(ctx.stubs.items()) if t in used},
            "scenarios": scenarios, "stats": {"execs": n1 + n2, "seconds": round(time.time() - t0, 2)}}


def _gen_task(args):
    fn, outdir, kw = args
    try:
        f = generate_routine(fn, **kw)
    except Exception as e:           # one routine's failure is reported, not allowed to stop the batch
        return fn, "error: %s: %s" % (type(e).__name__, e), 0
    scenario.write(scenario.path_for(outdir, f["image"], fn), f)
    return fn, "ok", len(f["scenarios"])


def generate(routines, outdir, bench, chips, jobs=8, **kw):
    t = time.time()
    _G["image"] = imagemod.load_o2fw(bench, chips)
    with multiprocessing.get_context("fork").Pool(jobs, _init, (bench, chips)) as pool:
        res = list(pool.imap_unordered(_gen_task, [(fn, outdir, kw) for fn in routines], chunksize=4))
    bad = [(fn, why) for fn, why, n in res if why != "ok"]
    print("generated %d routines, %d scenarios in %.0fs, %d failed" % (len(res), sum(n for *_, n in res), time.time() - t, len(bad)))
    for fn, why in bad[:20]:
        print("  %08x %s" % (fn, why))
    return bad


# -- replay: the committed inputs run on SGI's bytes again, for coverage and as a check that they are deterministic

def replay_file(machine, img, f, arity_cache):
    """Per set: coverage of SGI's routine over the file's scenarios, and the scenarios whose rerun does not match the recorded outcome."""
    fn = int(f["fn"], 16)
    ctx = fuzz.make_ctx(img, fn, arity_cache)
    out = {}
    for set_ in ("dev", "held"):
        pcs, br, bad, n, ends = set(), set(), [], 0, {}
        for s in f["scenarios"]:
            if s["set"] != set_:
                continue
            n += 1
            res, cov = fuzz.execute(machine, ctx, inputs.input_load(s["input"]))
            pcs |= cov.pcs
            br |= cov.branches
            ends[res.end] = ends.get(res.end, 0) + 1
            if scenario.differences(scenario.expect_load(s["expect"]), res):
                bad.append(s["id"])
        out[set_] = {"n": n, "insns": len(pcs), "branches": len(br), "bad": bad, "pcs": pcs, "br": br}
    out["total_insns"] = len(ctx.cfg.insns)
    out["total_branches"] = 2 * len(ctx.cfg.branches)
    out["has_mmio"] = any(e[0] in ("R", "W") for s in f["scenarios"] for e in s["expect"]["events"])
    out["has_calls"] = bool(f["callees"]) and any(e[0] == "C" for s in f["scenarios"] for e in s["expect"]["events"])
    out["indirect"] = len(ctx.cfg.indirect)
    out["calls_static"] = len(ctx.cfg.calls)
    out["name"] = f.get("name", "")
    return out


def _replay_task(path):
    img, m = _G["image"], _G["machine"]
    f = scenario.read(path)
    r = replay_file(m, img, f, _G["arity"])
    for s in ("dev", "held"):
        r[s].pop("pcs"), r[s].pop("br")
    r["fn"] = int(f["fn"], 16)
    return r


def replay(paths, bench, chips, jobs=8):
    _G["image"] = imagemod.load_o2fw(bench, chips)
    with multiprocessing.get_context("fork").Pool(jobs, _init, (bench, chips)) as pool:
        return pool.map(_replay_task, paths, chunksize=8)
