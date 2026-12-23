#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["unicorn", "pyelftools"]
# ///
"""Differential check of many routines at once: SGI's bytes against the lifted build, both orders, on seeded synthetic inputs.

usage: autocheck.py WORKDIR [--image o2] [--mnemonics mult,div] [--limit N] [--seeds K] [--addr ADDR,...]
Each selected routine that the tool lifts runs K scenarios; one where SGI's run traps is compared up to the trap. Arguments come from a pool of small values, bit patterns and pointers
into a buffer of seeded bytes; every routine it calls is stubbed with a seeded return value; devices answer a counter pattern.
It finds routines whose lifted form differs from SGI's, it does not prove the others equal. Needs SHOJI_BENCH and CHIPS_DIR."""
import argparse
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build
import emit
import harness
import images
import mips
import restructure
from unicorn.unicorn_const import UC_ERR_EXCEPTION
from harness import BUF, Scn

POOL = [0, 1, 2, 3, 4, 7, 8, 15, 16, 0x20, 0x7F, 0x80, 0xFF, 0x100, 0xFFF, 0x1000, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0xFFFFFFF0]


def callees(img, r, starts):
    """What the routine calls: jal targets, and the targets of a `j` that are other routines (a tail call; a `j` into a neighbour's middle is shared code)."""
    out = set()
    for a in range(r.addr, r.addr + r.size, 4):
        i = mips.Insn(a, img.word(a))
        if not r.addr <= (i.target() if i.name in ("jal", "j") else r.addr) < r.addr + r.size and (i.name == "jal" or i.name == "j" and i.target() in starts):
            out.add(i.target())
    return out


def scenario(img, r, seed, sizes, extra_stubs=()):
    rnd = random.Random(seed * 7919 + r.addr)
    buf = bytes(rnd.choice((0, 0, 1, 0x20, 0x41, 0x7F, 0x80, 0xFF, rnd.randrange(256))) for _ in range(0x800))
    arg = lambda: 0 if rnd.random() < 0.15 else rnd.choice(POOL) if rnd.random() < 0.6 else BUF + rnd.randrange(0, 0x300, 4 if rnd.random() < 0.8 else 1)
    stubs = {}
    for t in callees(img, r, set(sizes)) | (set(extra_stubs) - {r.addr}):      # extra: targets reached through a register
        vals = [arg() for _ in range(8)]
        stubs[t] = (lambda vals: lambda run, a, n: (vals[n % 8], vals[(n + 3) % 8]))(vals)      # v1 too: a 64-bit result is read from both
        if t in sizes:
            harness.ARITY[t] = restructure.raw_arity(img.word, t, sizes[t])
    return Scn("%s.%d" % (hex(r.addr), seed), r.addr, tuple(arg() for _ in range(4)), init=[(BUF, buf)], out=[(BUF, 0x400)], stubs=stubs,
               stack=tuple(rnd.choice(POOL) for _ in range(8)), budget=20000)


def select(img, chips, mnemonics, addrs, limit):
    rs = img.routines(chips)
    if addrs:
        rs = [r for r in rs if r.addr in addrs]
    if mnemonics:
        want = set(mnemonics.split(","))
        rs = [r for r in rs if want & {mips.Insn(a, img.word(a)).name for a in range(r.addr, r.addr + r.size, 4)}]
    return rs[:limit] if limit else rs


