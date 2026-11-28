"""Scenarios for the `post1` segment of an O2 PROM image, run under Unicorn.

    post1_scenarios.py list
    post1_scenarios.py show FLASH [NAME...]               run and print each scenario's outcome and counts
    post1_scenarios.py record STOCK_FLASH OUT.json        record the stock image's answers
    post1_scenarios.py check FLASH FIXTURES.json          compare an image with them
    post1_scenarios.py diff STOCK_FLASH FLASH [--allow F] run both and compare every scenario
    post1_scenarios.py qemu-check STOCK_FLASH TRACE       the cold boot against a QEMU trace of the stock image

Each scenario sets the board up (memory banks, CRIME id, engine status, UARTs, a RAM fault), may damage
the flash image, and runs `post1` from its entry until the firmware starts, the segment returns, the
lamps have blinked a few times or the instruction budget runs out. What is compared is the ordered list
of requests (device accesses, CP0 and TLB writes, cache operations, syncs), the RAM stores and the
outcome registers. `--allow F` names a divergence list: `ram LO HI reason` stores are not compared,
`ramv LO HI reason` stores are compared by width and address only (see post1_harness.load_allow).

Run in sgi-retools' toolchain container (it has unicorn):
    tools/re-run --workspace DIR python3 post1_scenarios.py ...
"""
import hashlib
import json
import sys

import post1_harness as H

FW = 0x9200            # the firmware segment in the flash image
STOCK_PRID = 0x0900
BASE = dict(prid=STOCK_PRID, config=0x6C198603, crime_id=0xA1, mte=[0x1E000000, 0x1E004104, 0x1E009249],
            banks=[128] * 8, uart=[{}, {}], budget=8_000_000)
R5K_CONFIG = 0x206F3      # 32 KiB caches, no secondary cache


def seg_edit(**edits):
    """A flash mutator: bytes at (offset into the firmware segment) set."""
    def f(flash):
        out = bytearray(flash)
        for off, val in edits.items():
            off = int(off[1:], 16)
            out[FW + off:FW + off + len(val)] = val
        return bytes(out)
    return f


def flip(off, bit=0):
    return lambda flash: bytes(b ^ (1 << bit) if i == FW + off else b for i, b in enumerate(flash))


def fault(addr, width, value, bit):
    return [dict(addr=addr, width=width, value=value, xor=1 << bit)]


SCENARIOS = {
    "cold": dict(),
    "bank1-32mb": dict(banks=[128, 32] + [128] * 6),
    "bank2-absent": dict(banks=[128, 128, 0] + [128] * 5),
    "bank0-absent": dict(banks=[0] + [128] * 7, lamp_limit=8),
    "banks-all-32mb": dict(banks=[32] * 8),
    # a stuck bit in the first-page test, one per phase; the value is what the phase first reads there
    "page-walking-ones": dict(faults=fault(0x18, 8, 1, 0), lamp_limit=8),
    "page-walking-zeros": dict(faults=fault(0x18, 8, 0xFFFFFFFFFFFFFFFE, 0), lamp_limit=8),
    "page-neighbour": dict(faults=fault(0x0, 4, 0x5A5A5A5A, 1), lamp_limit=8),
    "page-address-fill": dict(faults=fault(0x40, 8, 0xA0000040_5FFFFFBF, 3), lamp_limit=8),
    "page-inverted-verify": dict(faults=fault(0x40, 8, 0x5FFFFFBF_A0000040, 3), lamp_limit=8),
    "no-engine": dict(crime_id=0xA0),
    "cpu-r5000": dict(prid=0x2300, config=R5K_CONFIG),
    "cpu-rm52xx": dict(prid=0x2800, config=R5K_CONFIG),
    "cpu-rm7000": dict(prid=0x2700, config=R5K_CONFIG),
    "fw-type-not-3": dict(flash=seg_edit(x12=b"\x04")),
    "fw-bad-sum": dict(flash=flip(0x100)),
    "fw-address-unaligned": dict(flash=seg_edit(x40=(0x81000002).to_bytes(4, "big"))),
    "fw-address-in-flash": dict(flash=seg_edit(x40=(0xBFC05000).to_bytes(4, "big"))),
    "fw-length-unaligned": dict(flash=seg_edit(x44=(0x48E72).to_bytes(4, "big"))),
    "uart-scratch-fail": dict(uart=[dict(scratch="stuck"), {}]),
    "uart1-echo-none": dict(uart=[dict(echo="none"), {}]),
    "uart1-echo-corrupt": dict(uart=[dict(echo="corrupt"), {}]),
    "uart2-echo-none": dict(uart=[{}, dict(echo="none")]),
    "uart2-echo-corrupt": dict(uart=[{}, dict(echo="corrupt")]),
}
# Not run, because stock code gives no stream to compare: a chunk length that is a multiple of 4 but
# not of 16 copies until the length wraps, and a chunk over the stack page is not refused (the check
# that should refuse it compares against a bound of zero) but overwrites the frames it returns through.
# uart2-echo-none passes in stock: port 2's receive buffer is the one port 1 just filled, and nothing
# clears it.


