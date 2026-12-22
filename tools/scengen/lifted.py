"""Run recomp's output through the generated scenarios on both byte orders, and prove the check can fail.

The lifter is tools/recomp, run with `--no-dispatch --compile`: every callee is then a call into the guest, where the harness's stub
answers, as on SGI's side. It is built by tools/recomp itself (`recompbuild.py`), never imported, and never edited from here.
"""
import collections
import glob
import json
import os
import re
import shutil
import subprocess
import sys

import fuzz
import gen
import image as imagemod
import inputs
import mips
import scenario
from machine import Lifted, Machine
from rng import Rng

HERE = os.path.dirname(os.path.abspath(__file__))
BOOTSLOT = os.path.join(HERE, "..", "bootslot", "bootslot")


def build_lift(outdir, work, name):
    """Build a lift output for both byte orders through tools/recomp's own build; returns {order: ELF path}."""
    r = subprocess.run([BOOTSLOT, sys.executable, os.path.join(HERE, "recompbuild.py"), outdir, work, name], capture_output=True, text=True)
    if r.returncode:
        raise SystemExit("build %s failed:\n%s%s" % (name, r.stdout[-2000:], r.stderr[-2000:]))
    return json.loads(r.stdout.strip().splitlines()[-1])


# -- running files against a build

def load_files(data, only=None):
    files = [scenario.read(p) for p in sorted(glob.glob(os.path.join(data, "*.json")))]
    if only:
        want = {int(x, 16) for x in only}
        files = [f for f in files if int(f["fn"], 16) in want]
    return files


def comparable(img, files):
    """(files whose routine can be compared, how many were left out): one that reads a coprocessor 0 register sees Status.FR and Config.BE of
    the core it runs on, which differ between SGI's run and a compiled build's by construction."""
    keep = []
    for f in files:
        fn = int(f["fn"], 16)
        cfg = mips.build_cfg(img.fetch, fn, img.sizes()[fn])
        if not any(i.name in ("mfc0", "dmfc0") for i in cfg.insns.values()):
            keep.append(f)
    return keep, len(files) - len(keep)


STATE = ("v1", "fp")        # classes from the state beyond v0 and the saved registers, which only a live run of SGI's routine can give


def extra_inputs(img, ctx, f, n):
    """`n` inputs the routine's scenarios did not hold: mutations of them, and a few fresh ones, from a generator seeded by the routine."""
    rng = Rng(0x5EED ^ ctx.fn)
    parents = [inputs.input_load(s["input"], img.wide) for s in f["scenarios"]]
    out = []
    for _ in range(n):
        if parents and rng.random() < 0.8:
            out.append(fuzz.mutate(rng, ctx, rng.choice(parents), frozenset()))
        else:
            out.append(fuzz.fresh(rng, ctx))
    return out


def run_file(machines, f, sets=("dev",), ignore_v0=False, ref=None):
    """{order: [(scenario id, classes)] that differ} for the routine of file `f`; None for an order whose build lacks the routine.
    `ref` = (a Machine on SGI's bytes, the image, the number of further inputs): each scenario is also run on SGI's routine to compare the
    state the scenarios do not record (`scenario.state_differences`), and that many further inputs, ids `x0`..., are run on both."""
    fn = int(f["fn"], 16)
    stubs = scenario.stub_specs(f)
    out = {}
    ctx = fuzz.make_ctx(ref[1], fn, {}) if ref else None
    for order, m in machines.items():
        if not m.lifted.has(fn, m.wide):
            out[order] = None
            continue
        start, bad = m.entry_saved, []
        for s in f["scenarios"]:
            if s["set"] not in sets:
                continue
            inp = inputs.input_load(s["input"], m.wide)
            res = m.run_lifted(inp, fn, stubs)
            exp = scenario.expect_load(s["expect"], start)
            classes = scenario.classify(exp, res, ignore_v0) if scenario.differences(exp, res, ignore_v0) else []
            if ref:
                classes = sorted(set(classes) | set(scenario.state_differences(fuzz.execute(ref[0], ctx, inp)[0], res, m.wide)))
            if classes:
                bad.append((s["id"], classes))
        if ref and ref[2]:
            for k, inp in enumerate(extra_inputs(ref[1], ctx, f, ref[2])):
                sres = fuzz.execute(ref[0], ctx, inp)[0]
                if not sres.clean:
                    continue
                exp = scenario.actual(sres)
                exp["v0"] = sres.v0 if sres.v0_set else None
                res = m.run_lifted(inp, fn, ctx.stubs)
                classes = scenario.classify(exp, res, ignore_v0) if scenario.differences(exp, res, ignore_v0) else []
                classes = sorted(set(classes) | set(scenario.state_differences(sres, res, m.wide)))
                if classes:
                    bad.append(("x%d" % k, classes))
        out[order] = bad
    return out


