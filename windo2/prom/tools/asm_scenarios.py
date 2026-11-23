"""Reset-time scenarios for a first-stage loader image, run under Unicorn.

    asm_scenarios.py [--rev 4.8] record STOCK_FLASH OUT.json     record stock's answers
    asm_scenarios.py [--rev 4.8] check  FLASH FIXTURES.json MAIN compare an image with them
    asm_scenarios.py [--rev 4.8] diff   STOCK_FLASH FLASH MAIN   run both and compare

--rev names the PROM release of the stock loader (4.18 by default); the two differ in where
the code from the stack routine on sits, in the warm-start delay and in the CPU families.

A scenario starts the image at an entry with CP0 values the code reads
(PRId, Status, Config, LLAddr, ErrorEPC) patched in, scripts the device
loads, and runs until a stop address or an instruction budget. What it
compares is the ordered request list: device loads and stores, CP0 writes,
TLB writes and cache operations, folded into runs. Unicorn does not model
CP0 reads, so each `mfc0` of those registers in the first 16 KiB is replaced
by a load of the scenario's constant, the same way in both images.

Run it in sgi-retools' toolchain container (it has unicorn):
    tools/re-run --workspace DIR python3 asm_scenarios.py ...
"""
import hashlib
import json
import struct
import sys

import stockrun

POST1 = 0xFFFFFFFFBFC04400
MAIN = None   # set per image: the first instruction of the loader main
SEGMENT = 0x4000
CRIME_CONTROL, CRIME_TIMER = 0x14000008, 0x14000038
BEV, SR_NMI = 0x400000, 0x180000
XFER = 0x58464552
R10K, R5K, RM52, RM7K = 0x0900, 0x2300, 0x2800, 0x2700

# Per release: the loader main, the five ARCS routines the firmware patches in, the warm-start wait.
REVS = {
    "4.18": dict(main=0xA80, slots=(0x15F0, 0x161C, 0x1648, 0x1674, 0x16A0), delay=0x07F28008),
    "4.8": dict(main=0xA20, slots=(0x1590, 0x15BC, 0x15E8, 0x1614, 0x1640), delay=0x07DE2900),
}

# CP0 constants a scenario can set, by register number.
PRID, STATUS, CONFIG, LLADDR, ERROREPC = 15, 12, 16, 17, 30


def patch_delays(flash):
    """Shorten the blink loops' wait (`dsll32 a2,a2,0` makes it enormous) to a
    few spins, the same way in both images: waits are not compared."""
    out = bytearray(flash)
    for off in range(0, SEGMENT, 4):
        if struct.unpack_from(">I", out, off)[0] == 0x0006303C:
            struct.pack_into(">I", out, off, 0x24060003)
    return bytes(out)


def patch_mfc0(flash, values):
    """Replace `mfc0 rt, $reg` for the listed registers by a load of the value
    (a lui when the low half is zero, else an ori)."""
    out = bytearray(flash)
    for off in range(0, SEGMENT, 4):
        (w,) = struct.unpack_from(">I", out, off)
        if w >> 21 == 0x200 and w & 0x7FF == 0 and ((w >> 11) & 31) in values:
            rt, v = (w >> 16) & 31, values[(w >> 11) & 31]
            word = (0x3C000000 | rt << 16 | v >> 16) if v & 0xFFFF == 0 else (0x34000000 | rt << 16 | v)
            assert v < 0x10000 or v & 0xFFFF == 0, "value needs lui+ori"
            struct.pack_into(">I", out, off, word)
    return bytes(out)


