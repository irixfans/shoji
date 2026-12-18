#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Compare raw PROM request traces (format and rules in SPEC.md).

  promtrace.py norm  TRACE                     normalised requests, one per line
  promtrace.py stats TRACE                     record counts
  promtrace.py entries TRACE                   loader blocks first run after the hand-over
  promtrace.py executed TRACE [--window LO HI] every block that ran in the loader or the windows
  promtrace.py selfcheck TRACE                 the first Status write carries its known value
  promtrace.py diff  STOCK OURS [options]      compare the channels, exit 1 on a divergence
  promtrace.py cut TRACE TEXT OUT              the trace up to the console byte that completes TEXT, then an end record
  promtrace.py files STOCK_DIR OURS_DIR        compare the state files two runs left
  promtrace.py refs  IMAGE.bin [--lo A --hi B] addresses inside [A, B) that a segment names

Channels compared by `diff`: the ordered requests (device accesses, CP0 and
TLB writes, cache and sync instructions), the console bytes, and with --ram
the RAM stores from reset to the first block outside the loader's segment.
A read of a time-dependent register compares as "a read happened here"; a
wait on one passes when ours lasts at least as long as stock's, less stock's
average read-to-read interval. Values read from other registers are not
compared, except for a poll on the origin200 profile (SPEC.md, Polls). The divergence list (--allow) names deliberate differences: stores (`ram`, `ramfw`), stock
requests left out (`skip`, `skipn`; `skipours` for code only our build has), unnamed io that is RAM (`lowio`) and, when omitted installers move
the firmware heap, `heap LO HI` and `heapbyte PA`, which make heap pointers in requests compare equal.
For a little-endian trace, `lewrite` lines excuse the bits the strap or mode word set and `lewindow` lines declare the timing windows that may drop out of step (SPEC.md).
"""
import argparse
import bisect
import collections
import hashlib
import json
import pathlib
import re
import signal
import struct
import sys

UART_TX_PA = 0x1F390007
LOADER = (0xBFC00000, 0xBFC04000)
# The O2's time-dependent registers: the CRIME timer, MACE's UST and the
# DS1685's clock bytes (the ISA window's registers 0 to 10).
O2_TIME = [(0x14000038, 0x14000038), (0x1F340000, 0x1F340000)] + [
    (0x1F3A0007 + 0x100 * n,) * 2 for n in range(11)]


# The Origin 200 times its waits on the Hub's real-time counter. The junk-bus UART's status and data registers
# share a polling loop with it and answer by the counter's phase, so reads of the three with nothing between
# are one wait, compared by registers. Other polls compare by pass (fold_passes, SPEC.md).
IP27_TIME = [(0x20001030100,) * 2, (0x20001a20000,) * 2, (0x20001a20008,) * 2]
IP27_RT_COUNTER = 0x20001030100
# A Hub timer that counts after it is loaded: a poll's value of it is not compared, nor are flash reads (the PROM's own bytes).
IP27_FREE_RUNNING = (0x20001a000a8,)
IP27_UART_TX_PA = 0x20008620178
# A wait that runs to a deadline measured from an earlier stamp starts later or sooner by however many
# instructions the build ran in between: one counter tick is about 100 instructions on the model.
IP27_WAIT_SLACK = 16
# The Origin 300's Bedrock times its waits on the same real-time counter register. Its console is the base I/O
# board's IOC3 UART on the second PCI bridge: the transmit register is the byte lane the PROM writes (UART_TX_PA).
IP35_TIME = [(0x20001030100,) * 2]
IP35_RT_COUNTER = 0x20001030100
IP35_UART_TX_PA = 0x2000F820178
IP35_WAIT_SLACK = 16
IP35_CODE_END = 0x8BBB0     # where the CPU PROM's code ends and the base I/O image's gzip begins
# The Octane's HEART counts on its own register at physical 0xff20000; its console is the onboard IOC3's UART 0, whose
# transmit byte is written through the Bridge window. Waits are timed on the counter as the Origins' are.
IP30_TIME = [(0xFF20000,) * 2]
IP30_RT_COUNTER = 0xFF20000
IP30_UART_TX_PA = 0x1F620178
IP30_WAIT_SLACK = 16
IP30_CODE_END = 0x921C0     # where the main PROM's code ends and its data begins
# The Indy under iris times its waits on the memory controller's refresh counter. iris's trace has no device names,
# so the PROM's own flash and the RAM, which the CPU reaches uncached early on, are named here by physical range.
INDY_TIME = [(0x1FA01004,) * 2]
INDY_RT_COUNTER = 0x1FA01004
INDY_UART_TX_PA = 0x1FBD9837
INDY_WAIT_SLACK = 16
INDY_CODE_END = 0x4A8A0     # where the PROM's code ends and its strings and tables begin
# The console's status register is polled in passes of its own (strap read, delay read, status reads) that end on it,
# not on the counter, and a build ahead or behind by a few instructions runs one more or one fewer.
INDY_PASS_END = (0x1FBD9833,)
INDY_FOLD_LONGEST = 64      # a console poll pass makes about 40 stores
INDY_FLASH = (0x1FC00000, 0x1FC80000)
INDY_RAM = [(0, 0x1F000000), (0x20000000, 0x30000000)]
INDY_STATE = ("nvram.bin", "nveeprom.bin")
IP30_STATE = ("node0-flash.raw", "nvram0.raw", "nvram0-clock.raw")
PROFILE = {"group": False, "passes": False, "rt": None, "slack": 0, "free": (), "flash": None, "ram": (), "pass_end": (), "fold": 8}
RT_VALUE = -1       # stands for a stored copy of the real-time counter's last value
CODE_ALIASES = (0xC00000001FC00000, 0xFFFFFFFFBFC00000, 0xFFFFFFFF9FC00000)
OVERFLOW = []       # (lo, hi, function offset) of functions that sit in the flash tail (--ovf-map)
FUNCTIONS = []      # sorted function start offsets of the PROM, for the origin200 profile (--functions)
FN_TOKEN = 0x7F00000000000000
CODE_END = 0x78000    # the end of the PROM's code, for code_token (the IP27 PROM's; set_profile)


def load_functions(path):
    for line in pathlib.Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            FUNCTIONS.append(int(line.split()[0], 16))
    FUNCTIONS.sort()


def load_overflow(path):
    for line in pathlib.Path(path).read_text().splitlines():
        if line.strip():
            lo, hi, off = (int(x, 16) for x in line.split())
            OVERFLOW.append((lo, hi, off))


class LinkMap:
    """Where a free link put our code: sections `(lo, hi, sgi)`, sorted and disjoint, each holding SGI's code
    from offset `sgi` in the same order, so a pc of ours is SGI's offset `sgi + pc - lo`. A grown function's section
    stands for only `span` bytes of SGI's, and a pc past them is the function's last word. An overflow piece (`pieces`,
    a set of `lo`) has no SGI offsets of its own and stands for its function as a whole, as an overflow list entry does."""

    def __init__(self, sections, spans=None, pieces=()):
        self.sections = sorted(sections)
        self.starts = [s[0] for s in self.sections]
        self.spans, self.pieces = spans or {}, set(pieces)
        self.mains = {sgi: (lo, hi) for lo, hi, sgi in self.sections if lo not in self.pieces}

    def __iter__(self):
        return iter(self.sections)

    def find(self, off):
        i = bisect.bisect_right(self.starts, off) - 1
        return self.sections[i] if i >= 0 and off < self.sections[i][1] else None

    def named(self, off):
        """SGI's offset for our `off`; an offset in no section is returned as it is."""
        sec = self.find(off)
        if sec is None:
            return off
        if sec[0] in self.pieces:
            return sec[2]
        span = self.spans.get(sec[0], sec[1] - sec[0])
        return sec[2] + min(off - sec[0], (span - 1) & ~3)

    def start(self, off):
        """The first offset of our section holding `off`, or None."""
        sec = self.find(off)
        return None if sec is None else sec[0]

    def frame_range(self, off):
        """(first, last) of the code of ours that holds the prologue the frame size at `off` comes from: the section up to
        `off`, or for an overflow piece the whole main section of its function. None outside every section."""
        sec = self.find(off)
        if sec is None:
            return None
        if sec[0] in self.pieces:
            main = self.mains.get(sec[2])
            return None if main is None else (main[0], main[1] - 4)
        return sec[0], off


