#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Compare raw PROM request traces (format and rules in SPEC.md).

  promtrace.py norm  TRACE                     normalised requests, one per line
  promtrace.py stats TRACE                     record counts
  promtrace.py entries TRACE                   loader blocks first run after the hand-over
  promtrace.py executed TRACE                  every loader block that ran
  promtrace.py selfcheck TRACE                 the first Status write carries its known value
  promtrace.py diff  STOCK OURS [options]      compare the channels, exit 1 on a divergence
  promtrace.py files STOCK_DIR OURS_DIR        compare the state files two runs left
  promtrace.py refs  IMAGE.bin [--lo A --hi B] addresses inside [A, B) that a segment names

Channels compared by `diff`: the ordered requests (device accesses, CP0 and
TLB writes, cache and sync instructions), the console bytes, and with --ram
the RAM stores from reset to the first block outside the loader's segment.
A read of a time-dependent register compares as "a read happened here"; a
wait on one passes when ours lasts at least as long as stock's, less stock's
average read-to-read interval. Values read from other registers are not
compared. The divergence list (--allow) names deliberate differences.
"""
import argparse
import collections
import hashlib
import json
import pathlib
import signal
import struct
import sys

UART_TX_PA = 0x1F390007
LOADER = (0xBFC00000, 0xBFC04000)
# The O2's time-dependent registers: the CRIME timer, MACE's UST and the
# DS1685's clock bytes (the ISA window's registers 0 to 10).
O2_TIME = [(0x14000038, 0x14000038), (0x1F340000, 0x1F340000)] + [
    (0x1F3A0007 + 0x100 * n,) * 2 for n in range(11)]


# Regions that stand in for RAM: the R10000 model serves the cache-resident
# stack as a device, so its loads and stores are RAM traffic, not requests.
RAM_DEVICES = {"r10k-staged-lines"}


def num(s):
    return int(s, 16) if isinstance(s, str) else s


def raw(path):
    """Yield the records of a raw trace up to its end record."""
    with open(path, encoding="utf-8") as f:
        header = json.loads(f.readline())
        if not header.get("schema", "").startswith("prom-trace-draft/"):
            raise SystemExit(f"{path}: not a prom-trace file")
        for line in f:
            rec = json.loads(line)
            if rec.get("k") == "end":
                return
            yield rec


class Req(collections.namedtuple("Req", "key text pc n wait read")):
    """A compared request. `key` decides equality; `wait` is (elapsed, interval)
    for a run of time-register reads; `read` is the value read, diagnostic only."""


def until_outside(records, window=LOADER):
    """Records up to the first block outside `window` (needs a dev tb trace)."""
    lo, hi = window
    for rec in records:
        if rec["k"] == "tb" and not lo <= num(rec["va"]) & 0xFFFFFFFF < hi:
            return
        yield rec


def requests(records, time_regs=O2_TIME):
    for rec in records:
        k, pc, n = rec["k"], num(rec.get("pc", 0)), rec.get("n")
        if k == "io" and rec.get("dev") in RAM_DEVICES:
            continue
        if k == "io":
            w, va, pa = rec["w"], num(rec["va"]), num(rec["pa"])
            if rec["d"] == "w":
                v = num(rec["v"])
                yield Req(("w", w, va, pa, v), "io w %d %#x %#x %#x" % (w, va, pa, v), pc, n, None, None)
                continue
            last = num(rec.get("last", rec["v"]))
            if any(lo <= pa <= hi for lo, hi in time_regs):
                wait = None
                if rec.get("rep", 1) > 1:
                    gap = last - num(rec["v"])
                    wait = (gap, -(-gap // (rec["rep"] - 1)))
                yield Req(("r", w, va, pa, "time"), "io r %d %#x %#x time" % (w, va, pa), pc, n, wait, last)
            else:
                yield Req(("r", w, va, pa), "io r %d %#x %#x" % (w, va, pa), pc, n, None, last)
        elif k == "cp0":
            f = tuple(num(rec[x]) if x == "v" else rec[x] for x in ("op", "reg", "sel", "v") if x in rec)
            text = "cp0 " + " ".join(str(x) if i < 3 else "%#x" % x for i, x in enumerate(f))
            yield Req(("cp0",) + f, text, pc, n, None, None)
        elif k == "cache":
            va = num(rec["va"])
            yield Req(("cache", rec["op"], va), "cache %d %#x" % (rec["op"], va), pc, n, None, None)
        elif k == "sync":
            yield Req(("sync", rec.get("stype", 0)), "sync %d" % rec.get("stype", 0), pc, n, None, None)


def same(stock, ours):
    if stock.key != ours.key:
        return False
    if stock.wait and ours.wait:
        return ours.wait[0] >= stock.wait[0] - stock.wait[1]
    return True


def fold_stores(stores):
    """Runs of three or more stores of one width at a constant address stride
    and a constant value step become one record: (width, address, stride,
    count, value, step). Anything else stays a one-store record."""
    items = list(stores)
    i = 0
    while i < len(items):
        w, a, v = items[i]
        j = i + 1
        if j + 1 < len(items) and items[j][0] == w and items[j + 1][0] == w:
            stride, step = items[j][1] - a, items[j][2] - v
            if items[j + 1][1] - items[j][1] == stride and items[j + 1][2] - items[j][2] == step:
                j += 2
                while (j < len(items) and items[j][0] == w and items[j][1] - items[j - 1][1] == stride
                       and items[j][2] - items[j - 1][2] == step):
                    j += 1
                yield (w, a, stride, j - i, v, step)
                i = j
                continue
        yield (w, a, 0, 1, v, 0)
        i += 1


def ram_stores(records, window=LOADER):
    """RAM stores from reset up to the first block outside `window`."""
    lo, hi = window
    for rec in records:
        if rec["k"] == "tb" and not lo <= num(rec["va"]) & 0xFFFFFFFF < hi:
            return
        if rec["d" if "d" in rec else "k"] == "w" and (
                rec["k"] == "ram" or rec["k"] == "io" and rec.get("dev") in RAM_DEVICES):
            yield rec["w"], num(rec["pa"]), num(rec["v"])


def console(records):
    return bytes(num(r["v"]) & 0xFF for r in records
                 if r["k"] == "io" and r["d"] == "w" and r["w"] == 1 and num(r["pa"]) == UART_TX_PA)


def span(run):
    w, a, stride, count, v, step = run
    return (a, a + stride * (count - 1) + w) if stride >= 0 else (a + stride * (count - 1), a + w)


def fmt_run(run):
    w, a, stride, count, v, step = run
    if count == 1:
        return "%d-byte store %#x <- %#x" % (w, a, v)
    return "%d x %d-byte stores from %#x stride %d, value %#x step %d" % (count, w, a, stride, v, step)


def load_allow(path):
    """Divergence list: `ram LO HI REASON...` lines; addresses are physical."""
    allow = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "ram":
            allow.append((int(f[1], 0), int(f[2], 0)))
    return allow


def in_allowed(run, allow):
    lo, hi = span(run)
    return any(a <= lo and hi <= b for a, b in allow)


def cmd_diff(args):
    status = 0
    cut = until_outside if args.to_post1 else (lambda r: r)
    a, b = requests(cut(raw(args.stock))), requests(cut(raw(args.ours)))
    seen = collections.deque(maxlen=4)
    n, bad = 0, 0
    diag = 0
    for n, (x, y) in enumerate(zip(a, b), 1):
        if not same(x, y):
            print(f"requests: first divergence at request {n}")
            for t in seen:
                print("   ", t)
            print(f"  stock {x.text}   (pc {x.pc:#x})")
            print(f"  ours  {y.text}   (pc {y.pc:#x})")
            if x.key == y.key:
                print(f"  wait: stock {x.wait}, ours {y.wait}")
            bad = n
            break
        diag += x.read is not None and y.read is not None and x.read != y.read
        seen.append(x.text)
    if not bad:
        if next(a, None) is not None or next(b, None) is not None:
            print(f"requests: one side ends after {n}; the other continues")
            bad = n + 1
        else:
            print(f"requests: identical, {n}; {diag} reads returned a different value (diagnostic)")
    status |= bool(bad)

    if args.ram:
        allow = load_allow(args.allow) if args.allow else []
        sa = list(fold_stores(ram_stores(raw(args.stock))))
        sb = list(fold_stores(ram_stores(raw(args.ours))))
        ka = [s for s in sa if not in_allowed(s, allow)]
        kb = [s for s in sb if not in_allowed(s, allow)]
        if ka == kb:
            print(f"ram stores: identical, {len(ka)} records ({len(sa) - len(ka)} stock and "
                  f"{len(sb) - len(kb)} ours excluded by the divergence list)")
        else:
            i = next((i for i, (x, y) in enumerate(zip(ka, kb)) if x != y), min(len(ka), len(kb)))
            print(f"ram stores: first divergence at record {i + 1} ({len(ka)} stock, {len(kb)} ours)")
            for r in ka[max(0, i - 2):i + 3]:
                print("  stock", fmt_run(r))
            for r in kb[max(0, i - 2):i + 3]:
                print("  ours ", fmt_run(r))
            status = 1
    ca, cb = console(raw(args.stock)), console(raw(args.ours))
    if ca == cb:
        print(f"console: identical, {len(ca)} bytes")
    else:
        i = next((i for i, (x, y) in enumerate(zip(ca, cb)) if x != y), min(len(ca), len(cb)))
        print(f"console: differs at byte {i}: stock {ca[i:i + 20]!r}, ours {cb[i:i + 20]!r}")
        status = 1
    return status


def cmd_entries(args):
    """Blocks of the loader first run after control had left it: the addresses
    `post1` and the firmware enter by (needs a dev tb trace)."""
    lo, hi = LOADER
    left, seen = False, collections.OrderedDict()
    for rec in raw(args.trace):
        if rec["k"] != "tb":
            continue
        va = num(rec["va"]) & 0xFFFFFFFF
        if lo <= va < hi:
            if left:
                seen.setdefault(va, rec["n"])
        else:
            left = True
    for va, n in seen.items():
        print("%#x  first run at record %d" % (va, n))
    print("%d blocks of the loader run after it handed over" % len(seen))
    return 0


def cmd_executed(args):
    """Every block of the loader that ran, by first-run address (needs dev tb)."""
    lo, hi = LOADER
    for rec in raw(args.trace):
        if rec["k"] == "tb":
            va = num(rec["va"]) & 0xFFFFFFFF
            if lo <= va < hi:
                print("%#x %d" % (va, rec["len"]))
    return 0


def cmd_selfcheck(args):
    """The first CP0 write of either loader is Status := 0x24000000. A QEMU change
    that renumbers the plugin's register handles would read other values."""
    for rec in raw(args.trace):
        if rec["k"] == "cp0":
            ok = (rec["op"], rec["reg"], num(rec["v"])) == ("mtc0", 12, 0x24000000)
            print("selfcheck: %s (first CP0 record: %s %s %s)" % ("ok" if ok else "FAILED", rec["op"], rec["reg"], rec["v"]))
            return 0 if ok else 1
    print("selfcheck: FAILED (no CP0 record)")
    return 1