def scenario(name):
    sc = dict(BASE)
    sc.update(SCENARIOS[name])
    return sc


def run_one(flash, name, **kw):
    """(normal-form log, outcome) of `flash` through the named scenario."""
    sc = scenario(name)
    if "flash" in sc:
        flash = sc["flash"](flash)
    log, out = H.run(flash, sc, budget=sc["budget"])
    return H.norm(log), out


def outcome_view(out, sp=False):
    """The outcome fields two images must agree on: the registers the firmware reads at its entry
    (a0, a1, Config, Status) or the value returned to the caller (v0); other registers hold leftovers,
    and a cut-short blink or a spent budget leaves none that matter. sp differs with compiled frames
    and is left out unless asked for."""
    keys = ["end", "lamps"]
    if out["end"] == "firmware":
        keys += ["a0", "a1", "config", "status"] + (["sp"] if sp else [])
    elif out["end"] == "return":
        keys += ["v0"] + (["sp"] if sp else [])
    return {k: out[k] for k in keys}


def outcome_diff(a, b, sp=False):
    a, b = outcome_view(a, sp), outcome_view(b, sp)
    return ["%s: a %s, b %s" % (k, a.get(k), b.get(k)) for k in sorted(a.keys() | b.keys()) if a.get(k) != b.get(k)]