def machines_for(img, elfs):
    return {o: Machine(img, Lifted(p, o)) for o, p in elfs.items()}


_W = {}


def _winit(img, elfs, files, sets, ignore_v0, extra):
    _W.update(machines=machines_for(img, elfs), files=files, sets=sets, ignore_v0=ignore_v0, ref=(Machine(img), img, extra) if extra is not None else None)


def _wone(task):
    f = _W["files"][task[0]]
    return task[0], run_file(_W["machines"], f, _W["sets"], _W["ignore_v0"], _W["ref"]), None


def tally_pool(img, elfs, files, sets, ignore_v0, jobs, extra=None):
    """`tally` over `jobs` worker processes, each with its own pair of cores: {routine: {order: [(scenario, classes)] that differ}}.
    `extra` (a number of further inputs, may be 0) also runs SGI's routine live, for the state the scenarios do not record."""
    by_fn = {int(f["fn"], 16): f for f in files if any(s["set"] in sets for s in f["scenarios"])}
    res = gen.run_pool([(fn,) for fn in sorted(by_fn)], jobs, _winit, (img, elfs, by_fn, sets, ignore_v0, extra), _wone)
    died = [r[0] for r in res if r[2] is None and isinstance(r[1], str)]
    if died:
        print("  %d routines lost to a dead worker: %s" % (len(died), " ".join("%x" % fn for fn in died[:8])))
    return {r[0]: r[1] for r in res if not isinstance(r[1], str)}


def tally(files, machines, sets, ignore_v0):
    """Pass or fail per routine and order: a routine passes when none of its scenarios in `sets` differ."""
    rows = {}
    for f in files:
        if any(s["set"] in sets for s in f["scenarios"]):
            rows[int(f["fn"], 16)] = run_file(machines, f, sets, ignore_v0)
    return rows


def failure_classes(rows):
    """{class: routines} over the routines that fail on some byte order, a routine counting once per class."""
    c = collections.Counter()
    for r in rows.values():
        for k in {k for bad in r.values() if bad for _, ks in bad for k in ks}:
            c[k] += 1
    return c


def summarize(rows, label, out=print):
    n = len(rows)
    for order in ("be", "le"):
        got = [r[order] for r in rows.values() if r.get(order) is not None]
        ok = sum(1 for r in got if not r)
        out("%s %s: %d routines run, %d pass, %d fail (%d absent from the build)" % (label, order, len(got), ok, len(got) - ok, n - len(got)))
    both = sum(1 for r in rows.values() if all(v is not None and not v for v in r.values()))
    out("%s: pass on both byte orders: %d of %d" % (label, both, n))
    cls = failure_classes(rows)
    if cls:
        out("%s: failing routines by class: %s" % (label, ", ".join("%s %d" % kv for kv in cls.most_common())))
    return both


def check_main(a):
    img = imagemod.load(a.image, a.bench)
    files, skipped = comparable(img, load_files(a.data, a.only))
    print("%d routines read a coprocessor 0 register and are not compared" % skipped)
    sets = ("dev", "held") if a.set == "both" else (a.set,)
    rows = tally_pool(img, dict(zip(("be", "le"), a.elf)), files, sets, a.ignore_v0, a.jobs, None if a.no_state else a.extra)
    summarize(rows, "%s %s" % (a.image, "/".join(sets)))
    for fn, r in sorted(rows.items()):
        for o, bad in r.items():
            if bad:
                print("  FAIL %x %s %s" % (fn, o, bad[:3]))
    return 0


