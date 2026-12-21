#!/usr/bin/env python3
"""Run SGI's second copy of the platform file (IP32.c) and the rebuilt routines on QEMU's o2 and compare them.

    ip32_alt_copy_qemu.py --origami DIR --qemu DIR --work DIR --unpack DIR --fixture-elf FILE --fixture-bin FILE
                          [--seeds N] [--only NAME]... [--flip OFFSET] [--builds stock,fixture]

Both builds boot to the first `Option? ` (console=d) with the pc-trace plugin recording the device requests. Then the
host stops the guest through its gdbstub (`tools/launcher gdb`) and calls each routine by hand: argument registers,
statics and scratch memory are set, the return address is a marker, and the run goes to the return (or to the first call
of a routine that never returns: an assertion, a panic, a power-off or reset request). A `sync` before each call marks
its place in the request trace. A scenario passes when the two builds agree on how it ended, the return value, the
memory it owns and the statics, and make the same requests in the same order (tools/compare/promtrace.py's rules: a
write by width, address and value, a read by width and address). The stock routines are SGI's at 0x81022c40 to 0x81023e30;
the fixture's are loaded from the `--fixture-elf` into RAM at 0x810a0000, where the fixture build keeps them, after
the boot, since they do not fit the flash segment. Exit status 1 when any scenario differs or any routine fails to run.
"""
import argparse
import collections
import json
import os
import pathlib
import random
import re
import shutil
import struct
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve()
REPO = HERE.parents[5]
sys.path.insert(0, str(REPO / "tools" / "compare"))
import promtrace as pt  # noqa: E402

K1 = 0xFFFFFFFF00000000
BUF = K1 | 0xA13E0000          # scratch memory the routines are given (zeroed for each scenario)
STACK = K1 | 0xA13F8000
PAD = K1 | 0xA13D0000          # one `sync` per scenario, the markers in the trace
RET = K1 | 0xA13D0800          # where a routine returns to
BUF_LEN = 0x1000
ALT_TEXT, ALT_LEN = 0x810A0000, 0x10C4
POINTER = ((0x80000000, 0x82000000), (0xA0000000, 0xA2000000))
SPEC_LIMIT = 30_000_000
GPRS = ("at v0 v1 a0 a1 a2 a3 a4 a5 a6 a7 t0 t1 t2 t3 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra "
        "sr lo hi pc").split()