def scenarios(main, rev="4.18"):
    """`main` is the address where each image's loader main starts: the reset
    scenarios stop there, which is the end of everything this file covers."""
    s = {}
    slots, delay = REVS[rev]["slots"], REVS[rev]["delay"]
    POST1 = main
    for name, prid, cfg in (("cold-r10000", R10K, 0x00010000), ("cold-r5000", R5K, 0x240),
                            ("cold-rm52xx", RM52, 0x240), ("cold-rm7000", RM7K, 0x240),
                            ("cold-prid-other", 0x0B00, 0x240)):
        s[name] = dict(entry=0xFFFFFFFFBFC00000, cp0={PRID: prid, STATUS: BEV, CONFIG: cfg, LLADDR: 0, ERROREPC: 0},
                       reads={CRIME_CONTROL: [0x100]}, stop=[POST1], budget=1_500_000)
    for reason in (2, 3, 4, 5, 6, 7, 1, 0, 9):
        s["reenter-%d" % reason] = dict(
            entry=0xFFFFFFFFBFC00100, cp0={PRID: R10K, STATUS: 0, CONFIG: 0x00010000, LLADDR: 0, ERROREPC: 0},
            args=(reason, 0), regs={"t9": 0xFFFFFFFFBFC00100}, reads={CRIME_CONTROL: [0x100]},
            stop=[POST1], budget=1_500_000 if reason in (2, 3, 4, 5, 6, 7) else 3000,
            short_waits=reason not in (2, 3, 4, 5, 6, 7), blink=reason not in (2, 3, 4, 5, 6, 7))
    for name, ram in (("warm-xfer", {0x400: struct.pack(">I", XFER), 0x408: struct.pack(">I", 0xBFC03F00)}),
                      ("warm-no-xfer", {})):
        s[name] = dict(entry=0xFFFFFFFFBFC00000, cp0={PRID: R10K, STATUS: SR_NMI, CONFIG: 0, LLADDR: 0, ERROREPC: 0x9fc00000},
                       reads={CRIME_TIMER: [0, 0x7f28009, 0x7f28009 + 5]}, ram=ram, stop=[0xFFFFFFFFBFC03F00], budget=3000,
                       short_waits=True, blink=not ram, ram_ops=True)
    # The wait ends when the timer reaches the constant: one tick short, then on it.
    s["warm-delay-edge"] = dict(
        entry=0xFFFFFFFFBFC00000, cp0={PRID: R10K, STATUS: SR_NMI, CONFIG: 0, LLADDR: 0, ERROREPC: 0x9fc00000},
        reads={CRIME_TIMER: [0, delay - 1, delay]}, ram={0x400: struct.pack(">I", XFER), 0x408: struct.pack(">I", 0xBFC03F00)},
        stop=[0xFFFFFFFFBFC03F00], budget=3000, ram_ops=True)
    s["warm-second-time"] = dict(
        entry=0xFFFFFFFFBFC00000, cp0={PRID: R10K, STATUS: SR_NMI, CONFIG: 0, LLADDR: 0x7D83, ERROREPC: 0},
        reads={CRIME_TIMER: [0, 0x7f28009]}, ram={0x400: struct.pack(">I", XFER), 0x408: struct.pack(">I", 0xBFC03F00)},
        stop=[0xFFFFFFFFBFC03F00], budget=3000)
    s["soft-reset"] = dict(entry=0xFFFFFFFFBFC00000, cp0={PRID: R10K, STATUS: BEV | 0x100000, CONFIG: 0x00010000,
                           LLADDR: 0, ERROREPC: 0}, reads={CRIME_CONTROL: [0x100]}, stop=[POST1], budget=1_500_000)
    for i, slot in enumerate(slots):
        s["slot-%d" % (i + 2)] = dict(entry=0xFFFFFFFFBFC00000 | slot, cp0={}, stop=[0xFFFFFFFFBFC00100], budget=100)
    for n, vec in enumerate((0x200, 0x280, 0x300, 0x380)):
        s["vector-%d-handler" % n] = dict(entry=0xFFFFFFFFBFC00000 | vec, cp0={}, regs={"s8": 0xFFFFFFFFBFC03F00},
                                          stop=[0xFFFFFFFFBFC03F00], budget=100)
    return s