def parse_link_map(text):
    """`fn_<SGI offset> OURS LENGTH [span=BYTES | piece] [label=OFFSET ...]` lines (SPEC.md): one placed section each,
    hex numbers. A piece repeats its function's offset; its function has a line of its own, before or after."""
    sections, spans, pieces, seen, pending = [], {}, set(), set(), []
    for n, line in enumerate(text.splitlines(), 1):
        f = line.split("#")[0].split()
        if not f:
            continue
        try:
            if len(f) < 3 or not f[0].startswith("fn_"):
                raise ValueError
            sgi, lo, length = int(f[0][3:], 16), int(f[1], 16), int(f[2], 16)
            piece = "piece" in f[3:]
            keys = [x for x in f[3:] if x != "piece"]
            span = [int(x[5:], 16) for x in keys if x.startswith("span=")]
            if length <= 0 or any("=" not in x for x in keys) or len(span) > 1 or piece and span or span and span[0] <= 0:
                raise ValueError
            if not piece and sgi in seen:
                raise ValueError
        except ValueError:
            raise SystemExit(f"link map line {n}: want `fn_<SGI offset> OURS LENGTH [span=BYTES | piece] [label=OFFSET ...]`, got {line.strip()!r}")
        if not piece:
            seen.add(sgi)
        sections.append((lo, lo + length, sgi))
        if piece:
            pieces.add(lo)
            pending.append((n, sgi, line))
        if span:
            spans[lo] = span[0]
    for n, sgi, line in pending:
        if sgi not in seen:
            raise SystemExit(f"link map line {n}: a piece of fn_{sgi:05x} has no section of its own: {line.strip()!r}")
    link = LinkMap(sections, spans, pieces)
    for a, b in zip(link.sections, link.sections[1:]):
        if a[1] > b[0]:
            raise SystemExit(f"link map: the sections at {a[0]:#x} and {b[0]:#x} overlap")
    return link


def load_link_map(path):
    return parse_link_map(pathlib.Path(path).read_text())


def link_token(v, link, declared):
    """`code_token` for a stored value of ours: a code address that the link moved compares through the map only when
    the storing code is declared (`ramcode`) and is otherwise left raw, so it diverges. Data, and code left where
    SGI had it, compare as in SGI's trace."""
    for base in CODE_ALIASES:
        sec = link.find(v - base) if 0 <= v - base < FLASH_SIZE else None
        if sec is not None and sec[0] != sec[2] and not declared:
            return v
    return code_token(v, link)


def code_token(v, link=None):
    """A stored code address (a return address, a function pointer) as the function holding it: SGI's
    build and ours put different instructions at different offsets inside one function, but the function
    is the same. Anything that is not a PROM code address is returned unchanged. With `link` (our build's
    map), the address is ours and is taken back to SGI's offset first."""
    if not FUNCTIONS:
        return v
    for base in CODE_ALIASES:
        if link is not None:
            if 0 <= v - base < FLASH_SIZE:
                sgi = link.named(v - base)
                i = bisect.bisect_right(FUNCTIONS, sgi) - 1
                return FN_TOKEN | FUNCTIONS[i] if sgi < CODE_END and i >= 0 else v
            continue
        for lo, hi, off in OVERFLOW:
            if base + lo <= v < base + hi:
                return FN_TOKEN | off
        if base <= v < base + CODE_END:
            i = bisect.bisect_right(FUNCTIONS, v - base) - 1
            return FN_TOKEN | FUNCTIONS[i] if i >= 0 else v
    return v


def set_code_window(bases, size):
    """Treat the code as one image that runs at each of `bases`: its addresses are offsets from there, up to `size`."""
    global CODE_ALIASES, CODE_END, FLASH_SIZE
    CODE_ALIASES = tuple(bases)
    CODE_END = FLASH_SIZE = size


def set_profile(name):
    """Select the machine whose registers the comparison knows: o2 (the default), octane, origin200, origin300 or indy."""
    global UART_TX_PA, TIME_REGS, CODE_END, FLASH_SIZE
    if name == "origin200":
        UART_TX_PA = IP27_UART_TX_PA
        TIME_REGS = IP27_TIME
        PROFILE.update(group=True, passes=True, rt=IP27_RT_COUNTER, slack=IP27_WAIT_SLACK, free=IP27_FREE_RUNNING)
    elif name == "octane":
        UART_TX_PA = IP30_UART_TX_PA
        TIME_REGS = IP30_TIME
        PROFILE.update(group=True, passes=True, rt=IP30_RT_COUNTER, slack=IP30_WAIT_SLACK, free=())
        CODE_END = IP30_CODE_END
        STATE_FILES[:] = IP30_STATE
    elif name == "origin300":
        UART_TX_PA = IP35_UART_TX_PA
        TIME_REGS = IP35_TIME
        PROFILE.update(group=True, passes=True, rt=IP35_RT_COUNTER, slack=IP35_WAIT_SLACK, free=())
        CODE_END = IP35_CODE_END
        FLASH_SIZE = 0x1000000
        STATE_FILES[:] = ["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw"]
    elif name in ("indy", "indigo2"):
        UART_TX_PA = INDY_UART_TX_PA
        TIME_REGS = INDY_TIME
        PROFILE.update(group=True, passes=True, rt=INDY_RT_COUNTER, slack=INDY_WAIT_SLACK, free=(),
                       flash=INDY_FLASH, ram=INDY_RAM, pass_end=INDY_PASS_END, fold=INDY_FOLD_LONGEST)
        CODE_END = INDY_CODE_END
        FLASH_SIZE = 0x80000
        STATE_FILES[:] = INDY_STATE


# What the graphical menu's idle loop reads while it waits for a key: the PS/2 status registers, the
# DS1685 flag register and the two clocks.
O2_IDLE_POLLS = {0x1F320018, 0x1F320038, 0x1F3A0C07, 0x14000038, 0x1F340000}


# Regions that stand in for RAM: the R10000 model serves the cache-resident
# stack as a device, so its loads and stores are RAM traffic, not requests.
RAM_DEVICES = {"r10k-staged-lines"}
STATE_FILES = ["node0-flash.raw", "node0-flash-state.raw", "nvram0.raw", "nvram0-clock.raw"]   # the profile's `files` check
# Physical ranges (from `lowio` lines of the divergence list) where unnamed io records are RAM too: the R5000
# offering serves the early low page that way.
LOW_IO = []


def is_ram_io(rec):
    """An io record that is RAM traffic: a staged-lines device, an unnamed record in a `lowio` range, or (the
    Indy) any record in the profile's RAM ranges."""
    if rec.get("dev") in RAM_DEVICES:
        return True
    if rec.get("dev", "") == "" and (LOW_IO or PROFILE["ram"]) and "pa" in rec:
        pa = num(rec["pa"])
        return any(lo <= pa < hi for lo, hi in LOW_IO) or any(lo <= pa < hi for lo, hi in PROFILE["ram"])
    return False


def is_flash_io(rec):
    """An io record that reads the PROM's own bytes: a flash device, or (the Indy) its physical window."""
    lo_hi = PROFILE["flash"]
    return "flash" in rec.get("dev", "") or bool(lo_hi) and "pa" in rec and lo_hi[0] <= num(rec["pa"]) < lo_hi[1]

# Header tags of the raw traces read here: QEMU's pc-trace plugin and iris's bus
# trace. The tag is still being settled, so every accepted spelling lives here.
SCHEMAS = ("prom-trace-draft/0", "prom-trace-draft/1", "pc-trace/0", "iris-bus-trace/1")


def num(s):
    return int(s, 16) if isinstance(s, str) else s


def by_address(rec):
    """A little-endian CPU's record in address order: a value of a load or store wider than a byte is the
    byte reversal of what a big-endian CPU moves for the same bytes at the same address. Register moves
    (cp0) are not memory and stay as they are, except that Config's byte-order bit (15) is set: the strap
    that makes the CPU little-endian is not something the PROM writes, so a write of Config carries the
    bit it read, and the comparison takes the big-endian CPU's value. A list that declares any
    `lewrite cp0:REG` line states that rule itself (apply_lewrite) and this one is off."""
    if (rec.get("k") == "cp0" and rec.get("reg") == 16 and rec.get("op") in ("mtc0", "dmtc0") and "v" in rec
            and not any(kind == "cp0" for kind, _, _ in LE_WRITES)):
        rec["v"] = num(rec["v"]) | 0x8000
    if rec.get("k") in ("io", "ram") and rec.get("w", 1) > 1:
        w = rec["w"]
        for f in ("v", "last"):
            if f in rec:
                v = num(rec[f]) & ((1 << 8 * w) - 1)
                rec[f] = int.from_bytes(v.to_bytes(w, "little"), "big")
    return rec


LE_WRITES = []      # (kind, key, bits) from `lewrite` lines of the divergence list: io and ram by physical address, cp0 by register
STOP_BLOCK = []     # [physical address]: a trace ends before the first run of the block there (--stop-block)