def compact(entries):
    """A short list stays as it is; a long one becomes its length, the sha256 of its JSON and its ends."""
    entries = [list(e) for e in entries]
    if len(entries) <= 200:
        return entries
    text = json.dumps(entries, separators=(",", ":"))
    return {"count": len(entries), "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "head": entries[:24], "tail": entries[-8:]}


# Where compiled code stores differently from SGI's (cf. divergences.txt): the call frames and the RAM copy of the diagnostic.
FRAMES = ((0xD00, 0x1100), (0x4000, 0x6150))


def in_frames(e):
    return e[0] == "ram" and any(lo <= e[2] < hi for lo, hi in FRAMES)


def summary(log, out):
    """What `record` keeps of a run. RAM stores are split into those outside the call-frame and diagnostic-copy ranges, which
    any correct image reproduces (the first-page test's patterns, the copy of the firmware), and those in
    it, which `check` reports but does not hold to."""
    # A time register's value depends on how many instructions came before, which compiled code changes.
    requests = [e[:5] + (0,) if e[0] == "io" and e[1] == "r" and e[4] in H.TIME else e for e in log if e[0] != "ram"]
    frames = [e for e in log if in_frames(e)]
    held = [e for e in log if e[0] == "ram" and not in_frames(e)]
    return {"requests": compact(requests), "ram": compact(held), "stack": compact(frames),
            "outcome": outcome_view(out)}


def cmd_list():
    for n in SCENARIOS:
        print(n)


def cmd_show(flash_path, names):
    flash = open(flash_path, "rb").read()
    for n in names or SCENARIOS:
        log, out = run_one(flash, n)
        kinds = {}
        for e in log:
            kinds[e[0]] = kinds.get(e[0], 0) + 1
        print("%-22s %-9s %s lamps=%s" % (n, out["end"], " ".join("%s=%d" % kv for kv in sorted(kinds.items())),
                                         [hex(x) for x in out["lamps"][:6]]))
        if out["error"]:
            print("    error:", out["error"], "pc", hex(out["pc"]))


def cmd_record(stock_path, out_path):
    flash = open(stock_path, "rb").read()
    res = {}
    for n in SCENARIOS:
        log, out = run_one(flash, n)
        res[n] = summary(log, out)
    json.dump(res, open(out_path, "w"), indent=0, sort_keys=True)


def cmd_check(flash_path, fixtures_path):
    flash = open(flash_path, "rb").read()
    want = json.load(open(fixtures_path))
    bad = 0
    for n in SCENARIOS:
        log, out = run_one(flash, n)
        got = json.loads(json.dumps(summary(log, out)))
        wrong = [k for k in ("requests", "ram", "outcome") if got[k] != want[n][k]]
        print("%-22s %s" % (n, "ok" if not wrong else "DIFFERS in " + ", ".join(wrong)))
        for k in wrong:
            g, w = got[k], want[n][k]
            if isinstance(g, dict) and isinstance(w, dict) and "count" in g:
                print("   %s: recorded %d entries %s, got %d entries %s" % (
                    k, w["count"], w["sha256"][:12], g["count"], g["sha256"][:12]))
            elif k == "outcome":
                print("   outcome: " + "; ".join(outcome_diff(w, g)))
            else:
                print("   %s: recorded %s, got %s" % (k, str(w)[:200], str(g)[:200]))
        if got["stack"] != want[n]["stack"]:
            print("   (call-frame stores differ from the recording; not held against the image)")
        bad += bool(wrong)
    return 1 if bad else 0


def cmd_diff(stock_path, ours_path, args):
    allow = H.load_allow(args[args.index("--allow") + 1]) if "--allow" in args else ((), ())
    stock, ours = open(stock_path, "rb").read(), open(ours_path, "rb").read()
    bad = 0
    for n in SCENARIOS:
        a, oa = run_one(stock, n)
        b, ob = run_one(ours, n)
        ok, lines = H.compare(a, b, allow, label=("stock", "ours"))
        od = outcome_diff(oa, ob, "--strict-sp" in args)
        print("%-22s %s" % (n, "ok" if ok and not od else "DIFFERS"))
        if not ok or od:
            bad += 1
            for l in lines + ["outcome " + d for d in od]:
                print("   " + l)
        elif "-v" in args:
            for l in lines:
                print("   " + l)
    return 1 if bad else 0


def cmd_qemu_check(stock_path, trace_path):
    """The stock image's cold boot under Unicorn against the post1 phase of a QEMU trace of the same
    image: from the first block at flash 0xbfc04400 (the loader's last request is one record before)
    to the first block at 0x81000000, where the firmware starts."""
    flash = open(stock_path, "rb").read()
    a, out = run_one(flash, "cold")
    q = H.qemu_norm(trace_path)
    print("unicorn cold boot ended %s at %#x; a0=%d a1=%d" % (out["end"], out["pc"], out["a0"], out["a1"]))
    for label, log in (("unicorn", a), ("qemu", q)):
        kinds = {}
        for e in log:
            kinds[e[0]] = kinds.get(e[0], 0) + 1
        print("%-8s %d events: %s" % (label, len(log), " ".join("%s=%d" % kv for kv in sorted(kinds.items()))))
    ok, lines = H.compare(a, q, label=("unicorn", "qemu"))
    print("\n".join(lines))
    return 0 if ok and out["end"] == "firmware" else 1


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    cmd, args = sys.argv[1], sys.argv[2:]
    if cmd == "list":
        return cmd_list()
    if cmd == "show":
        return cmd_show(args[0], args[1:])
    if cmd == "record":
        return cmd_record(*args)
    if cmd == "check":
        return cmd_check(*args)
    if cmd == "diff":
        return cmd_diff(args[0], args[1], args[2:])
    if cmd == "qemu-check":
        return cmd_qemu_check(*args)
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main() or 0)