def run_one(flash, sc):
    img = patch_mfc0(flash, sc.get("cp0", {}))
    if sc.get("short_waits"):
        img = patch_delays(img)
    r = stockrun.Run(img, reads=sc.get("reads"), ram=sc.get("ram"))
    r.ram_in_ops = sc.get("ram_ops", False)
    r.max_insns = sc.get("budget", 1_500_000)
    regs = {"t9": 0}
    regs.update(sc.get("regs", {}))
    r.run(sc["entry"], args=sc.get("args", ()), regs=regs, stop_at=sc.get("stop", ()))
    out = {
        "io": [[k, w, a, v] for k, w, a, v in r.io],
        "cp0": [list(o) for o in r.ops],
        "a0": r.reg("a0") & 0xFFFFFFFF, "a1": r.reg("a1") & 0xFFFFFFFF, "t9": r.reg("t9") & 0xFFFFFFFF,
        "end": hex(r.pcs[-1]) if r.pcs else None,
    }
    if sc.get("blink"):
        # A blink loop never ends: compare the requests of its first four
        # toggles and ignore where the instruction budget stopped it.
        writes = [i for i, e in enumerate(out["io"]) if e[0] == "w" and e[2] == 0x1F310008]
        out["io"] = out["io"][:writes[3] + 1] if len(writes) > 3 else out["io"]
        out["a0"] = out["a1"] = out["t9"] = 0
    return out


def compact(entries):
    """A short list stays as it is. A long one is kept as its length, the
    sha256 of its canonical JSON and its first and last entries, enough to see
    where two runs part and to check a run against a recorded one."""
    if len(entries) <= 200:
        return entries
    text = json.dumps(entries, separators=(",", ":"))
    return {"count": len(entries), "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "head": entries[:24], "tail": entries[-8:]}


def summarise(res):
    return {"io": compact(res["io"]), "cp0": compact(res["cp0"]), "a0": res["a0"], "a1": res["a1"],
            "t9": res["t9"], "end": res["end"], "_full": res}


def stock_main(rev):
    return 0xFFFFFFFFBFC00000 | REVS[rev]["main"]


def main():
    """record STOCK OUT.json | check OURS FIXTURES.json OURS_MAIN | diff STOCK OURS OURS_MAIN"""
    rev = "4.18"
    if sys.argv[1] == "--rev":
        rev = sys.argv[2]
        del sys.argv[1:3]
    cmd = sys.argv[1]
    if cmd == "record":
        flash = open(sys.argv[2], "rb").read()
        sc = scenarios(stock_main(rev), rev)
        out = {}
        for n, s in sc.items():
            summary = summarise(run_one(flash, s))
            summary.pop("_full")
            summary.pop("end")
            out[n] = summary
        json.dump(out, open(sys.argv[3], "w"), indent=0, sort_keys=True)
        return
    stock_path, ours_path, ours_main = sys.argv[2], sys.argv[3], int(sys.argv[4], 0) | 0xFFFFFFFF00000000
    ours = open(ours_path, "rb").read()
    sc_ours = scenarios(ours_main, rev)
    if cmd == "check":
        want = json.load(open(stock_path))
    else:
        stock = open(stock_path, "rb").read()
        want = {n: summarise(run_one(stock, s)) for n, s in scenarios(stock_main(rev), rev).items()}
        for v in want.values():
            v.pop("_full")
    bad = 0
    for n, s in sc_ours.items():
        full = summarise(run_one(ours, s))
        full.pop("_full")
        got = json.loads(json.dumps(full))
        exp = json.loads(json.dumps(want[n]))
        # The loader-main entry differs in address; compare what led up to it.
        for d in (got, exp):
            d.pop("end", None)
        ok = got == exp
        print("%-20s %s" % (n, "ok" if ok else "DIFFERS"))
        if not ok:
            bad += 1
            for key in ("io", "cp0", "a0", "a1", "t9"):
                if got[key] != exp[key]:
                    g, e = got[key], exp[key]
                    if isinstance(g, dict):
                        print("   %s: stock %d entries %s, ours %d entries %s" % (
                            key, e["count"], e["sha256"][:12], g["count"], g["sha256"][:12]))
                    elif isinstance(g, list):
                        i = next((i for i, (x, y) in enumerate(zip(g, e)) if x != y), min(len(g), len(e)))
                        print("   %s differs at %d (stock %d entries, ours %d): stock %s ours %s" % (
                            key, i, len(e), len(g), e[i:i + 2], g[i:i + 2]))
                    else:
                        print("   %s: stock %s ours %s" % (key, e, g))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