def cmd_norm(args):
    for r in requests(raw(args.trace)):
        print(r.text)


def cmd_stats(args):
    kinds = collections.Counter()
    for rec in raw(args.trace):
        kinds[rec["k"] + (":" + rec["d"] if rec["k"] in ("io", "ram") else "")] += 1
        if rec["k"] == "io" and "rep" in rec:
            kinds["io:r (extra reads folded into rep)"] += rec["rep"] - 1
    for k, v in sorted(kinds.items()):
        print(f"{v:>12}  {k}")


def cmd_files(args):
    """The four state files two runs left. The quit that ends a run is timed by
    the host, so files holding the virtual clock differ by the instructions run
    in between; --mask FILE:LO-HI ignores bytes [LO, HI), --mask FILE all of it."""
    masks = collections.defaultdict(list)
    for m in args.mask:
        name, _, rng = m.partition(":")
        lo, _, hi = rng.partition("-")
        masks[name].append((int(lo or 0), int(hi) if hi else 1 << 30))
    status = 0
    for name in ("node0-flash.raw", "node0-flash-state.raw", "nvram0.raw", "nvram0-clock.raw"):
        a, b = (bytearray((pathlib.Path(d) / name).read_bytes()) for d in (args.stock, args.ours))
        diff = [i for i in range(max(len(a), len(b))) if a[i:i + 1] != b[i:i + 1]]
        left = [i for i in diff if not any(lo <= i < hi for lo, hi in masks[name])]
        verdict = "identical" if not diff else ("differs only in masked bytes %s" % diff[:12]) if not left \
            else "DIFFERS at bytes %s" % left[:12]
        print(f"{name}: {verdict}")
        status |= bool(left)
    return status