def raw(path, little=False):
    """Yield the records of a raw trace up to its end record. With `little`, the trace is of a
    little-endian CPU and its values are put in address order (by_address)."""
    with open(path, encoding="utf-8") as f:
        header = json.loads(f.readline())
        if header.get("schema") not in SCHEMAS:
            raise SystemExit(f"{path}: not a prom-trace file")
        for line in f:
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                return      # a run cut short ends in a partial line
            if rec.get("k") == "end":
                return
            if STOP_BLOCK and rec.get("k") == "tb" and num(rec["pa"]) == STOP_BLOCK[0]:
                return
            if rec.get("k") == "rep":
                # A poll's repeated passes: the plugin swallowed all but the last, which stands for them
                # (SPEC.md, Folded passes). Equal passes in a row are one to the comparison anyway.
                for part in rec["last"]:
                    yield dict(part, n=rec["n"], ic=rec["ic"])
                continue
            if little:
                rec = apply_lewrite(by_address(rec))
            yield rec


class Req(collections.namedtuple("Req", "key text pc n wait read first count data", defaults=(None, 1, False))):
    """A compared request. `key` decides equality; `wait` is (elapsed, interval)
    for a run of time-register reads; `read` is the last value read and `first` the first of a run of
    `count` reads; `data` marks a read of the PROM's own bytes. Values are diagnostic, except for a poll
    (same) and a pass (fold_passes)."""


def until_outside(records, window=LOADER):
    """Records up to the first block outside `window` (needs a dev tb trace)."""
    lo, hi = window
    for rec in records:
        if rec["k"] == "tb" and not lo <= num(rec["va"]) & 0xFFFFFFFF < hi:
            return
        yield rec


def until_firmware(records):
    """Records up to the first block of the firmware segment (needs a dev tb trace)."""
    for rec in records:
        if rec["k"] == "tb" and FIRMWARE[0] <= num(rec["va"]) & 0xFFFFFFFF < FIRMWARE[1]:
            return
        yield rec


def until_idle(records, polls=O2_IDLE_POLLS):
    """Records up to the last one that is not a read of `polls`: a machine waiting for input makes
    a number of those reads that depends on how long it was left, which the two builds do not share."""
    held = []
    for rec in records:
        # A block record is no request: a new block run while polling does not end the wait.
        if rec["k"] in ("tb", "xseg") or (rec["k"] == "io" and rec["d"] == "r" and num(rec["pa"]) in polls):
            held.append(rec)
            continue
        yield from held
        held = []
        yield rec


TIME_REGS = O2_TIME


def requests(records, time_regs=None):
    """Compared requests in order, with adjacent free cache runs (mask_cache_runs) as one."""
    free = ("cache", "run", "free")
    last = None
    for r in _requests(records, time_regs):
        if r.key != free or last != free:
            yield r
        last = r.key


