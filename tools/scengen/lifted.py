"""Run a lifter's output through the committed scenarios on both byte orders, and prove the check can fail.

The lifter is tools/spikes/sgi-free, read and run here. Every callee is a stub on both sides: the crate's native call dispatch is
replaced by a call into the guest, where the harness's stub answers.
"""
import glob
import os
import random
import re
import sys
import time

import gen
import image as imagemod
import inputs
import scenario
from machine import Lifted, Machine

HERE = os.path.dirname(os.path.abspath(__file__))
SPIKE = os.path.join(HERE, "..", "spikes", "sgi-free")
TARGET = {"be": "mips-r5000-none", "le": "mipsel-r5000-none"}


def spike():
    if SPIKE not in sys.path:
        sys.path.insert(0, SPIKE)
    import build_lifted
    import restructure
    return build_lifted, restructure


def lift_all(img, routines, quiet=False):
    """{address: Rust text} of each routine the spike's restructurer takes whole."""
    _, restructure = spike()
    sizes = img.sizes()
    out = {}
    for fn in routines:
        try:
            out[fn], _ = restructure.restructure(img.fetch, fn, sizes[fn], sizes)
        except Exception as e:
            if not quiet:
                print("declined %08x: %s" % (fn, e))
    return out


def build_crate(work, name, img, texts, opt="s"):
    """Build the crate for `texts` in both byte orders; return {order: ELF path}."""
    build_lifted, _ = spike()
    funcs = [(fn, img.sizes()[fn]) for fn in sorted(texts)]
    outdir = os.path.join(work, name)
    build_lifted.generate(outdir, funcs, img.fetch, hand=texts, opt=opt)
    gen_rs = os.path.join(outdir, "src", "gen.rs")
    with open(gen_rs) as f:
        src = f.read()
    i = src.index("pub unsafe fn call(g: &mut Regs, t: u32) {")
    with open(gen_rs, "w") as f:
        f.write(src[:i] + "pub unsafe fn call(g: &mut Regs, t: u32) {\n    guest_call(g, t)\n}\n")
    elfs = {}
    for order in ("be", "le"):
        t = time.time()
        elfs[order] = build_lifted.build(work, name, order)
        print("built %s %s in %.0fs" % (name, order, time.time() - t))
    return elfs


# -- running files against a build

def load_files(data, only=None):
    paths = sorted(glob.glob(os.path.join(data, "*", "*.json")))
    files = [scenario.read(p) for p in paths]
    if only:
        want = {int(x, 16) for x in only}
        files = [f for f in files if int(f["fn"], 16) in want]
    return files


def run_file(machines, f, sets=("dev",), ignore_v0=False):
    """{order: [scenario ids that differ]} for the routine of file `f`; None for an order whose build lacks the routine."""
    fn = int(f["fn"], 16)
    stubs = scenario.stub_specs(f)
    out = {}
    for order, m in machines.items():
        if "e_%08x" % fn not in m.lifted.sym:
            out[order] = None
            continue
        bad = []
        for s in f["scenarios"]:
            if s["set"] not in sets:
                continue
            res = m.run_lifted(inputs.input_load(s["input"]), fn, stubs)
            if scenario.differences(scenario.expect_load(s["expect"]), res, ignore_v0):
                bad.append(s["id"])
        out[order] = bad
    return out


def machines_for(img, elfs):
    return {o: Machine(img, Lifted(p, o)) for o, p in elfs.items()}


def tally(files, machines, sets, ignore_v0, quiet=False):
    """Pass or fail per routine and order: a routine passes when none of its scenarios in `sets` differ."""
    rows = {}
    for f in files:
        if not any(s["set"] in sets for s in f["scenarios"]):
            continue
        rows[int(f["fn"], 16)] = run_file(machines, f, sets, ignore_v0)
    return rows


def summarize(rows, label):
    n = len(rows)
    for order in ("be", "le"):
        got = [r[order] for r in rows.values() if r[order] is not None]
        ok = sum(1 for r in got if not r)
        print("%s %s: %d routines run, %d pass, %d fail (%d absent from the build)" % (label, order, len(got), ok, len(got) - ok, n - len(got)))
    both = sum(1 for r in rows.values() if all(v is not None and not v for v in r.values()))
    print("%s: pass on both byte orders: %d of %d" % (label, both, n))
    return both