# Calls out of the copy that do not return (or wait for a key): a scenario ends at the first call, with its arguments.
TERMINAL = {
    "assert_fail": (0x81003F5C, "alt_assert_fail"), "panic": (0x8103A76C, "alt_panic"),
    "blink_a": (0x81004E34, "alt_soft_reset_request"), "blink_b": (0x81004E50, "alt_hard_reset_request"),
    "power_off": (0x81002F60, "alt_power_off"),
}
STATICS = {   # name: (stock address, rebuilt symbol)
    "first_start": (0x81054260, "start::FIRST_START"), "isa_ready": (0x81054264, "start::ISA_READY"),
    "icache_size": (0x81060030, "ICACHE_SIZE"), "dcache_size": (0x81060034, "DCACHE_SIZE"),
    "scache_size": (0x81060038, "SCACHE_SIZE"), "scache_copy": (0x8106003C, "SCACHE_SIZE_COPY"),
    "icache_line": (0x81060044, "ICACHE_LINE"), "dcache_line": (0x81060048, "DCACHE_LINE"),
    "scache_line": (0x8106004C, "SCACHE_LINE"), "memory_size": (0x81062590, "ip32_alt_copy::MEMORY_SIZE_CACHE"),
}
# name: (stock entry, rebuilt symbol, argument kinds, what v0 is: "" none, "val", "byte", "str", "node")
FUNCS = {
    "fn_022c40": (0x81022C40, "ip32_alt_copy_fn_022c40", "c", ""),
    "fn_022c64": (0x81022C64, "ip32_alt_copy_fn_022c64", "s", ""),
    "code_022c98": (0x81022C98, "unlisted_code_022c98", "", "str"),
    "name_serial0": (0x81022CA4, "console_name_serial0", "", "str"),
    "name_keyboard": (0x81022CB0, "console_name_keyboard", "", "str"),
    "name_pointer": (0x81022CBC, "console_name_pointer", "", "str"),
    "fn_022cc8": (0x81022CC8, "ip32_alt_copy_fn_022cc8", "b", ""),
    "code_022d00": (0x81022D00, "unlisted_code_022d00", "h", "byte"),
    "fn_022d30": (0x81022D30, "ip32_alt_copy_fn_022d30", "b", ""),
    "harreset": (0x81022DDC, "cpu_harreset_022ddc", "", ""),
    "softreset": (0x81022E08, "cpu_softreset_022e08", "", ""),
    "fn_022e3c": (0x81022E3C, "ip32_alt_copy_fn_022e3c", "", ""),
    "fn_022eb8": (0x81022EB8, "ip32_alt_copy_fn_022eb8", "w", ""),
    "fn_022ff0": (0x81022FF0, "ip32_alt_copy_fn_022ff0", "", ""),
    "fn_02308c": (0x8102308C, "ip32_alt_copy_fn_02308c", "", "val"),
    "code_02324c": (0x8102324C, "unlisted_code_02324c", "dws", ""),
    "fn_0232c4": (0x810232C4, "ip32_alt_copy_fn_0232c4", "o", ""),
    "fn_023330": (0x81023330, "ip32_alt_copy_fn_023330", "v", "val"),
    "code_023358": (0x81023358, "unlisted_code_023358", "ec", ""),
    "fn_0233ac": (0x810233AC, "ip32_alt_copy_fn_0233ac", "n", ""),
    "fn_023478": (0x81023478, "ip32_alt_copy_fn_023478", "n", ""),
    "fn_023540": (0x81023540, "ip32_alt_copy_fn_023540", "n", ""),
    "fn_023574": (0x81023574, "ip32_alt_copy_fn_023574", "t", ""),
    "fn_023664": (0x81023664, "ip32_alt_copy_fn_023664", "", "node"),
    "fn_0236bc": (0x810236BC, "ip32_alt_copy_fn_0236bc", "p", ""),
    "fn_023888": (0x81023888, "ip32_alt_copy_fn_023888", "", "val"),
    "code_023890": (0x81023890, "unlisted_code_023890", "", "val"),
    "fn_023ad4": (0x81023AD4, "ip32_alt_copy_fn_023ad4", "", ""),
    "fn_023bac": (0x81023BAC, "ip32_alt_copy_fn_023bac", "wwww", ""),
    "fn_023c04": (0x81023C04, "ip32_alt_copy_fn_023c04", "xyl", ""),
    "fn_023c4c": (0x81023C4C, "ip32_alt_copy_fn_023c4c", "m", ""),
    "fn_023cd4": (0x81023CD4, "ip32_alt_copy_fn_023cd4", "", "val"),
}
# What the model cannot answer or must not be asked, by routine; the notebook says why.
EXCLUDED = {
    "fn_022cc8": "reads the board address through the live 1-wire reader; on the model the two builds read different bytes",
    "fn_022d30": "formats the board address the same reader returns; same difference",
    "code_02324c": "writes the live flash chip; a write outside its command sequence has no defined answer",
    "fn_02308c": "reports the CPU clock from the CRIME timer against the host-timed model, not a seedable value",
}
# Routines whose first call asks the machine to reset or power off; they run last and end the machine.
ENDS_MACHINE = {"harreset", "softreset", "fn_022eb8"}
VALUES = {
    "code_022d00": [0xFFFD, 0, 1, 5, 9, 10, 11, 12, 15, 16, 17, 30, 0x41, 0xFF, 0x100, 0xFFFF],
    "fn_023330": [0, 1, 2, 3, 4, 5, 16, 17, 31, 32, 33, 1000, 0x1000, 0x1001, 0x3FFF, 0x80000000],
}
COUNTS = {"code_022d00": len(VALUES["code_022d00"]), "fn_023330": len(VALUES["fn_023330"]), "code_022c98": 2,
          "name_serial0": 2, "name_keyboard": 2, "name_pointer": 2, "fn_023888": 2, "code_023890": 4, "fn_023cd4": 4}
CACHE_SIZES = [0, 0x4000, 0x8000, 0x10000, 0x100000, 0x200000, 0x1000, 0x3000]
CACHE_LINES = [0, 1, 2, 16, 32, 64, 128, 3]