def _requests(records, time_regs=None):
    """Compared requests in order. Reads of one time-dependent register with
    nothing compared in between are one request, whatever number of trace
    records the plugin split them into: its `wait` is (elapsed, interval)."""
    time_regs = TIME_REGS if time_regs is None else time_regs
    pend = None   # [key, text, pc, n, first, last, count, va, pa, w]
    grouped = PROFILE["group"]
    pas = set()
    rt = [None, None, 0]    # the counter's first and last value, and how many reads of it

    def flush():
        nonlocal pend
        if pend is None:
            return None
        key, text, pc, n, first, last, count = pend[:7]
        wait = None
        if grouped:
            key = ("r", "time-group", frozenset(pas))
            text = "io r time-group " + " ".join("%#x" % a for a in sorted(pas))
            first, last, count = rt
            counter_only = pas == {PROFILE["rt"]}
            pas.clear()
            rt[:] = [None, None, 0]
            pend = None
            if counter_only and count > 1:
                gap = last - first
                wait = (gap, -(-gap // (count - 1)))
            return Req(key, text, pc, n, wait, last, first, count)
        if count > 1:
            gap = last - first
            wait = (gap, -(-gap // (count - 1)))
        pend = None
        return Req(key, text, pc, n, wait, last, first, count)

    for rec in records:
        k, pc, n = rec["k"], num(rec.get("pc", 0)), rec.get("n")
        if k == "io" and is_ram_io(rec):
            continue
        timed = None
        if k == "io" and rec["d"] == "r":
            w, pa = rec["w"], num(rec["pa"])
            va = num(rec["va"]) if "va" in rec else None
            if any(lo <= pa <= hi for lo, hi in time_regs):
                timed = (w, va, pa)
        if timed is not None:
            w, va, pa = timed
            first = num(rec["v"])
            last = num(rec.get("last", rec["v"]))
            count = rec.get("rep", 1)
            if grouped:
                pas.add(pa)
                if pa == PROFILE["rt"]:
                    rt[0] = first if rt[0] is None else rt[0]
                    rt[1] = last
                    rt[2] += count
                if pend is not None:
                    continue
            elif pend is not None and pend[7:] == [va, pa, w]:
                pend[5], pend[6] = last, pend[6] + count
                continue
            done = flush()
            if done:
                yield done
            st = rec.get("status", "ok")
            tag = "" if st == "ok" else " " + st
            if grouped:
                pas.add(pa)
                if pa == PROFILE["rt"]:
                    rt[:] = [first, last, count]
            pend = [("r", w, va, pa, "time", st), "io r %d %s %#x time%s" % (w, va_text(va), pa, tag),
                    pc, n, first, last, count, va, pa, w]
            continue
        if k not in ("io", "cp0", "cache", "sync", "topup"):
            continue
        done = flush()
        if done:
            yield done
        if k == "topup":
            yield Req(rec["key"], rec["text"], pc, n, None, None)
        elif k == "io":
            w, pa = rec["w"], num(rec["pa"])
            # iris records no virtual address; a missing one agrees with any (see agree)
            va = num(rec["va"]) if "va" in rec else None
            st = rec.get("status", "ok")
            tag = "" if st == "ok" else " " + st
            if rec["d"] == "w":
                v = num(rec["v"])
                yield Req(("w", w, va, pa, v, st), "io w %d %s %#x %#x%s" % (w, va_text(va), pa, v, tag), pc, n, None, None)
            else:
                last = num(rec.get("last", rec["v"]))
                yield Req(("r", w, va, pa, st), "io r %d %s %#x%s" % (w, va_text(va), pa, tag), pc, n, None, last,
                          num(rec["v"]), rec.get("rep", 1), is_flash_io(rec))
        elif k == "cp0":
            f = tuple(num(rec[x]) if x == "v" else rec[x] for x in ("op", "reg", "sel", "v") if x in rec)
            text = "cp0 " + " ".join(str(x) if i < 3 else "%#x" % x for i, x in enumerate(f))
            yield Req(("cp0",) + f, text, pc, n, None, None)
        elif k == "cache" and rec.get("free"):
            yield Req(("cache", "run", "free"), "cache run, pass count not compared", pc, n, None, None)
        elif k == "cache" and "h" in rec:
            # A run of cache operations and cache tag writes the plugin folded: how many, and a hash of each
            # one's operation and address (SPEC.md, Cache runs).
            yield Req(("cache", "run", rec["rep"], num(rec["h"])), "cache run %d ops hash %s" % (rec["rep"], rec["h"]),
                      pc, n, None, None)
        elif k == "cache":
            va = num(rec["va"])
            yield Req(("cache", rec["op"], va), "cache %d %#x" % (rec["op"], va), pc, n, None, None)
        elif k == "sync":
            yield Req(("sync", rec.get("stype", 0)), "sync %d" % rec.get("stype", 0), pc, n, None, None)
    done = flush()
    if done:
        yield done


def va_text(va):
    return "-" if va is None else "%#x" % va


def agree(a, b):
    """Keys agree element by element. None (a field one trace does not record)
    agrees with anything, so an iris request matches the same QEMU request."""
    return len(a) == len(b) and all(x == y or None in (x, y) for x, y in zip(a, b))


TIMER_PA = 0x14000038


def fold_delayed_polls(reqs):
    """A poll that waits between reads (read, timer write, timer reads, read again) is one read,
    like fold_polls': how many times it loops depends on timing. The timer writes must agree.
    Reads three requests ahead at most, so a trace of millions of requests streams through."""
    it = iter(reqs)
    ahead = collections.deque()

    def fill(n):
        while len(ahead) < n:
            nxt = next(it, None)
            if nxt is None:
                return False
            ahead.append(nxt)
        return True

    while fill(1):
        first = r = ahead.popleft()
        if r.key[0] == "r" and fill(1):
            write = ahead[0].key
            while (fill(3) and ahead[0].key == write and write[0] == "w" and write[3] == TIMER_PA
                   and ahead[1].key[0] == "r" and ahead[1].key[3] == TIMER_PA
                   and ahead[2].key == first.key):
                ahead.popleft()
                ahead.popleft()
                r = ahead.popleft()
        yield r


def is_plain_read(r):
    return r.key[0] == "r" and len(r.key) == 5


def is_counter_read(r):
    return r.key[:2] == ("r", "time-group") and r.key[2] == {PROFILE["rt"]}


def fold_passes(reqs):
    """A pass is the reads since the last counter read or non-read request, with the counter read that ends it,
    keyed by registers and values. A pass also ends on a run of reads of a `pass_end` register (the Indy's console
    status), which is part of the pass and keeps its last value. fold_polls folds equal passes in a row, whatever their
    count. A lone counter read stays a timed wait."""
    free = PROFILE["free"]
    ends = PROFILE["pass_end"]
    buf = []

    def blind(x):
        return x.key[3] in free or x.data

    def seen(x):
        """What a pass keeps of a read: nothing for a blind one, the last value of a pass_end run (the first depends on
        when in the pass the device turned ready), both ends otherwise."""
        if blind(x):
            return ()
        return (x.read,) if x.key[3] in ends else (x.first, x.read)

    def emit():
        reads = tuple((x.key[1:], seen(x)) for x in buf)
        text = "io r pass " + " ".join("%#x=%s" % (x.key[3], "/".join("%#x" % v for v in seen(x)) or "-") for x in buf)
        out = Req(("r", "pass", reads), text, buf[0].pc, buf[0].n, None, None)
        buf.clear()
        return out

    def flush():
        if buf and buf[-1].key[3] in ends:
            yield emit()
        out = list(buf)
        buf.clear()
        yield from out

    for r in reqs:
        if is_plain_read(r):
            if buf and buf[-1].key == r.key:    # the plugin splits a long run of one register's reads
                buf[-1] = buf[-1]._replace(read=r.read, count=buf[-1].count + r.count)
                continue
            if buf and buf[-1].key[3] in ends:
                yield emit()
            buf.append(r)
        elif is_counter_read(r) and buf:
            yield emit()
        else:
            yield from flush()
            yield r
    yield from flush()


def fold_polls(reqs):
    """Consecutive reads of one register are one request: a status poll runs until a
    condition holds and the number of reads depends on timing, which the two builds
    do not share. The values stay diagnostic, except that two polls must agree on the first and last
    value read (same)."""
    reqs = fold_delayed_polls(reqs)
    if PROFILE["passes"]:
        reqs = fold_passes(reqs)
    prev = None
    for r in reqs:
        if prev is not None and r.key == prev.key and r.key[0] == "r" and r.wait is None and prev.wait is None:
            prev = prev._replace(read=r.read, count=prev.count + r.count)
            continue
        if prev is not None:
            yield prev
        prev = r
    if prev is not None:
        yield prev


POLL_GROUPS = []    # (lo, hi) physical ranges from `pollgroup` lines of the divergence list


def load_pollgroups(path):
    """`pollgroup LO HI REASON...` lines: physical ranges whose status polls run as many passes as the instruction count
    gives; reads there with nothing between them are one request (group_polls)."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "pollgroup":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def group_polls(reqs):
    """A run of plain reads inside a `pollgroup` range is one request: the registers it read, in any order and number."""
    run = []

    def merged():
        pas = frozenset((r.key[1], r.key[3]) for r in run)
        text = "io r poll-group " + " ".join("%#x" % pa for _, pa in sorted(pas, key=lambda x: x[1]))
        return Req(("r", "poll-group", pas), text, run[0].pc, run[0].n, None, None)

    for r in reqs:
        if POLL_GROUPS and is_plain_read(r) and any(lo <= r.key[3] < hi for lo, hi in POLL_GROUPS):
            run.append(r)
            continue
        if run:
            yield merged()
            run = []
        yield r
    if run:
        yield merged()


def same(stock, ours):
    if not agree(stock.key, ours.key):
        return False
    if stock.wait and ours.wait:
        return ours.wait[0] >= stock.wait[0] - max(stock.wait[1], PROFILE["slack"])
    if PROFILE["passes"] and is_plain_read(stock) and max(stock.count, ours.count) > 1 \
            and stock.key[3] not in PROFILE["free"] and not stock.data:
        return (stock.first, stock.read) == (ours.first, ours.read)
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


def fold_repeats(items, longest=8):
    """A block of up to `longest` records that repeats back to back becomes one copy: the stores a poll loop makes
    each pass (a saved return address, a frame word) come as many times as the build is early or late by. Applied
    to both builds' lists alike, so it hides how often a loop ran and nothing about what it stored."""
    out, i = [], 0
    while i < len(items):
        for n in range(1, longest + 1):
            if i + 2 * n <= len(items) and items[i:i + n] == items[i + n:i + 2 * n]:
                j = i + n
                while j + n <= len(items) and items[j:j + n] == items[i:i + n]:
                    j += n
                out.extend(items[i:i + n])
                i = j
                break
        else:
            out.append(items[i])
            i += 1
    return out


FIRMWARE = (0x81000000, 0x82000000)


def ram_stores(records, window=LOADER, until_firmware=False, whole_run=False, skip_pcs=(), own=None, overflow=(), skip_abs=(), code=()):
    """RAM stores from reset up to the first block outside `window`, with
    `until_firmware` up to the first block of the firmware, or with `whole_run`
    to the end. `own` (an OwnFrame) applies the stack rules; `overflow` maps code in the flash tail to the
    function it stands for, for `skip_pcs`. When it is our LinkMap, a stored code address of ours is taken
    through the map only for stores by code in the `code` ranges (`ramcode` lines) and is raw elsewhere."""
    lo, hi = window
    linked = isinstance(overflow, LinkMap)
    rt, last_rt = PROFILE["rt"], None
    for rec in records:
        hit = None
        # iris serves the Indy's uncached RAM as io records, which the stack rules and `ramfn` lines then reach too.
        if rec["k"] == "ram" or PROFILE["ram"] and rec["k"] == "io" and is_ram_io(rec):
            off = flash_offset(num(rec["pc"])) if skip_pcs else None
            if off is not None and any(lo <= named_offset(off, overflow) < hi for lo, hi in skip_pcs):
                continue
            if skip_abs and any(lo <= num(rec["pc"]) < hi for lo, hi in skip_abs):
                continue
            hit = own(num(rec["pc"]), num(rec["pa"])) if own else None
            if hit == DROP:
                continue
        if rt is not None and rec["k"] == "io" and rec["d"] == "r" and num(rec["pa"]) == rt:
            last_rt = num(rec.get("last", rec["v"]))
        if rec["k"] == "tb" and not whole_run:
            va = num(rec["va"]) & 0xFFFFFFFF
            if (FIRMWARE[0] <= va < FIRMWARE[1]) if until_firmware else not lo <= va < hi:
                return
        if rec["d" if "d" in rec else "k"] == "w" and (
                rec["k"] == "ram" or rec["k"] == "io" and is_ram_io(rec)):
            v = num(rec["v"])
            # A store of the value the real-time counter just returned holds a time, which moves with
            # the instruction count of the build under test: compare it as "the counter's value".
            if linked:
                at = flash_offset(num(rec["pc"]))
                v = link_token(v, overflow, at is not None and any(a <= overflow.named(at) < b for a, b in code))
            else:
                v = code_token(v)
            yield rec["w"], NO_ADDRESS if hit == NO_ADDRESS else num(rec["pa"]), RT_VALUE if v and num(rec["v"]) == last_rt else v


def console(records, skip=()):
    """The bytes written to the console UART, less those from code in the `skipours` ranges."""
    return bytes(num(r["v"]) & 0xFF for r in records
                 if r["k"] == "io" and r["d"] == "w" and r["w"] == 1 and num(r["pa"]) == UART_TX_PA
                 and not any(lo <= num(r.get("pc", 0)) & 0xFFFFFFFF < hi for lo, hi in skip))


def load_conmask(path):
    """`conmask REGEX REASON` lines: REGEX (no spaces) names console lines whose first group is masked."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 2)
        if f and f[0] == "conmask":
            rx = re.compile(f[1])
            if rx.groups < 1:
                raise SystemExit(f"{path}: conmask {f[1]!r} has no group to mask")
            out.append(rx)
    return out


def mask_console(data, rules):
    """The console bytes with the first group of each line a rule matches replaced by a placeholder."""
    if not rules:
        return data
    lines = []
    for line in data.split(b"\n"):
        text = line.decode("latin-1")
        for rx in rules:
            m = rx.search(text)
            if m and m.start(1) >= 0:
                text = text[:m.start(1)] + "<n>" + text[m.end(1):]
        lines.append(text.encode("latin-1"))
    return b"\n".join(lines)


def fmt_run(run):
    w, a, stride, count, v, step = run
    if count == 1:
        return "%d-byte store %#x <- %#x" % (w, a, v)
    return "%d x %d-byte stores from %#x stride %d, value %#x step %d" % (count, w, a, stride, v, step)


def load_allow(path, whole_run=False):
    """Divergence list: `ram LO HI REASON...` lines; addresses are physical. `ramfw` lines
    apply only to a whole-run comparison: the firmware's own memory."""
    allow = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and (f[0] == "ram" or f[0] == "ramfw" and whole_run):
            allow.append((int(f[1], 0), int(f[2], 0)))
    return allow


def load_ramfn(path):
    """`ramfn LO HI REASON...` lines: flash offsets of code whose RAM stores are not compared, for a
    function that stores a time it computed from the counter (the value follows the build's instruction
    count). SGI's functions and ours sit at the same offsets, so one range names both."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "ramfn":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def load_ramcode(path):
    """`ramcode LO HI REASON...` lines: SGI offsets of code whose stored code addresses (through any base register)
    compare as the SGI function they stand for, by the `--link-map`. Without a map every such value already does."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "ramcode":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def load_ramabs(path):
    """`ramabs LO HI REASON...` lines: `ramfn` for code the PROM copied to RAM, by absolute address."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "ramabs":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


STORE_OPS = {0x28: "sb", 0x29: "sh", 0x2A: "swl", 0x2B: "sw", 0x2C: "sdl", 0x2D: "sdr", 0x2E: "swr",
             0x38: "sc", 0x3C: "scd", 0x3F: "sd"}
SP = 29
FLASH_SIZE = 0x100000
DROP = "drop"       # what an OwnFrame answers for a store that is not compared
NO_ADDRESS = -1     # the address a store compares at when only its width and value count


def sp_store(word):
    """Whether an instruction word stores through the stack pointer (integer stores only)."""
    return word >> 26 in STORE_OPS and (word >> 21) & 31 == SP


def flash_offset(pc):
    """The flash offset a PROM code address reaches through either alias, or None for any other address."""
    for base in CODE_ALIASES:
        if 0 <= pc - base < FLASH_SIZE:
            return pc - base
    return None


def named_offset(off, overflow=()):
    """`off`, or the function an address in the overflow tail stands for; with our LinkMap, SGI's offset."""
    if isinstance(overflow, LinkMap):
        return overflow.named(off)
    return next((fn for lo, hi, fn in overflow if lo <= off < hi), off)


def load_ramown(path):
    """The stack rules of a divergence list: ramown LO HI, ramloc and ramstk PCLO PCHI ALO AHI (SPEC.md)."""
    own, loc, stk = [], [], []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 5)
        if f and f[0] == "ramown":
            own.append((int(f[1], 0), int(f[2], 0)))
        elif f and f[0] in ("ramloc", "ramstk"):
            (loc if f[0] == "ramloc" else stk).append(tuple(int(x, 0) for x in f[1:5]))
    return own, loc, stk


class OwnFrame:
    """The stack rules applied to one store: DROP, NO_ADDRESS or None. Overflow code counts as its function."""

    def __init__(self, rules, image, overflow=()):
        self.own, self.loc, self.stk = rules
        self.image, self.overflow = image, overflow
        self.counts = {"ramown": 0, "ramloc": 0, "ramstk": 0}

    def __call__(self, pc, pa):
        off = flash_offset(pc)
        if off is None:
            return None
        named = named_offset(off, self.overflow)
        if any(lo <= named < hi for lo, hi in self.own) and off + 4 <= len(self.image) \
                and sp_store(struct.unpack_from(">I", self.image, off)[0]):
            self.counts["ramown"] += 1
            return DROP
        for kind, rules, answer in (("ramstk", self.stk, DROP), ("ramloc", self.loc, NO_ADDRESS)):
            if any(lo <= named < hi and alo <= pa < ahi for lo, hi, alo, ahi in rules):
                self.counts[kind] += 1
                return answer
        return None


def own_frame(allow, image_path, overflow=()):
    """The OwnFrame for one run, or None when the list has no stack rule."""
    rules = load_ramown(allow) if allow else ([], [], [])
    if not any(rules):
        return None
    if rules[0] and not image_path:
        raise SystemExit("the divergence list has ramown lines: give --stock-image and --ours-image")
    return OwnFrame(rules, pathlib.Path(image_path).read_bytes() if image_path else b"", overflow)


STACK_DEVICES = {"promdata-filter"}     # the Origin 300's cache-resident stack (named sn1.node0.cpu0.promdata-filter); its stores are requests
FRAME_SCAN = 0x4000                     # bytes of a function searched for its `addiu sp, sp, -N`


def load_ramframe(path):
    """`ramframe LO HI REASON...` lines: flash offsets of code whose stores into its own stack frame are not compared."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "ramframe":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def frame_size(image, start, off):
    """The bytes the code at flash offset `off` has taken off sp: the last `addiu`/`daddiu sp, sp, -N` from `start`
    (its function's first word) to `off`, or None. The last, not the first: the function table can miss a start."""
    size = None
    for at in range(start, min(off + 4, start + FRAME_SCAN, len(image) - 3), 4):
        w = struct.unpack_from(">I", image, at)[0]
        if w >> 26 in (0x09, 0x19) and (w >> 21) & 31 == SP == (w >> 16) & 31 and w & 0x8000:
            size = 0x10000 - (w & 0xFFFF)
    return size


class FrameFold:
    """The stack-frame class: a store through sp at an offset inside the storing function's own frame, [sp, sp + N).
    The store gives sp (address less offset) and the prologue gives N; anything else still compares (SPEC.md)."""

    def __init__(self, ranges, image, overflow=()):
        self.ranges, self.image, self.overflow = ranges, image, overflow
        self.count, self.sizes = 0, {}

    def prologue(self, off):
        """(first, last) offset to search for the frame size of the code at `off`, or None."""
        if isinstance(self.overflow, LinkMap):
            if self.overflow.start(off) is not None:
                return self.overflow.frame_range(off)
        else:
            for lo, hi, _ in self.overflow:
                if lo <= off < hi:
                    return lo, off
        i = bisect.bisect_right(FUNCTIONS, off) - 1
        return (FUNCTIONS[i], off) if i >= 0 else None

    def __call__(self, rec):
        if rec["k"] not in ("ram", "io") or rec.get("d") != "w" or rec["k"] == "io" and not (
                is_ram_io(rec) or rec.get("dev", "").rsplit(".", 1)[-1] in STACK_DEVICES):
            return False
        off = flash_offset(num(rec["pc"]))
        if off is None or off + 4 > len(self.image) or not any(
                lo <= named_offset(off, self.overflow) < hi for lo, hi in self.ranges):
            return False
        word = struct.unpack_from(">I", self.image, off)[0]
        where = self.prologue(off)
        if not sp_store(word) or where is None:
            return False
        if off not in self.sizes:
            self.sizes[off] = frame_size(self.image, *where)
        if self.sizes[off] is None or word & 0xFFFF >= self.sizes[off]:
            return False
        self.count += 1
        return True


def fold_frames(records, fold):
    """`records` without the stores `fold` (a FrameFold, or None) takes for the stack-frame class."""
    return (r for r in records if not (fold and fold(r)))


def frame_folds(allow, image_path, overflow=()):
    """A FrameFold for one run, or None when the list has no `ramframe` line."""
    ranges = load_ramframe(allow) if allow else []
    if not ranges:
        return None
    if not (image_path and FUNCTIONS):
        raise SystemExit("the divergence list has ramframe lines: give --stock-image, --ours-image and --functions")
    return FrameFold(ranges, pathlib.Path(image_path).read_bytes(), overflow)


def load_reqval(path):
    """`reqval PA PCLO PCHI REASON...` lines: the value of a write to physical address PA issued from
    flash offsets [PCLO, PCHI) is not compared. For a value SGI's code takes from a stack word it never
    wrote, which compiled Rust cannot reproduce; the write itself, its place and width still are."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 4)
        if f and f[0] == "reqval":
            out.append((int(f[1], 0), int(f[2], 0), int(f[3], 0)))
    return out


def load_topups(path):
    """`topup POS STATUS TIMER LO HI REASON...` lines (physical addresses): see fold_topups."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 6)
        if f and f[0] == "topup":
            out.append(tuple(int(x, 0) for x in f[1:6]))
    return out


def fold_topups(records, rules, seen=None):
    """The audio chime's top-up loop as one request. The loop writes the ring's write position POS, reads the play
    position STATUS and waits on TIMER, and copies a chunk into the ring [LO, HI) each pass; how many passes it takes
    follows the timer's phase, which the two builds do not share. A run of such requests (and the RAM stores in it)
    that starts at a write of POS ends at any other request. It compares as the bytes stored into the ring, in order
    and as the ring's final image, with each write of POS equal to the bytes stored so far modulo the ring's size
    and the last one the final position. Passes and chunk sizes are not compared; a ring store of the wrong value,
    a skipped chunk or a write of POS ahead of its data is. `seen` collects each loop's text, so diff can print it."""
    if not rules:
        yield from records
        return
    win = None
    for rec in records:
        if win is None:
            rule = next((r for r in rules if rec["k"] == "io" and rec["d"] == "w" and num(rec["pa"]) == r[0]), None)
            if rule is None:
                yield rec
                continue
            win = {"rule": rule, "first": rec, "stream": hashlib.sha256(), "image": bytearray(rule[4] - rule[3]),
                   "bytes": 0, "passes": 0, "last": None, "bad": None}
        pos, status, timer, lo, hi = win["rule"]
        k = rec["k"]
        pa = num(rec["pa"]) if k in ("io", "ram") else None
        if k in ("tb", "xseg"):
            continue
        if k == "ram":
            if lo <= pa < hi and rec["d"] == "w":
                data = (num(rec["v"]) & ((1 << 8 * rec["w"]) - 1)).to_bytes(rec["w"], "big")
                win["stream"].update(data)
                win["image"][pa - lo:pa - lo + len(data)] = data
                win["bytes"] += len(data)
            continue
        if k == "io" and (pa, rec["d"]) in ((pos, "w"), (status, "r"), (timer, "w"), (timer, "r")):
            if pa == pos:
                v = num(rec["v"])
                if v != win["bytes"] % (hi - lo) and win["bad"] is None:
                    win["bad"] = (win["passes"], v, win["bytes"] % (hi - lo))
                win["passes"] += 1
                win["last"] = v
            continue
        yield _topup_record(win, seen)
        win = None
        yield rec
    if win is not None:
        yield _topup_record(win, seen)


def _topup_record(win, seen):
    if not win["bytes"]:
        raise SystemExit("topup: no store to the ring [%#x, %#x) in the loop at record %s" % (*win["rule"][3:], win["first"].get("n")))
    first, bad = win["first"], win["bad"]
    key = ("topup", win["bytes"], win["last"], win["stream"].hexdigest(), hashlib.sha256(win["image"]).hexdigest(), bad)
    text = "top-up loop: %d ring bytes (%d position writes), final position %#x, stream %s, ring %s%s" % (
        win["bytes"], win["passes"], win["last"], key[3][:12], key[4][:12],
        "" if bad is None else ", write %d of the position was %#x, not %#x" % bad)
    if seen is not None:
        seen.append(text)
    return {"k": "topup", "n": first.get("n"), "pc": first.get("pc", 0), "key": key, "text": text}


def load_lewrite(path):
    """`lewrite WHERE BITS REASON...` lines: a write by the little-endian CPU carries BITS the big-endian one
    wrote, for a bit the strap or the stored mode word decides rather than the PROM. WHERE is a physical address
    (an io write: CRIME control bit 8, which the PROM writes back as it read it), `ram:PA` (a RAM store: the mode
    word's copy, bit 15 clear in the little-endian flash) or `cp0:REG` (an mtc0 or dmtc0: Config's byte-order
    bit 15)."""
    out = []
    for n, line in enumerate(pathlib.Path(path).read_text().splitlines(), 1):
        f = line.split("#")[0].split(None, 3)
        if not f or f[0] != "lewrite":
            continue
        try:
            kind, _, key = f[1].rpartition(":")
            if kind not in ("", "ram", "cp0") or len(f) < 3:
                raise ValueError
            out.append((kind or "io", int(key, 0), int(f[2], 0)))
        except (ValueError, IndexError):
            raise SystemExit(f"{path}:{n}: want `lewrite PA|ram:PA|cp0:REG BITS REASON`, got {line.strip()!r}")
    return out


def apply_lewrite(rec):
    """`rec` with the bits of every matching `lewrite` line set."""
    for kind, key, bits in LE_WRITES:
        if kind == "cp0":
            hit = rec["k"] == "cp0" and rec.get("reg") == key and rec.get("op") in ("mtc0", "dmtc0") and "v" in rec
        else:
            hit = (rec["k"] == ("io" if kind == "io" else "ram") and rec.get("d", "w") == "w" and "pa" in rec
                   and num(rec["pa"]) == key and "v" in rec)
        if hit:
            rec["v"] = num(rec["v"]) | bits
    return rec


def load_lewindows(path):
    """`lewindow LO HI MAXREC REASON...` lines: [(LO, HI, MAXREC, reason)]. A divergence window of the requests
    is allowed when every request in it was issued by code in SGI's flash offsets [LO, HI) and neither
    side has more than MAXREC requests in it (window_check)."""
    out = []
    for n, line in enumerate(pathlib.Path(path).read_text().splitlines(), 1):
        f = line.split("#")[0].split(None, 4)
        if not f or f[0] != "lewindow":
            continue
        try:
            lo, hi, bound = int(f[1], 0), int(f[2], 0), int(f[3], 0)
            if lo >= hi or bound < 1 or len(f) < 5:
                raise ValueError
        except (ValueError, IndexError):
            raise SystemExit(f"{path}:{n}: want `lewindow LO HI MAXREC REASON` with LO < HI and MAXREC >= 1, got {line.strip()!r}")
        out.append((lo, hi, bound, f[4]))
    return out


def window_check(a, b, window, lines, link=()):
    """Whether one divergence window `(i, j, da, db)` of the request lists is declared: (line, None) with the
    line that covers it, or (None, why). Stock's pcs are flash offsets as they are; ours go back through `link`
    (a LinkMap or the overflow list), so the lines name SGI's offsets."""
    i, j, da, db = window
    if i + da >= len(a) and j + db >= len(b):
        return None, "the runs never agree again"
    def sgi(r, through):
        off = flash_offset(r.pc)
        return None if off is None else named_offset(off, through)
    offs = [sgi(r, ()) for r in a[i:i + da]] + [sgi(r, link) for r in b[j:j + db]]
    cover = [ln for ln in lines if all(o is not None and ln[0] <= o < ln[1] for o in offs)]
    if not cover:
        bad = [o for o in offs if o is None or not any(ln[0] <= o < ln[1] for ln in lines)]
        if not bad:
            return None, "its code spans more than one lewindow line, and no one line covers it"
        what = "a request not issued from the flash" if bad[0] is None else f"a request issued from offset {bad[0]:#x}"
        return None, f"{what} lies outside every lewindow line"
    length = max(da, db)
    for ln in cover:
        if length <= ln[2]:
            return ln, None
    return None, f"{length} requests, longer than its bound of {max(ln[2] for ln in cover)} (lewindow {cover[0][0]:#x} {cover[0][1]:#x})"


def load_cp0val(path):
    """`cp0val PCLO PCHI REASON...` lines: the value an mfc0 issued from flash offsets [PCLO, PCHI) reads is
    not compared, for CP0 Count or Random, which follow the build's instruction count. The read, its
    register and its place stay compared."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "cp0val":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def pc_offset(rec, link=None):
    """The flash offset of the code that made `rec`, as SGI's when `link` (our LinkMap) is given."""
    pc = num(rec["pc"])
    return pc & 0xFFFFF if link is None else named_offset(flash_offset(pc), link) if flash_offset(pc) is not None else -1


def mask_cp0(records, ranges, link=None):
    for rec in records:
        if ranges and rec["k"] == "cp0" and rec["op"] in ("mfc0", "dmfc0") and any(
                lo <= pc_offset(rec, link) < hi for lo, hi in ranges):
            rec = dict(rec, v="0x0")
        yield rec


def load_cacheruns(path):
    """`cacherun LO HI REASON...` lines: a folded cache run whose first operation is at flash offsets [LO, HI)
    compares as "a run happened here": its length and hash are not compared, for a sweep that ends on host
    timing (slice 4's 0x3720 loop). A run of other code, or any record after it, still compares."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "cacherun":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def mask_cache_runs(records, ranges, link=None):
    for rec in records:
        if ranges and rec["k"] == "cache" and "h" in rec and any(
                lo <= (pc_offset(rec, link) if link is not None else flash_offset(num(rec["pc"])) or -1) < hi for lo, hi in ranges):
            rec = dict(rec, free=True)
        yield rec


def load_cachecode(path):
    """`cachecode OP LO HI REASON...` lines: the virtual address of a cache operation OP is not compared when it
    lies in [LO, HI), the PROM's own code. For SGI's flush, which fills the line of its own loop: our loop is
    elsewhere. The operation, its place in the order and every other operand still compare."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 4)
        if f and f[0] == "cachecode":
            out.append((int(f[1], 0), int(f[2], 0), int(f[3], 0)))
    return out


def mask_cache_code(records, rules):
    for rec in records:
        if rules and rec["k"] == "cache" and "va" in rec and any(
                rec["op"] == op and lo <= num(rec["va"]) < hi for op, lo, hi in rules):
            rec = dict(rec, va="0x0")
        yield rec


def mask_values(records, rules, link=None):
    for rec in records:
        if rules and rec["k"] == "io" and rec["d"] == "w" and any(
                num(rec["pa"]) == pa and lo <= pc_offset(rec, link) < hi for pa, lo, hi in rules):
            rec = dict(rec, v="0x0")
        yield rec


def load_skips(path):
    """The stock requests a build leaves out on purpose: `skip LO HI REASON`
    names code addresses whose requests and stores are dropped from the stock
    trace, `skipn LO HI REASON` stock record numbers (a call into a module
    that is not rebuilt, with the shared helpers it called)."""
    pcs, windows = [], []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "skip":
            pcs.append((int(f[1], 0), int(f[2], 0)))
        elif f and f[0] == "skipn":
            windows.append((int(f[1], 0), int(f[2], 0)))
    return pcs, sorted(windows)


def load_skips_ours(path):
    """`skipours LO HI REASON`: code addresses whose requests, and console bytes, are dropped from our trace,
    for code the stock image does not have (the unpacker of a packed image)."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "skipours":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def drop_skipped(records, skips):
    """The records of a trace outside the skipped code and windows. Block and
    segment records stay, since they mark where the run is."""
    pcs, windows = skips
    if not pcs and not windows:
        yield from records
        return
    for rec in records:
        if rec["k"] in ("tb", "xseg"):
            yield rec
            continue
        n = rec.get("n", 0)
        if any(lo <= n <= hi for lo, hi in windows):
            continue
        if "pc" in rec and any(lo <= num(rec["pc"]) & 0xFFFFFFFF < hi for lo, hi in pcs):
            continue
        yield rec


def drop_allowed(stores, allow):
    """Stores outside every listed range. This runs before folding: a run of
    stores through the stack's addresses splits at a different place when
    the two builds' frames differ."""
    return [s for s in stores if not any(a <= s[1] and s[1] + s[0] <= b for a, b in allow)]


def load_heap(path):
    """`heap LO HI REASON` physical range of the firmware heap, `heapbyte PA REASON` a one-byte device
    register that receives a heap pointer a byte at a time."""
    ranges, byte_regs = [], set()
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "heap":
            ranges.append((int(f[1], 0), int(f[2], 0)))
        elif f and f[0] == "heapbyte":
            byte_regs.add(int(f[1], 0))
    return ranges, byte_regs


def wild_heap(reqs, heap):
    """Requests with heap pointers wild: a cache address, a value written or a pointer byte compares equal
    to any other heap pointer. Omitted installers allocate, so the two builds' heaps sit apart."""
    ranges, byte_regs = heap

    def ptr(x):
        if not isinstance(x, int) or x >> 32 not in (0, 0xFFFFFFFF) or (x & 0xFFFFFFFF) >> 29 not in (0, 4, 5):
            return False
        return any(lo <= x & 0x1FFFFFFF < hi for lo, hi in ranges)

    for r in reqs:
        k = r.key
        if k[0] == "w" and k[1] == 1 and k[3] in byte_regs:
            k = k[:4] + ("heap",) + k[5:]
        yield r._replace(key=k[:2] + tuple("heap" if ptr(e) else e for e in k[2:]))


def load_lowio(path):
    """`lowio LO HI REASON` lines: physical ranges where unnamed io records stand in for RAM."""
    out = []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] == "lowio":
            out.append((int(f[1], 0), int(f[2], 0)))
    return out


def resync(a, b, i, j, k=12, reach=3000):
    """After a divergence at a[i], b[j]: the smallest (da, db) such that the next `k` requests from a[i+da] and
    b[j+db] agree one for one, searching `reach` requests on either side; None when there is none."""
    def run(x, y):
        return all(same(a[x + t], b[y + t]) for t in range(k))
    index = {}
    for db in range(min(reach, len(b) - j - k)):
        index.setdefault(b[j + db].key[:5], []).append(db)
    best = None
    for da in range(min(reach, len(a) - i - k)):
        for db in index.get(a[i + da].key[:5], ()):
            if best is not None and da + db >= best[0] + best[1]:
                continue
            if run(i + da, j + db):
                best = (da, db)
        if best is not None and da >= best[0] + best[1]:
            break
    return best


def diverge_windows(a, b, k=12, reach=3000):
    """Walk two request lists, resynchronising after each divergence: the list of (index in a, index in b,
    requests of a left out, requests of b left out)."""
    out, i, j = [], 0, 0
    while i < len(a) and j < len(b):
        if same(a[i], b[j]):
            i += 1
            j += 1
            continue
        found = resync(a, b, i, j, k, reach)
        if found is None:
            out.append((i, j, len(a) - i, len(b) - j))
            break
        out.append((i, j) + found)
        i, j = i + found[0], j + found[1]
    return out


def cmd_diff(args):
    status = 0
    cut = until_outside if args.to_post1 else until_firmware if getattr(args, "to_firmware", False) and not getattr(args, "whole_run", False) else (lambda r: r)
    LE_WRITES[:] = load_lewrite(args.allow) if args.allow else []
    skips = load_skips(args.allow) if args.allow else ([], [])
    LOW_IO[:] = load_lowio(args.allow) if args.allow else []
    tail = until_idle if getattr(args, "until_idle", False) else (lambda r: r)
    rules = load_reqval(args.allow) if args.allow else []
    cp0val = load_cp0val(args.allow) if args.allow else []
    cacheruns = load_cacheruns(args.allow) if args.allow else []
    cachecode = load_cachecode(args.allow) if args.allow else []
    topups = load_topups(args.allow) if args.allow else []
    lewindows = load_lewindows(args.allow) if args.allow else []
    tops = ([], [])
    heap = load_heap(args.allow) if args.allow else ([], set())
    POLL_GROUPS[:] = load_pollgroups(args.allow) if args.allow else []
    ovf = OVERFLOW if getattr(args, "ovf_map", None) else ()
    if getattr(args, "link_map", None):
        if ovf:
            raise SystemExit("--link-map and --ovf-map describe the same thing: give one")
        if not FUNCTIONS:
            raise SystemExit("--link-map needs --functions: a stored code address compares as SGI's function")
        ovf = load_link_map(args.link_map)
    framed = (frame_folds(args.allow, getattr(args, "stock_image", None)), frame_folds(args.allow, getattr(args, "ours_image", None), ovf))
    a = group_polls(fold_polls(requests(cut(drop_skipped(tail(mask_cache_runs(mask_cp0(mask_cache_code(mask_values(fold_frames(fold_topups(raw(args.stock, getattr(args, "stock_le", False)), topups, tops[0]), framed[0]), rules), cachecode), cp0val), cacheruns)), skips)))))
    ours_skips = (load_skips_ours(args.allow) if args.allow else [], [])
    through = ovf if isinstance(ovf, LinkMap) else None
    b = group_polls(fold_polls(requests(cut(drop_skipped(tail(mask_cache_runs(mask_cp0(mask_cache_code(mask_values(fold_frames(fold_topups(raw(args.ours, getattr(args, "ours_le", False)), topups, tops[1]), framed[1]), rules, through), cachecode), cp0val, through), cacheruns, through)), ours_skips)))))
    if heap[0]:
        a, b = wild_heap(a, heap), wild_heap(b, heap)
    windowed = getattr(args, "resync", False) or bool(lewindows)
    if windowed:
        a, b = list(a), list(b)
        windows = diverge_windows(a, b)
        verdicts = [window_check(a, b, w, lewindows, ovf) for w in windows] if lewindows else []
        undeclared = sum(why is not None for _, why in verdicts)
        print(f"requests: {len(a)} stock, {len(b)} ours, {len(windows)} " + (
            f"windows, {len(windows) - undeclared} declared (lewindow), {undeclared} not" if lewindows else "divergence windows")
              + f" ({sum(w[2] for w in windows)} stock and {sum(w[3] for w in windows)} ours requests inside them)")
        for n, (i, j, da, db) in enumerate(windows, 1):
            if n > getattr(args, "show", 20) and not (verdicts and verdicts[n - 1][1]):
                continue
            regs = sorted({x.text.split()[3] for x in a[i:i + da] + b[j:j + db] if x.text.startswith("io")})
            how = ""
            if verdicts:
                line, why = verdicts[n - 1]
                how = f"; declared by lewindow {line[0]:#x} {line[1]:#x} {line[2]} ({line[3]})" if line else f"; NOT DECLARED: {why}"
            print(f"  window {n}: stock request {i + 1} (pc {a[i].pc:#x}), -{da} stock +{db} ours; registers {' '.join(regs[:8])}{how}")
        if undeclared or windows and not lewindows:
            status = 1
    if not windowed:
        seen = collections.deque(maxlen=4)
        n, bad = 0, 0
        diag = 0
        for n, (x, y) in enumerate(zip(a, b), 1):
            if not same(x, y):
                print(f"requests: first divergence at request {n}")
                for t in seen:
                    print("   ", t)
                print(f"  stock {x.text}   (pc {x.pc:#x}, record {x.n})")
                print(f"  ours  {y.text}   (pc {y.pc:#x}, record {y.n})")
                if agree(x.key, y.key):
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
        for who, texts in zip(("stock", "ours"), tops):
            for text in texts:
                print(f"{who} {text}")
        if framed[0]:
            print(f"stack-frame class (requests): {framed[0].count} stock and {framed[1].count} ours stores folded")
    else:
        bad = 0
    status |= bool(bad)

    if args.ram:
        allow = load_allow(args.allow, args.whole_run) if args.allow else []
        skip_pcs = load_ramfn(args.allow) if args.allow else []
        skip_abs = load_ramabs(args.allow) if args.allow else []
        ramcode = load_ramcode(args.allow) if args.allow else []
        own = (own_frame(args.allow, getattr(args, "stock_image", None)),
               own_frame(args.allow, getattr(args, "ours_image", None), ovf))
        ramfold = (frame_folds(args.allow, getattr(args, "stock_image", None)), frame_folds(args.allow, getattr(args, "ours_image", None), ovf))
        def kept(path, own, overflow, fold):
            le = getattr(args, "stock_le", False) if path == args.stock else getattr(args, "ours_le", False)
            every = list(ram_stores(drop_skipped(fold_frames(raw(path, le), fold), skips) if path == args.stock else fold_frames(raw(path, le), fold),
                                    until_firmware=args.to_firmware, whole_run=args.whole_run, skip_pcs=skip_pcs,
                                    own=own, overflow=overflow, skip_abs=skip_abs, code=ramcode))
            kept = list(fold_stores(drop_allowed(every, allow)))
            return len(every), fold_repeats(kept, PROFILE["fold"]) if PROFILE["ram"] else kept
        na, ka = kept(args.stock, own[0], (), ramfold[0])
        nb, kb = kept(args.ours, own[1], ovf, ramfold[1])
        left = "".join(f"\n  {k} {own[0].counts[k]} stock and {own[1].counts[k]} ours stores" for k in own[0].counts) if own[0] else ""
        if ka == kb:
            print(f"ram stores: identical, {len(ka)} records ({na} stock and {nb} ours stores before "
                  f"the ram lines)" + (f"; stack rules applied to:{left}" if left else ""))
        else:
            i = next((i for i, (x, y) in enumerate(zip(ka, kb)) if x != y), min(len(ka), len(kb)))
            print(f"ram stores: first divergence at record {i + 1} ({len(ka)} stock, {len(kb)} ours)")
            for r in ka[max(0, i - 2):i + 3]:
                print("  stock", fmt_run(r))
            for r in kb[max(0, i - 2):i + 3]:
                print("  ours ", fmt_run(r))
            status = 1
        if ramfold[0]:
            print(f"stack-frame class (ram stores): {ramfold[0].count} stock and {ramfold[1].count} ours stores folded")
    ca = console(raw(args.stock, getattr(args, "stock_le", False)))
    cb = console(raw(args.ours, getattr(args, "ours_le", False)), load_skips_ours(args.allow) if args.allow else ())
    conmask = load_conmask(args.allow) if args.allow else []
    ma, mb = mask_console(ca, conmask), mask_console(cb, conmask)
    if ma == mb:
        print(f"console: identical, {len(ca)} bytes")
    else:
        i = next((i for i, (x, y) in enumerate(zip(ma, mb)) if x != y), min(len(ma), len(mb)))
        print(f"console: differs at byte {i}: stock {ma[i:i + 20]!r}, ours {mb[i:i + 20]!r}")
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
    """Every block that ran in the loader's range, or in each --window, by
    first-run address (needs dev tb)."""
    windows = [(num(lo), num(hi)) for lo, hi in args.window] or [LOADER]
    for rec in raw(args.trace):
        if rec["k"] == "tb":
            va = num(rec["va"]) & 0xFFFFFFFF
            if any(lo <= va < hi for lo, hi in windows):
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


def cmd_cut(args):
    """Copy a trace up to the record that sends the last byte of TEXT to the console and end it there, so one long stock
    capture serves every shorter slice. Exits 1 when the text never appears."""
    want = args.text.encode().decode("unicode_escape").encode("latin-1")
    seen = b""
    with open(args.trace, encoding="utf-8") as src, open(args.out, "w", encoding="utf-8") as dst:
        dst.write(src.readline())
        for line in src:
            dst.write(line)
            if '"k":"io"' not in line or '"d":"w"' not in line:
                continue
            r = json.loads(line)
            if r["w"] == 1 and num(r["pa"]) == UART_TX_PA:
                seen = (seen + bytes([num(r["v"]) & 0xFF]))[-len(want):]
                if seen == want:
                    dst.write('{"k":"end","n":%d,"ic":%d,"stop":"text"}\n' % (r["n"], r["ic"]))
                    print("cut at record %d, instruction %d" % (r["n"], r["ic"]))
                    return 0
    print("the console never sent %r" % args.text)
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
    for name in STATE_FILES:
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
    p.add_argument("--functions", help="octane, origin200 and origin300: the rebuild's functions.txt, so a stored code address "
                   "compares as the function it lies in")
    p.add_argument("--ovf-map", help="origin200: the overlay's .ovf list, so a stored address in the flash tail "
                   "compares as the function it stands for")
    p.add_argument("--link-map", help="a free link's address map (SPEC.md): our code is placed anywhere, and the stack rules, "
                   "`ramfn` and `ramcode` lines keep SGI's offsets; the frame sizes are read in --ours-image")
    p.add_argument("--code-window", metavar="BASE[,BASE...]:SIZE", help="origin200: the code is a program loaded to RAM (the base I/O PROM) "
                   "that runs at each BASE, SIZE bytes, in place of the PROM's flash aliases, and --functions lists offsets from BASE")
    p.add_argument("--stop-block", metavar="PA", help="end every trace read before the first run of the block at this physical address "
                   "(a slice whose stock run prints nothing to stop on; needs a dev tb trace)")
    p.add_argument("--machine", default="o2", choices=("o2", "octane", "origin200", "origin300", "indy", "indigo2"),
                   help="whose registers the timed waits and the console come from")
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("norm")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_norm)
    s = sub.add_parser("entries")
    s.add_argument("trace")
    s.set_defaults(fn=cmd_entries)
    s = sub.add_parser("cut")
    s.add_argument("trace")
    s.add_argument("text", help="console text, with backslash escapes")
    s.add_argument("out")
    s.set_defaults(fn=cmd_cut)
    s = sub.add_parser("executed")
    s.add_argument("trace")
    s.add_argument("--window", nargs=2, action="append", default=[], metavar=("LO", "HI"),
                   help="an address range to list (repeatable); the loader's by default")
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
    s.add_argument("--to-firmware", action="store_true",
                   help="with --ram, compare stores up to the firmware's first block, not the loader's end")
    s.add_argument("--whole-run", action="store_true",
                   help="with --ram, compare stores to the end of the traces")
    s.add_argument("--allow", action="append", help="divergence list; a second one adds its lines to the first")
    s.add_argument("--stock-image", help="origin200: the stock run's PROM image, to decode the stores a ramown line names")
    s.add_argument("--ours-image", help="origin200: the image under test (with --ovf-map for its overflow code)")
    s.add_argument("--until-idle", action="store_true",
                   help="end both traces at the last request that is not an input poll (a graphical console)")
    s.add_argument("--stock-le", action="store_true", help="the first trace is of a little-endian CPU (compare by byte address)")
    s.add_argument("--ours-le", action="store_true", help="the second trace is of a little-endian CPU (compare by byte address)")
    s.add_argument("--resync", action="store_true",
                   help="after a request divergence find where the two runs agree again and report each window")
    s.add_argument("--show", type=int, default=20, help="with --resync, how many windows to list")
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
    set_profile(args.machine)
    if args.stop_block:
        STOP_BLOCK[:] = [int(args.stop_block, 0)]
    if args.code_window:
        bases, _, size = args.code_window.rpartition(":")
        set_code_window([int(b, 0) for b in bases.split(",")], int(size, 0))
    if args.functions:
        load_functions(args.functions)
    if args.ovf_map:
        load_overflow(args.ovf_map)
    if isinstance(getattr(args, "allow", None), list):
        import tempfile
        joined = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
        joined.write("".join(pathlib.Path(a).read_text() + "\n" for a in args.allow))
        joined.close()
        args.allow = joined.name
    sys.exit(args.fn(args) or 0)


if __name__ == "__main__":
    main()