def check_main(a):
    from image import load_o2fw
    img = load_o2fw(a.bench, a.chips)
    files = load_files(a.data, a.only)
    machines = machines_for(img, dict(zip(("be", "le"), a.elf)))
    sets = ("dev", "held") if a.set == "both" else (a.set,)
    rows = tally(files, machines, sets, a.ignore_v0)
    summarize(rows, "/".join(sets))
    for fn, r in sorted(rows.items()):
        for o, bad in r.items():
            if bad:
                print("  FAIL %08x %s %s" % (fn, o, bad[:4]))
    return 0


# -- mutants: the positive control

MUTATIONS = (
    (r" == ", " != "), (r" != ", " == "), (r"\.wrapping_add\(", ".wrapping_sub("), (r"\.wrapping_sub\(", ".wrapping_add("),
    (r" < ", " >= "), (r" >= ", " < "), (r" > ", " <= "), (r" & ", " | "), (r" \| ", " & "), (r" << ", " >> "), (r" >> ", " << "),
    (r"0x([0-9a-f]+)", None),
)


def mutate(text, rng):
    """One change in the routine's body (not its signature or its wrapper): returns (new text, what changed), or None when nothing applies."""
    lines = text.split("\n")
    lo = next((i for i, l in enumerate(lines) if l.startswith("pub unsafe fn r_")), None)
    hi = next((i for i, l in enumerate(lines) if l.startswith("pub unsafe fn h_")), len(lines))
    if lo is None:
        return None
    body = [i for i in range(lo + 1, hi) if not lines[i].lstrip().startswith(("let ", "#["))]
    order = list(MUTATIONS)
    rng.shuffle(order)
    for pat, rep in order:
        sites = [(i, m) for i in body for m in re.finditer(pat, lines[i])]
        if not sites:
            continue
        i, m = rng.choice(sites)
        if rep is None:
            new = "0x%x" % ((int(m.group(1), 16) + 1) & 0xFFFFFFFF)
        else:
            new = rep
        lines[i] = lines[i][:m.start()] + new + lines[i][m.end():]
        return "\n".join(lines), "line %d: %s -> %s" % (i - lo, m.group(0).strip(), new.strip())
    return None


def control(a):
    """Build the unchanged routines and a copy with one deliberate change in each; the change must fail the scenarios."""
    img = imagemod.load_o2fw(a.bench, a.chips)
    files = load_files(a.data, a.only)
    routines = [int(f["fn"], 16) for f in files if f["scenarios"]]
    texts = lift_all(img, routines, quiet=True)
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    rng = random.Random(20261220)
    mutants, desc = {}, {}
    for fn in sorted(texts):
        m = mutate(texts[fn], rng)
        if m:
            mutants[fn], desc[fn] = m
        else:
            mutants[fn] = texts[fn]
    print("%d routines lifted, %d mutated" % (len(texts), len(desc)))
    results = {}
    for name, tx in (("good", texts), ("mutant", mutants)):
        elfs = build_crate(work, name, img, tx)
        machines = machines_for(img, elfs)
        results[name] = {s: tally(files, machines, (s,), a.ignore_v0) for s in ("dev", "held")}
    for name in ("good", "mutant"):
        for s in ("dev", "held"):
            summarize(results[name][s], "%s/%s" % (name, s))
    killed = {"dev": 0, "held": 0, "either": 0}
    survivors, tested = [], 0
    for fn in desc:
        if any(v for s in ("dev", "held") for v in (results["good"][s].get(fn) or {}).values() if v is None or v):
            continue        # the unchanged routine already fails: its changed copy failing says nothing
        d = results["mutant"]["dev"].get(fn)
        h = results["mutant"]["held"].get(fn)
        if d is None or h is None:
            continue
        kd = any(v for v in d.values() if v is not None)
        kh = any(v for v in h.values() if v is not None)
        tested += 1
        killed["dev"] += kd
        killed["held"] += kh
        killed["either"] += kd or kh
        if not (kd or kh):
            survivors.append(fn)
    print("%d changed routines, %d of them with scenarios and passing unchanged: caught by the development set %d, the held-out set %d, either %d"
          % (len(desc), tested, killed["dev"], killed["held"], killed["either"]))
    print("survivors (%d): the change did not alter anything the scenarios can see" % len(survivors))
    for fn in survivors[:60]:
        print("  %08x %s" % (fn, desc[fn]))
    return 0