# -- mutants: the positive control

MUTATIONS = (
    (r" == ", " != "), (r" != ", " == "), (r"\.wrapping_add\(", ".wrapping_sub("), (r"\.wrapping_sub\(", ".wrapping_add("),
    (r" < ", " >= "), (r" >= ", " < "), (r" > ", " <= "), (r" & ", " | "), (r" \| ", " & "), (r" << ", " >> "), (r" >> ", " << "),
    (r"(?<![<>] )0x([0-9a-f]+)", None),         # not a shift amount: one past the width does not compile
)


def mutate(text, rng):
    """One change in the routine's body (not its signature or its entry wrapper): returns (new text, what changed), or None when nothing applies."""
    lines = text.split("\n")
    lo = next((i for i, l in enumerate(lines) if l.startswith("pub unsafe fn ")), None)
    hi = next((i for i, l in enumerate(lines) if l.startswith("pub unsafe fn h_")), len(lines))
    if lo is None:
        return None
    body = [i for i in range(lo + 1, hi) if not lines[i].lstrip().startswith(("let ", "#["))]
    order = list(MUTATIONS)
    for k in range(len(order) - 1, 0, -1):         # a shuffle that is the same on any Python
        j = rng.randrange(k + 1)
        order[k], order[j] = order[j], order[k]
    for pat, rep in order:
        sites = [(i, m) for i in body for m in re.finditer(pat, lines[i])]
        if not sites:
            continue
        i, m = rng.choice(sites)
        new = rep if rep is not None else "0x%x" % ((int(m.group(1), 16) + 1) & ((1 << 64) - 1 if len(m.group(1)) > 8 else 0xFFFFFFFF))
        lines[i] = lines[i][:m.start()] + new + lines[i][m.end():]
        return "\n".join(lines), "line %d: %s -> %s" % (i - lo, m.group(0).strip(), new.strip())
    return None


def mutate_tree(outdir, dst, routines, manifest, rng):
    """Copy a lift output to `dst` with one change in each of the given routines' modules; returns {routine: description}."""
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(outdir, dst)
    by_addr = {int(r["address"], 16): r for r in manifest["routines"] if r["status"] == "lifted"}
    desc = {}
    for fn in sorted(routines):
        r = by_addr.get(fn)
        if r is None:
            continue
        path = os.path.join(dst, r["module"])
        m = mutate(open(path).read(), rng)
        if m:
            with open(path, "w") as f:
                f.write(m[0])
            desc[fn] = m[1]
    return desc


def control(a):
    """Build the unchanged lift output and a copy with one deliberate change in each routine; the change must fail the scenarios."""
    img = imagemod.load(a.image, a.bench)
    files, _ = comparable(img, load_files(a.data, a.only))
    manifest = json.load(open(os.path.join(a.recomp_out, "manifest.json")))
    routines = [int(f["fn"], 16) for f in files if f["scenarios"]]
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    desc = mutate_tree(os.path.abspath(a.recomp_out), os.path.join(work, "mutant-src"), routines, manifest, Rng(20261220))
    print("%d routines with scenarios, %d changed" % (len(routines), len(desc)))
    elfs = {"good": build_lift(os.path.abspath(a.recomp_out), work, "good"), "mutant": build_lift(os.path.join(work, "mutant-src"), work, "mutant")}
    results = {k: {s: tally_pool(img, elfs[k], files, (s,), a.ignore_v0, a.jobs, a.extra) for s in ("dev", "held")} for k in elfs}
    for k in ("good", "mutant"):
        for s in ("dev", "held"):
            summarize(results[k][s], "%s %s/%s" % (a.image, k, s))
    # Each change is caught by the first of three comparisons that sees it: the scenarios' own record, the state beyond it, the further inputs.
    stages = ("scenarios", "+ state", "+ further inputs")
    killed, survivors, tested = [0, 0, 0], [], 0
    for fn in desc:
        if any(v for s in ("dev", "held") for v in (results["good"][s].get(fn) or {}).values() if v is None or v):
            continue        # the unchanged routine already fails: its changed copy failing says nothing
        rows = [results["mutant"][s].get(fn) for s in ("dev", "held")]
        if None in rows:
            continue
        tested += 1
        seen = [e for r in rows for v in r.values() if v for e in v]
        stage = 0 if any(not set(ks) <= set(STATE) and not i.startswith("x") for i, ks in seen) else \
            1 if any(not i.startswith("x") for i, _ in seen) else 2 if seen else None
        if stage is None:
            survivors.append(fn)
        else:
            for k in range(stage, 3):
                killed[k] += 1
    print("%d changed routines, %d of them with scenarios and passing unchanged: caught by" % (len(desc), tested)
          + ", ".join(" %s %d" % (n, k) for n, k in zip(stages, killed)))
    print("survivors (%d): the change did not alter anything the scenarios can see" % len(survivors))
    with open(os.path.join(work, "survivors.json"), "w") as f:
        json.dump({"%x" % fn: desc[fn] for fn in survivors}, f, indent=0, sort_keys=True)
    if a.triage and survivors:
        triage(img, survivors, desc, elfs["mutant"], a.triage, a.jobs)
    else:
        for fn in survivors[:80]:
            print("  %x %s" % (fn, desc[fn]))
    return 0