def check(img, chips, work, seeds=6, addrs=(), mnemonics="", limit=0, mutate="", stub=()):
    """Lift the selected routines of img, build them for both orders and compare each with SGI's bytes on seeded scenarios.
    stub: addresses to stub in every scenario although no jal names them (an indirect call). Returns {"lifted", "scenarios", "skipped", "not_compared", "differ": {address: [(scenario, order, keys)]}}."""
    sel = select(img, chips, mnemonics, set(addrs), limit)
    sizes = {r.addr: r.size for r in img.routines(chips)}
    res = emit.lift_image(img, chips, {r.addr for r in sel})
    lifted = [r for r in res["routines"] if r["status"] == "lifted"]
    work = os.path.abspath(work)
    os.makedirs(work, exist_ok=True)
    out = os.path.join(work, "auto-out")
    emit.write(res, out, dispatch=False)       # every callee goes to the stub, as in the stock run
    if mutate:
        old, new = mutate.split("=", 1)
        for rec in lifted:
            path = os.path.join(out, "routines", rec["rust_name"] + ".rs")
            with open(path) as f:
                text = f.read()
            with open(path, "w") as f:
                f.write(text.replace(old, new))
    build.crate(out, work, "auto")
    builds = {o: harness.Lifted(build.build(work, "auto", o), o) for o in ("be", "le")}
    byaddr = {r.addr: r for r in sel}
    bad, nscn, skipped, nocmp, ntrap, fetched = {}, 0, 0, 0, 0, {}
    for rec in lifted:
        r = byaddr[rec["address"]]
        if "cp0_read" in rec["text"]:      # Count and Config differ between the two cores by design, so a read of them cannot be compared
            nocmp += 1
            continue
        for seed in range(seeds):
            s = scenario(img, r, seed, sizes, stub)
            s.noret = not rec["returns_value"]
            stock = harness.Run(s, img).go()
            if ("X", "budget") in stock.events:      # a poll loop the stubs never end: where it stopped says nothing
                skipped += 1
                continue
            if getattr(stock, "errno", None) not in (None, UC_ERR_EXCEPTION):      # a jump or access the stubs cannot serve is no trap of SGI's
                skipped += 1
                continue
            trapped = any(e[0] == "X" for e in stock.events)
            nscn += 1
            ntrap += trapped
            x = stock.result()
            for order, lb in builds.items():
                ran = harness.Run(s, img, lb).go()
                if ran.sgi_fetch is not None:      # the build ran SGI's bytes: a failure whatever else matches
                    fetched.setdefault(r.addr, []).append((s.name, order, ran.sgi_fetch))
                y = ran.result()
                # at a trap the lifted build's registers are its own locals, so only what happened before it is compared
                d = [k for k in x if x[k] != y[k] and (not trapped or k in ("events", "out"))]
                if d:
                    bad.setdefault(r.addr, []).append((s.name, order, d))
    return {"selected": len(sel), "lifted": len(lifted), "scenarios": nscn, "skipped": skipped, "trapped": ntrap, "not_compared": nocmp, "differ": bad, "sgi_fetch": fetched,
            "names": {r.addr: r.name or "" for r in sel}, "manifest": lifted}


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("work")
    ap.add_argument("--image", default="o2")
    ap.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
    ap.add_argument("--mnemonics", default="")
    ap.add_argument("--addr", default="")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--seeds", type=int, default=6)
    ap.add_argument("--mutate", default="", help="OLD=NEW, replaced in the lifted Rust before building: the positive control, a run that must report a difference")
    a = ap.parse_args(argv)
    r = check(images.load(a.image), a.chips, a.work, a.seeds, {int(x, 0) for x in a.addr.split(",") if x}, a.mnemonics, a.limit, a.mutate)
    for addr, rows in sorted(r["differ"].items()):
        print("DIFF %#x %s: %s" % (addr, r["names"][addr], rows[:3]))
    for addr, rows in sorted(r["sgi_fetch"].items()):
        print("SGI-FETCH %#x %s: the lifted build ran SGI's bytes at %s" % (addr, r["names"][addr], [hex(x[2]) for x in rows[:3]]))
    print("selected %d, lifted %d (%d read cp0, not compared); %d scenarios compared (%d of them end in a trap, which the lifted build must raise too), %d skipped (SGI's run never finished); %d routines differ" %
          (r["selected"], r["lifted"], r["not_compared"], r["scenarios"], r["trapped"], r["skipped"], len(r["differ"])))
    return 1 if r["differ"] or r["sgi_fetch"] else 0


if __name__ == "__main__":
    sys.exit(main())