def se(v):
    return v | K1 if v & 0x80000000 else v


def is_pointer(w):
    return any(lo <= w < hi for lo, hi in POINTER) and not 0xA13E0000 <= w < 0xA13E1000


class Elf:
    def __init__(self, path):
        self.d = d = pathlib.Path(path).read_bytes()
        phoff, = struct.unpack(">I", d[28:32])
        phentsize, phnum = struct.unpack(">HH", d[42:46])
        self.segs = [struct.unpack(">8I", d[phoff + i * phentsize:phoff + (i + 1) * phentsize]) for i in range(phnum)]
        shoff, = struct.unpack(">I", d[32:36])
        shentsize, shnum = struct.unpack(">HH", d[46:50])
        secs = [struct.unpack(">10I", d[shoff + i * shentsize:shoff + (i + 1) * shentsize]) for i in range(shnum)]
        self.sym = {}
        for s in secs:
            if s[1] != 2:
                continue
            so = secs[s[6]][4]
            for k in range(s[5] // 16):
                nm, val, sz, info, oth, shn = struct.unpack(">IIIBBH", d[s[4] + 16 * k:s[4] + 16 * k + 16])
                end = d.index(b"\0", so + nm)
                self.sym.setdefault(d[so + nm:end].decode("latin-1"), val)

    def alt_blob(self):
        for t, off, va, pa, fsz, msz, fl, al in self.segs:
            if t == 1 and va == ALT_TEXT:
                return self.d[off:off + fsz]
        raise SystemExit("no segment at %#x in the fixture ELF" % ALT_TEXT)

    def find(self, path):
        """A symbol by Rust path (`start::FIRST_START`) or plain name, whichever mangling the build used."""
        if path in self.sym:
            return self.sym[path]
        parts = path.split("::")
        pat = re.compile("^_R.*" + "".join(r"\d+%s" % re.escape(p) for p in parts) + r"(\.\d+)?$")
        hits = [a for n, a in self.sym.items() if pat.match(n)]
        return hits[0] if hits else None


class Scenario:
    def __init__(self, idx, name, label, args, buf, statics, extra=()):
        self.idx, self.name, self.label, self.args, self.buf, self.statics, self.extra = idx, name, label, args, buf, statics, extra


def make_scenarios(seeds, only):
    out = []
    for name, (entry, osym, kind, ret) in FUNCS.items():
        if only and name not in only:
            continue
        if name in EXCLUDED or name in ENDS_MACHINE:
            continue
        for s in range(COUNTS.get(name, seeds)):
            rng = random.Random("%s:%d" % (name, s))
            buf = bytearray(BUF_LEN)
            args = []
            for c in kind:
                if c == "c":
                    args.append(rng.choice([0, 0x41, 0xFF, 0x141, 0x1FF, 0x7A, 0x0A]))
                elif c == "s":
                    buf[0x400:0x40A] = b"component\0"
                    args.append(BUF + 0x400)
                elif c == "b":
                    args.append(BUF + 0x100)
                elif c == "h":
                    args.append(VALUES[name][s])
                elif c == "w":
                    args.append(rng.getrandbits(32) if name == "fn_023bac" else rng.choice([0, 1, 2]))
                elif c == "o":
                    args.append(rng.choice([0, 1, 5]))
                elif c == "m":
                    args.append(rng.choice([0, 0x10, 0x20, 0x30, 0xFF, 0x1234]))
                elif c == "e":
                    args.append(BUF + 0x2E0)
                elif c in "ntp":
                    args.append(BUF)
                elif c == "x":
                    buf[0x440:0x44A] = b"expr text\0"
                    args.append(BUF + 0x440)
                elif c == "y":
                    buf[0x480:0x487] = b"file.c\0"
                    args.append(BUF + 0x480)
                elif c == "l":
                    args.append(rng.choice([0, 1, 840, 0xFFFFF]))
                elif c == "v":
                    args.append(VALUES[name][s])
            if kind == "ec":
                args = [rng.choice([0, 1, 2, 3]), BUF + 0x2E0]
                buf[0x2E0] = rng.getrandbits(8)
            if kind == "t":
                buf[4:8] = struct.pack(">I", rng.choice([3, 4, 7, 3, 4, 7, 8, 0, 9]))
            statics = {"first_start": rng.choice([0, 1]), "isa_ready": rng.choice([0, 1]),
                       "memory_size": 0xDEADBEEF}
            for n in ("icache_size", "dcache_size", "scache_size", "scache_copy"):
                statics[n] = rng.choice(CACHE_SIZES)
            for n in ("icache_line", "dcache_line", "scache_line"):
                statics[n] = rng.choice(CACHE_LINES)
            out.append(Scenario(len(out), name, "%s#%d" % (name, s), args, bytes(buf), statics))
    return out


class Build:
    """One build under test: its entry points, terminal calls and statics."""

    def __init__(self, label, elf=None):
        self.label = label
        if elf is None:
            self.entry = {n: se(f[0]) for n, f in FUNCS.items()}
            self.term = {se(a): n for n, (a, _) in TERMINAL.items()}
            self.statics = {n: se(a) for n, (a, _) in STATICS.items()}
        else:
            self.entry = {n: se(elf.find("ip32_alt_copy::" + f[1]) or elf.find(f[1]) or 0) for n, f in FUNCS.items()}
            self.term = {se(elf.sym[w]): n for n, (_, w) in TERMINAL.items()}
            self.statics = {n: se(elf.find(s) or 0) for n, (_, s) in STATICS.items()}
            missing = [n for n, a in {**self.entry, **self.statics}.items() if not a]
            if missing:
                raise SystemExit("no symbol in the fixture for: " + " ".join(missing))
        self.elf = elf


def gdb_script(build, batch, run_dir, alt_blob, end_idx):
    """The gdb commands for one attach: save the machine, run each scenario, put the machine back."""
    L = ["set pagination off", "set confirm off"]
    for g in GPRS:
        L.append("set $sv_%s = $%s" % (g, g))
    stat_addr = build.statics
    for n, a in stat_addr.items():
        L.append("set $ss_%s = *(unsigned int*)%#x" % (n, a))
    L.append("break *%#x" % RET)
    for a in build.term:
        L.append("break *%#x" % a)
    L.append("""define dumpw
  printf "@@W"
  set $k = 0
  while $k < $arg1
    printf " %x", *(unsigned int*)($arg0 + 4*$k)
    set $k = $k + 1
  end
  printf "\\n"
end
define dumpn
  if $arg0 != 0
    dumpw $arg0 16
    set $j = 0
    while $j < 16
      set $w = *(unsigned int*)($arg0 + 4*$j)
      if $w >= 0x81060000 && $w < 0x81200000
        set $c = *(unsigned char*)(long)(int)$w
        if $c >= 0x20 && $c < 0x7f
          printf "@@P %s\\n", (char*)(long)(int)$w
        end
      end
      set $j = $j + 1
    end
  end
end
define dumptree
  dumpn $arg0
  set $i = 0
  while $i < 16
    set $t = *(unsigned int*)($arg0 + 4*$i)
    if $t >= 0x81060000 && $t < 0x81200000
      set $q = (long)(int)$t
      set $c = *(unsigned char*)$q
      if $c < 0x20 || $c >= 0x7f
        dumpn $q
      end
    end
    set $i = $i + 1
  end
end
define dumpargs
  printf "@@A %x %x %x %x\\n", $a0 & 0xffffffff, $a1 & 0xffffffff, $a2 & 0xffffffff, $a3 & 0xffffffff
  foreach_str $a0
  foreach_str $a1
end
define foreach_str
  set $u = $arg0 & 0xffffffff
  if ($u >= 0x81000000 && $u < 0x82000000) || ($u >= 0xa1000000 && $u < 0xa2000000)
    set $c = *(unsigned char*)$arg0
    if $c >= 0x20 && $c < 0x7f
      printf "@@AS %s\\n", (char*)$arg0
    end
  end
end""")
    if alt_blob is not None:
        L.append("restore /run-output/alt.bin binary %#x" % (K1 | ALT_TEXT))
    for sc in batch:
        L.append("printf \"@@BEGIN %d\\n\"" % sc.idx)
        (run_dir / ("s%d.bin" % sc.idx)).write_bytes(sc.buf)
        L.append("restore /run-output/s%d.bin binary %#x" % (sc.idx, BUF))
        for n, v in sc.statics.items():
            L.append("set {unsigned int}%#x = %#x" % (stat_addr[n], v))
            if n in ("first_start", "isa_ready"):
                L.append("set {unsigned char}%#x = %#x" % (stat_addr[n], v))
        L.append("set {unsigned int}%#x = 0x0000000f" % (PAD + 4 * sc.idx))
        L.append("set $pc = %#x" % (PAD + 4 * sc.idx))
        L.append("stepi")
        L.append("set {unsigned int}%#x = 0" % RET)
        L.append("set $sp = %#x" % STACK)
        L.append("set $ra = %#x" % RET)
        for i, a in enumerate(sc.args[:4]):
            L.append("set $a%d = %#x" % (i, se(a & 0xFFFFFFFF)))
        L.append("set $pc = %#x" % build.entry[sc.name])
        L.append("continue")
        L.append("printf \"@@END %lx %lx %lx\\n\", $pc, $v0, $v1")
        L.append("dumpargs")
        if FUNCS[sc.name][3] == "str":
            L.append("printf \"@@RS %s\\n\", (char*)$v0")
        for off, nw in ((0, 16), (0x100, 16), (0x200, 16), (0x2E0, 12), (0x300, 4)):
            L.append("dumpw %#x %d" % (BUF + off, nw))
        for n in stat_addr:
            L.append("printf \"@@S %s %%x\\n\", *(unsigned int*)%#x" % (n, stat_addr[n]))
        if FUNCS[sc.name][3] == "node" or "n" in FUNCS[sc.name][2] or "p" in FUNCS[sc.name][2] or "t" in FUNCS[sc.name][2]:
            L.append("printf \"@@TREE\\n\"")
            L.append("dumptree %#x" % BUF)
            if FUNCS[sc.name][3] == "node":
                L.append("if $v0 != 0")
                L.append("dumptree $v0")
                L.append("end")
        L.append("printf \"@@DONE %d\\n\"" % sc.idx)
    # a last marker closes the final scenario's requests before the guest resumes and idles
    L.append("set {unsigned int}%#x = 0x0000000f" % (PAD + 4 * end_idx))
    L.append("set $pc = %#x" % (PAD + 4 * end_idx))
    L.append("stepi")
    for n, a in stat_addr.items():
        L.append("set {unsigned int}%#x = $ss_%s" % (a, n))
    for g in GPRS:
        L.append("set $%s = $sv_%s" % (g, g))
    return "\n".join(L) + "\n"


def parse_gdb(text):
    """The `@@` lines of one attach, by scenario."""
    out, cur = {}, None
    for line in text.splitlines():
        if not line.startswith("@@"):
            continue
        tag, _, rest = line[2:].partition(" ")
        if tag == "BEGIN":
            cur = out[int(rest)] = {"w": [], "s": {}, "tree": [], "as": [], "end": None, "a": None, "done": False}
        elif cur is None:
            continue
        elif tag == "END":
            f = rest.split()
            cur["end"] = (int(f[0], 16) & 0xFFFFFFFF, int(f[1], 16), int(f[2], 16))
        elif tag == "A":
            cur["a"] = [int(x, 16) for x in rest.split()]
        elif tag == "RS":
            cur["rs"] = rest
        elif tag == "AS":
            cur["as"].append(rest)
        elif tag == "W":
            words = [int(x, 16) for x in rest.split()]
            (cur["tree"] if cur.get("intree") else cur["w"]).append(words)
        elif tag == "P":
            cur["tree"].append(rest)
        elif tag == "S":
            n, v = rest.split()
            cur["s"][n] = int(v, 16)
        elif tag == "TREE":
            cur["intree"] = True
        elif tag == "DONE":
            cur["done"] = True
    return out


def mask(words):
    return [("P" if is_pointer(w) else w) for w in words]


def observe(build, sc, o):
    """What a scenario did, in terms the two builds share."""
    pc, v0, v1 = o["end"]
    if pc == (RET & 0xFFFFFFFF):
        status = "done"
    elif se(pc) in build.term:
        status = "terminal:" + build.term[se(pc)]
    else:
        status = "stopped@%#x" % pc
    kind = FUNCS[sc.name][3]
    ret = None
    if status == "done" and kind:
        v = v0 & 0xFFFFFFFF
        ret = {"byte": v & 0xFF, "node": bool(v), "str": None, "val": v}[kind]
    terminal_args = None
    if status.startswith("terminal"):
        a = o["a"]
        n = {"assert_fail": 3, "panic": 1, "power_off": 1}.get(build.term[se(pc)], 0)     # the arguments the callee takes
        terminal_args = (tuple(mask(a[:n])), tuple(o["as"][:n]))
    if kind == "str" and status == "done":
        ret = o.get("rs")
    return {
        "status": status, "ret": ret, "args": terminal_args,
        "mem": [mask(w) for w in o["w"]], "tree": [mask(t) if isinstance(t, list) else t for t in o["tree"]],
        "statics": {n: (bool(v) if n in ("first_start", "isa_ready") else v) for n, v in o["s"].items()
                    if n != "memory_size" or sc.name == "code_023890"},
    }


def split_requests(trace, count):
    """Per scenario, the requests between its marker and the next one."""
    marks = [None] * count
    lo, hi = PAD & 0xFFFFFFFF, (PAD & 0xFFFFFFFF) + 4 * (count + 1)
    segs, cur, ended = {}, None, None
    with open(trace, encoding="utf-8") as f:
        f.readline()
        for line in f:
            if cur is None and '"k":"sync"' not in line:
                continue
            if '"k":"end"' in line:
                ended = line.strip()
                break
            if '"k":"sync"' in line:
                r = json.loads(line)
                pc = pt.num(r["pc"]) & 0xFFFFFFFF
                if lo <= pc < hi:
                    cur = segs.setdefault((pc - lo) // 4, [])
                    continue
            if cur is not None:
                try:
                    cur.append(json.loads(line))
                except json.JSONDecodeError:
                    break
    return {i: fold(list(pt.requests(iter(s)))) for i, s in segs.items() if i < count}, ended


def fold(reqs):
    """Polls and loops that run a number of times that depends on timing are one request, as in promtrace."""
    reqs = list(pt.fold_polls(reqs))
    keys = pt.fold_repeats([r.key for r in reqs], 4)
    return [(k, next((r.text for r in reqs if r.key == k), "")) for k in keys]


def sh(argv, **kw):
    return subprocess.run(argv, capture_output=True, text=True, **kw)


def runs_root():
    """Where Launcher keeps its runs; `run prom` prints only the run's name."""
    root = os.environ.get("LAUNCHER_RUNS")
    if not root:
        sys.exit("ip32_alt_copy_qemu: ORIGAMI_RUNS is not set: name the directory Launcher keeps its runs in")
    return pathlib.Path(root)


def boot_and_run(a, build, image, scenarios, alt_blob, tag, emu_id):
    work = a.work / tag
    shutil.rmtree(work, ignore_errors=True)
    (work / "assets-root" / "assets" / "firmware").mkdir(parents=True)
    shutil.copyfile(image, work / "assets-root" / "assets" / "firmware" / "image.bin")
    spec = work / "spec.txt"
    spec.write_text("dev\ndev limit %d\n" % SPEC_LIMIT)
    origami = str(a.origami / "tools" / "origami")
    cmd = [origami, "run", "prom", "--machine", "o2", "--src", str(a.qemu), "--no-build", "--assets-root",
           str(work / "assets-root"), "--firmware", "assets/firmware/image.bin", "--emu-id", str(emu_id), "--icount", "3",
           "--rtc", "vm,base=2026-01-01T00:00:00", "--pc-trace", str(spec), "--background",
           "--set", "password-clear-input=0", "--set", "rom-at29c040a-protection=disabled",
           "--set", "rom-at29c040a-lower-lock=unlocked", "--set", "rom-at29c040a-upper-lock=unlocked"]
    p = sh(cmd)
    m = re.search(r"^(prom-\d+T\d+-[0-9a-f]+)$", p.stdout, re.M)
    if p.returncode or not m:
        raise SystemExit("run failed: " + p.stdout[-300:] + p.stderr[-300:])
    run = m.group(1)
    run_dir = runs_root() / run
    print("%s: run %s" % (tag, run), flush=True)
    console = run_dir / "console" / "mace-a.log"
    deadline = time.time() + 900
    while time.time() < deadline:
        try:
            if b"Option? " in console.read_bytes():
                break
        except OSError:
            pass
        time.sleep(0.2)
    else:
        sh([origami, "qmp", run, "quit"])
        raise SystemExit("%s: no `Option? ` within 15 minutes" % tag)
    if alt_blob is not None:
        (run_dir / "alt.bin").write_bytes(alt_blob)
    obs = {}
    pending = list(scenarios)
    while pending:
        batch, pending = pending[:a.batch], pending[a.batch:]
        script = run_dir / "batch.gdb"
        script.write_text(gdb_script(build, batch, run_dir, alt_blob, len(scenarios)))
        for _ in range(3):      # an attach can fail before any scenario starts (the container did not come up)
            g = sh([origami, "gdb", run, "--batch", "--timeout", str(30 + 4 * len(batch)), "--file", str(script)])
            got = parse_gdb(g.stdout)
            if got:
                break
            time.sleep(5)
        print("%s: batch of %d, %d finished, %s" % (tag, len(batch), sum(1 for o in got.values() if o["done"]),
                                                  time.strftime("%H:%M:%S")), flush=True)
        for i, sc in enumerate(batch):
            o = got.get(sc.idx)
            if o and o["done"]:
                obs[sc.idx] = observe(build, sc, o)
                continue
            # a hang: the next attach stops the guest where it is; the scenarios after it run again
            obs[sc.idx] = {"status": "no result (the guest did not return to the host)"}
            pending = batch[i + 1:] + pending
            break
    sh([origami, "qmp", run, "quit"])
    for _ in range(120):
        if "\trunning\t" not in sh([origami, "status", run]).stdout:
            break
        time.sleep(1)
    trace = run_dir / "pc-trace.txt.dev.jsonl"
    reqs, ended = split_requests(trace, len(scenarios)) if trace.exists() else ({}, None)
    print("%s: trace ended with %s; markers %d of %d" % (tag, ended, len(reqs), len(scenarios)), flush=True)
    if ended is None or '"limit"' in ended:
        raise SystemExit("%s: the trace hit its record limit or has no end record; raise SPEC_LIMIT" % tag)
    size = trace.stat().st_size if trace.exists() else 0
    try:
        trace.unlink()
    except OSError:
        pass
    return obs, reqs, run, size


def pack_images(a):
    pack = REPO / "tools" / "pack" / "pack.py"
    fx = a.work / "fixture-flash.bin"
    d = a.fixture_bin.read_bytes()
    seg = a.work / "firmware-fixture-first-chunk.bin"
    seg.write_bytes(d[:struct.unpack(">I", d[12:16])[0]])
    p = sh([sys.executable, str(pack), str(a.unpack / "ip32prom.image.prom.json"), str(fx), "--replace", "firmware=" + str(seg),
            "--env", "console=d", "--env", "AutoLoad=No"])
    if p.returncode:
        raise SystemExit("pack failed: " + p.stderr[-300:])
    stock = a.work / "stock-flash.bin"
    p = sh([sys.executable, str(pack), str(a.unpack / "ip32prom.image.prom.json"), str(stock), "--env", "console=d",
            "--env", "AutoLoad=No"])
    if p.returncode:
        raise SystemExit("pack failed: " + p.stderr[-300:])
    return stock, fx


def same_reqs(x, y):
    return [k for k, _ in x] == [k for k, _ in y]


def compare(scenarios, so, sr, fo, fr):
    bad = collections.OrderedDict()
    ran = collections.Counter()
    reqn = compare.requests = collections.Counter()
    for sc in scenarios:
        a, b = so.get(sc.idx), fo.get(sc.idx)
        why = []
        if not a or "ret" not in a:
            why.append("stock did not run: %s" % (a or {}).get("status"))
        if not b or "ret" not in b:
            why.append("fixture did not run: %s" % (b or {}).get("status"))
        if not why:
            ran[sc.name] += 1
            for k in ("status", "ret", "args", "mem", "tree", "statics"):
                if a[k] != b[k]:
                    why.append("%s: stock %r fixture %r" % (k, a[k], b[k]))
            x, y = sr.get(sc.idx, []), fr.get(sc.idx, [])
            if not same_reqs(x, y):
                k = next((i for i in range(min(len(x), len(y))) if x[i][0] != y[i][0]), min(len(x), len(y)))
                why.append("requests differ at %d of %d/%d: stock %s fixture %s" % (
                    k, len(x), len(y), x[k][1] if k < len(x) else "-", y[k][1] if k < len(y) else "-"))
            reqn[sc.name] += len(x)
        if why:
            bad[sc.label] = why
    return bad, ran


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--origami", type=pathlib.Path, required=True, help="an Launcher checkout (tools/launcher)")
    ap.add_argument("--qemu", type=pathlib.Path, required=True, help="a built QEMU tree")
    ap.add_argument("--work", type=pathlib.Path, required=True, help="scratch directory")
    ap.add_argument("--unpack", type=pathlib.Path, required=True, help="promkit's unpack of the 4.18 image")
    ap.add_argument("--fixture-elf", type=pathlib.Path, required=True, help="firmware.elf of a --features fixture build")
    ap.add_argument("--fixture-bin", type=pathlib.Path, required=True, help="its firmware.bin")
    ap.add_argument("--seeds", type=int, default=12)
    ap.add_argument("--only", action="append", default=[])
    ap.add_argument("--emu-base", type=int, default=42, help="emulator IDs for the two runs, so two harnesses can run at once")
    ap.add_argument("--batch", type=int, default=50)
    ap.add_argument("--flip", help="OFFSET: flip the low bit of that byte of the fixture's routines (a deliberate fault)")
    a = ap.parse_args()
    runs_root()
    a.work.mkdir(parents=True, exist_ok=True)
    elf_path = a.fixture_elf
    if a.flip:
        elf_path = a.work / "fixture-flipped.elf"
        d = bytearray(a.fixture_elf.read_bytes())
        base = next(off for t, off, va, pa, fsz, msz, fl, al in Elf(a.fixture_elf).segs if t == 1 and va == ALT_TEXT)
        d[base + int(a.flip, 0)] ^= 1
        elf_path.write_bytes(d)
    elf = Elf(elf_path)
    scenarios = make_scenarios(a.seeds, a.only)
    stock_img, fx_img = pack_images(a)
    sb, fb = Build("stock"), Build("fixture", elf)
    print("%d scenarios over %d routines" % (len(scenarios), len({s.name for s in scenarios})), flush=True)
    so, sr, srun, ssize = boot_and_run(a, sb, stock_img, scenarios, None, "stock", a.emu_base)
    fo, fr, frun, fsize = boot_and_run(a, fb, fx_img, scenarios, elf.alt_blob(), "fixture", a.emu_base + 1)
    bad, ran = compare(scenarios, so, sr, fo, fr)
    for tag, o, r in (("stock", so, sr), ("fixture", fo, fr)):
        (a.work / ("result-%s.json" % tag)).write_text(json.dumps(
            {sc.label: {"obs": o.get(sc.idx), "requests": [t for _, t in r.get(sc.idx, [])][:400]} for sc in scenarios},
            indent=1, default=str))
    print("stock run %s, fixture run %s; stock image %s, fixture flash image %s" % (
        srun, frun, pt_hash(stock_img), pt_hash(fx_img)))
    per = collections.Counter(s.name for s in scenarios)
    for name in FUNCS:
        if name in EXCLUDED:
            print("%-14s not run on QEMU: %s" % (name, EXCLUDED[name]))
        elif name in ENDS_MACHINE:
            print("%-14s not run on QEMU: ends the machine at its first request (see the notebook)" % name)
        elif name in per:
            nb = sum(1 for l in bad if l.startswith(name + "#"))
            print("%-14s %2d scenarios, %2d ran on both, %d differ, %d requests compared" % (
                name, per[name], ran[name], nb, compare.requests[name]))
    for label, why in list(bad.items())[:40]:
        print("DIFF %s" % label)
        for w in why[:4]:
            print("   " + w[:300])
    total = len(scenarios)
    print("scenarios %d, compared %d, differing or not run %d" % (total, sum(ran.values()), len(bad)))
    return 1 if bad else 0


def pt_hash(path):
    import hashlib
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()[:12]


if __name__ == "__main__":
    sys.exit(main())