_T = {}


def _tinit(img, elfs, n):
    _T.update(img=img, sgi=Machine(img), mutants=machines_for(img, elfs), arity={}, n=n)


def _tone(task):
    return task[0], triage_one(task[0]), None


def triage_one(fn):
    """Run one survivor against `n` further inputs: ("gap" | "equivalent" | "unreached", instructions reached, branch outcomes reached)."""
    img, sgi, mutants, n = _T["img"], _T["sgi"], _T["mutants"], _T["n"]
    ctx = fuzz.make_ctx(img, fn, _T["arity"])
    rng = Rng(77 ^ fn)
    ents, _ = fuzz.campaign(sgi, ctx, 5, 1500, 800)
    pool = [e for e in ents if e.clean]
    pcs, br, found = set(), set(), None
    for k in range(n):
        if pool and rng.random() < 0.7:
            p = rng.choice(pool)
            inp = fuzz.mutate(rng, ctx, p.inp, p.reads, p.eas, p.cmps, p.result.fault, p.devs)
        else:
            inp = fuzz.fresh(rng, ctx)
        res, cov = fuzz.execute(sgi, ctx, inp)
        pcs |= cov.pcs
        br |= cov.branches
        if not res.clean or found:
            continue
        exp = scenario.actual(res)
        exp["v0"] = res.v0 if res.v0_set else None
        for order, m in mutants.items():
            if scenario.differences(exp, m.run_lifted(inp, fn, ctx.stubs)):
                found = (inp, order)
                break
    full = len(pcs) >= len(ctx.cfg.insns) and len(br) >= 2 * len(ctx.cfg.branches)
    return ("gap" if found else ("equivalent" if full else "unreached")), "insns %d/%d, branches %d/%d" % (len(pcs), len(ctx.cfg.insns), len(br), 2 * len(ctx.cfg.branches))


def triage(img, survivors, desc, elfs, n, jobs):
    """Sort the survivors: a longer differential run on `n` fresh and mutated inputs each finds a difference between SGI's routine and the
    changed build (a gap in the scenarios), or does not; and says whether SGI's routine was then fully covered (the change is equivalent
    on everything reached) or not (it may sit in code no input reached)."""
    classes = collections.Counter()
    res = gen.run_pool([(fn,) for fn in survivors], jobs, _tinit, (img, elfs, n), _tone)
    for fn, r, _ in sorted(res):
        kind, what = r if isinstance(r, tuple) else ("crashed", r)
        classes[kind] += 1
        print("  %x %-10s %s  (%s)" % (fn, kind, desc[fn], what))
    print("survivors: %s" % ", ".join("%d %s" % (v, k) for k, v in classes.most_common()))
    return classes