def cmd_refs(args):
    """Words and instruction pairs in a segment that name an address in [lo, hi):
    jal targets, lui/ori and lui/addiu pairs, and data words."""
    lo, hi = int(args.lo, 0), int(args.hi, 0)
    data = pathlib.Path(args.image).read_bytes()
    base = int(args.base, 0)
    words = struct.unpack(">%dI" % (len(data) // 4), data[:len(data) // 4 * 4])
    hits = collections.defaultdict(list)
    for i, w in enumerate(words):
        at = base + 4 * i
        if lo <= w < hi:
            hits[w].append((at, "data word"))
        op = w >> 26
        if op == 3:
            t = (at & 0xF0000000) | (w & 0x3FFFFFF) << 2
            if lo <= t < hi:
                hits[t].append((at, "jal"))
        if op == 0xF:       # lui
            rt, imm = (w >> 16) & 31, w & 0xFFFF
            for j in range(i + 1, min(i + 6, len(words))):
                v = words[j]
                if v >> 26 in (0xD, 0x9) and (v >> 21) & 31 == rt:
                    low = v & 0xFFFF
                    t = ((imm << 16) + (low if v >> 26 == 0xD else (low - 0x10000 if low & 0x8000 else low))) & 0xFFFFFFFF
                    if lo <= t < hi:
                        hits[t].append((base + 4 * j, "lui+%s" % ("ori" if v >> 26 == 0xD else "addiu")))
    for t in sorted(hits):
        print("%#x  %s" % (t, ", ".join("%#x %s" % h for h in hits[t][:4])))
    return 0


def main():
    signal.signal(signal.SIGPIPE, signal.SIG_DFL)
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("norm")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_norm)
    s = sub.add_parser("entries")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_entries)
    s = sub.add_parser("executed")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_executed)
    s = sub.add_parser("selfcheck")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_selfcheck)
    s = sub.add_parser("stats")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_stats)
    s = sub.add_parser("diff")
    s.add_argument("stock")
    s.add_argument("ours")
    s.add_argument("--to-post1", action="store_true",
                   help="end both traces at the first block outside the loader (needs dev tb)")
    s.add_argument("--ram", action="store_true", help="also compare RAM stores (dev ram and dev tb traces)")
    s.add_argument("--allow", help="divergence list")
    s.set_defaults(fn=cmd_diff)
    s = sub.add_parser("files")
    s.add_argument("stock")
    s.add_argument("ours")
    s.add_argument("--mask", action="append", default=[], metavar="FILE[:LO-HI]")
    s.set_defaults(fn=cmd_files)
    s = sub.add_parser("refs")
    s.add_argument("image")
    s.add_argument("--base", default="0", help="run-time address of the file's first byte")
    s.add_argument("--lo", default="0xbfc00000")
    s.add_argument("--hi", default="0xbfc04000")
    s.set_defaults(fn=cmd_refs)
    args = p.parse_args()
    sys.exit(args.fn(args) or 0)


if __name__ == "__main__":
    main()
