"""Compare the cache routines of SGI's firmware with the rebuilt ones, request for request, under Unicorn.

    tools/re-run --workspace DIR python3 rec/cpu_families_asm.py stock  > cpu_families_asm_stock.txt
    tools/re-run --workspace DIR python3 rec/cpu_families_asm.py check ELF [FIXTURE_DIR]   # default /work/rec: the two cpu_families_*stock.txt
    tools/re-run --workspace DIR python3 rec/cpu_families_asm.py r10k OLD_ELF NEW_ELF      # the R10000 routines of two builds, request for request

`stock` runs each routine at SGI's address on scripted inputs and prints its requests (CP0 reads and writes, `cache`
operations with their addresses, `sync`, the return value) one line each, a run longer than 60 requests as a count,
a hash and its ends. `check` runs the same scenarios on the rebuilt firmware ELF (a big-endian 32-bit image of the
firmware crate) and compares with the file; it also runs the whole CPU initialiser (`cpu::init`) on every case of
cpu_families_stock.txt, comparing the requests (in order), the final cache variables and the table.

The scenarios cover the routines the host test cannot run: the flush loops, the probes, the one-instruction stubs,
the RM7000's per-way index operations, and the two initialiser helpers (R4000 secondary-cache size probe, RM7000 tag
clear) that cpu_families_stock.txt only summarises.
"""
import hashlib
import sys

sys.path.insert(0, "/work/rec")
from cpu_families_stock import R10K_CASES, R4X_CASES, R46_CASES, R5K_CASES, RM7K_CASES, OTHER_CASES
from cpu_unicorn import (M32, STOCK_ROUTINES, STOCK_TABLE, STOCK_WORDS, Machine, line, load_elf, load_flat, reg)

DISPATCH = 0x810040C0
FIXTURES = "/work/rec"
PRINTF, ASSERT = 0x810442DC, 0x81003F5C

# The routines the scenarios run, by the name of the rebuilt symbol, at SGI's addresses.
ROUTINES = {
    "cache_op_nop": 0x81005E20, "cache_op_index_invalidate_i": 0x81005E28, "cache_op_index_load_tag_i": 0x81005E50,
    "cache_op_index_store_tag_i": 0x81005E78, "cache_op_hit_invalidate_i": 0x81005EA0, "cache_op_fill_i": 0x81005EC8,
    "cache_op_fill_i_second": 0x81005EF0, "cache_op_index_wb_inval_d": 0x81005F18,
    "cache_op_index_load_tag_d": 0x81005F40, "cache_op_index_store_tag_d": 0x81005F68,
    "cache_op_create_dirty_exclusive_d": 0x81005F90, "cache_op_hit_invalidate_d": 0x81005FB8,
    "cache_op_hit_wb_inval_d": 0x81005FE0, "cache_op_hit_wb_inval_d_second": 0x81006008,
    "cache_op_index_wb_inval_s": 0x81006030, "cache_op_index_load_tag_s": 0x81006058,
    "cache_op_index_store_tag_s": 0x81006080, "cache_op_create_dirty_exclusive_s": 0x810060A8,
    "cache_op_hit_invalidate_s": 0x810060D0, "cache_op_hit_wb_inval_s": 0x810060F8,
    "cache_op_hit_wb_inval_s_second": 0x81006120, "cache_op_hit_set_virtual_sd": 0x81006148,
    "r5000_flush_all": 0x810058A0, "r5000_probe": 0x81005950, "r4x00_flush_all": 0x81005A40,
    "r4x00_probe": 0x81005D48, "rm7000_flush_all": 0x81006D78, "rm7000_probe": 0x81006E24,
    "rm7000_icache_index_inv": 0x81006A4C, "rm7000_dcache_index_inv": 0x81006AAC,
}

CACHE_VARS = {"ISize": "ICACHE_SIZE", "DSize": "DCACHE_SIZE", "SSize": "SCACHE_SIZE", "SSizeCopy": "SCACHE_SIZE_COPY",
              "TSize": "TCACHE_SIZE", "ILine": "ICACHE_LINE", "DLine": "DCACHE_LINE", "SLine": "SCACHE_LINE",
              "TLine": "TCACHE_LINE", "IMask": "ICACHE_MASK", "DMask": "DCACHE_MASK", "SMask": "SCACHE_MASK",
              "DHalf": "DCACHE_HALF", "IHalf": "ICACHE_HALF", "SHalf": "SCACHE_HALF", "WayStride": "WAY_STRIDE",
              "Kind": "CACHE_KIND", "Ready": "CPU_READY", "DmaMask": None}
DMA_MASK = 0x81072130


def stock_machine():
    image = load_flat("/work/rec/fw418.flat")
    m = Machine(image, 0x81000000, STOCK_WORDS, STOCK_TABLE, STOCK_ROUTINES, (),
                stubs={PRINTF: ("printf", 2), ASSERT: ("assert", 3)})
    return m, dict(ROUTINES)


def rust_machine(elf, regions=()):
    image, syms = load_elf(elf)
    words = {n: syms[v] for n, v in CACHE_VARS.items() if v}
    words["DmaMask"] = DMA_MASK
    table = syms["CACHE_TABLE"]
    routines = {}
    for name in ROUTINES:
        routines[syms[name]] = name
    for name in ("cache_flush_all", "icache_index_inv", "icache_fill_tags", "icache_fill", "icache_hit_inv_18",
                 "icache_hit_inv_1c", "cache_nothing", "dcache_index_inv", "dcache_set_tags", "dcache_probe",
                 "dcache_op_19", "dcache_op_1d", "scache_index_inv", "scache_set_tags", "dcache_op_17",
                 "dcache_op_1b", "dcache_op_1f", "scache_probe"):
        routines[syms[name]] = name
    init = next(a for n, a in syms.items() if n.endswith("3cpu4init") and n.startswith("_RN"))
    printf = next(a for n, a in syms.items() if n.endswith("10libc_stdio7console14printf_console"))
    panic = next(a for n, a in syms.items() if n.endswith("16panic_libsc_misc5panic"))
    m = Machine(image, 0x81000000, words, table, routines, regions,
                stubs={printf: ("printf", 2), panic: ("panic", 1, True)})
    m.words["Ready"] = syms["CPU_READY"]
    return m, {n: syms[n] for n in ROUTINES}, init, syms


def text(m, e):
    """One request, as the comparison sees it; strings behind stub arguments are read."""
    if e[0] == "CALL":
        if e[1] == "printf":
            return "CALL printf %r %#x" % (m.cstr(e[2]), e[3])
        if e[1] == "panic":
            return "CALL assert " + m.cstr(e[2]).decode()
        return "CALL assert %s" % assert_text(m.cstr(e[2]), m.cstr(e[3]), e[4])
    return line(e)


def assert_text(expr, file, n):
    return "assertion failure (%s) in file %s at line %d\n" % (expr.decode(), file.decode(), n)


def fold(lines):
    if len(lines) <= 60:
        return list(lines)
    h = hashlib.sha1("\n".join(lines).encode()).hexdigest()[:12]
    return ["n=%d sha1=%s" % (len(lines), h)] + lines[:3] + ["..."] + lines[-3:]


# -- the scenarios: (name, routine, a0, geometry, tags to answer index-load-tag with, secondary-cache size) --------
GEOM = {"g32": dict(ISize=0x8000, DSize=0x8000, ILine=0x20, DLine=0x20, SSize=0, SLine=0x20),
        "g16": dict(ISize=0x4000, DSize=0x2000, ILine=0x10, DLine=0x10, SSize=0, SLine=0x20),
        "g32s": dict(ISize=0x8000, DSize=0x4000, ILine=0x20, DLine=0x20, SSize=0x80000, SLine=0x20)}


def derived(g):
    w = dict(g)
    w["IMask"], w["DMask"], w["SMask"] = g["ILine"] - 1, g["DLine"] - 1, g["SLine"] - 1
    w["DHalf"], w["IHalf"] = g["DSize"] >> 1, g["ISize"] >> 1
    w["SHalf"] = g["SSize"] >> 1
    w["WayStride"] = g["DSize"] >> 2
    return w


def scenarios():
    out = []
    for g in GEOM:
        for n in ("r5000_flush_all", "r4x00_flush_all", "rm7000_flush_all"):
            out.append(("%s-%s" % (n, g), n, 0, GEOM[g], [], 0))
    for a0 in (0x80001234, 0xA0005678, 0x80000000):
        for n in ROUTINES:
            if n.startswith("cache_op_") or n.endswith("index_inv"):
                for g in ("g32", "g32s"):
                    out.append(("%s-%x-%s" % (n, a0, g), n, a0, GEOM[g], [], 0))
    # Probes: the tag answers are (TagLo, TagHi); TagLo bits 7:6 are the state, the address field is compared
    # with bits of the probed address, which is a0 = 0x80004000 + something chosen so that some answers match.
    a0 = 0x80004000
    want = (a0 << 3 & M32) >> 15
    for n in ("r5000_probe", "r4x00_probe", "rm7000_probe"):
        for g in ("g32", "g32s"):
            for label, tags in (
                ("none", []), ("state0", [(want << 8, want << 8)] * 4),
                ("hit1", [((want << 8) | 0xC0, want << 8)] * 4), ("hit-second", [(0, 0), ((want << 8) | 0xC0, want << 8)]),
                ("hit-third", [(0, 0), (0, 0), ((want << 8) | 0xC0, want << 8)]),
                ("hit-last", [(0, 0), (0, 0), (0, 0), ((want << 8) | 0xC0, want << 8)]),
                ("wrong-address", [(0xC0 | (want + 1) << 8, (want + 1) << 8)] * 4),
                ("r4x00-second-hit", [(0, 0), ((want << 4) << 6 | 0, 0)] * 2),
                ("r4x00-s-state", [(0, 0), ((1 << 10) | (want << 6), 0)])):
                out.append(("%s-%s-%s" % (n, label, g), n, a0, GEOM[g], tags, 0))
    return out


def run_scenario(m, addrs, sc):
    name, routine, a0, geom, tags, _ = sc
    for k, v in derived(geom).items():
        m.put(k, v)
    m.taglo = list(tags)
    m.cp0 = {}
    m.ev = []
    ret = m.call(addrs[routine], (a0,))
    if not routine.endswith(("_probe", "scache_size", "reset_tags")):
        ret = 0                     # a void routine leaves $v0 as the compiler likes; SGI's leaves the caller's
    return [text(m, e) for e in m.ev if e[0] != "W"] + ["ret %#x" % ret]


def cmd_stock():
    for sc in scenarios():
        m, addrs = stock_machine()
        res = run_scenario(m, addrs, sc)
        print("scenario", sc[0])
        print("\n".join(fold(res)))
        print("end")


def read_fixture(path):
    out, cur = {}, None
    for l in open(path).read().splitlines():
        if l.startswith("scenario "):
            cur = out.setdefault(l.split()[1], [])
        elif l != "end" and cur is not None:
            cur.append(l)
    return out


def normalise_stock_init(lines):
    """The requests in order, without the stores, and the final value of each variable and slot."""
    reqs, final = [], {}
    for l in lines:
        if l.startswith("W "):
            _, k, v = l.split()
            final[k] = v if k[1:].isdigit() else int(v, 16)
        else:
            reqs.append(l)
    return reqs, final


def stock_cases(path):
    cases, cur = [], None
    for l in open(path).read().splitlines():
        if l.startswith("case "):
            cur = (l, [])
            cases.append(cur)
        elif l != "end":
            cur[1].append(l)
    return cases


def cmd_check(elf):
    bad = 0
    fixture = read_fixture(FIXTURES + "/cpu_families_asm_stock.txt")
    for sc in scenarios():
        m, addrs, _, _ = rust_machine(elf)
        got = fold(run_scenario(m, addrs, sc))
        if got != fixture[sc[0]]:
            bad += 1
            print("DIFF", sc[0])
            for a, b in zip(got, fixture[sc[0]]):
                if a != b:
                    print("  rust ", a)
                    print("  stock", b)
                    break
            else:
                print("  length", len(got), len(fixture[sc[0]]))
    # The initialiser: requests in order (helper requests folded as the recording does), and the final state.
    _, syms = load_elf(elf)
    regions = []
    for name in ("r4x00_scache_size", "r4x00_size_probe", "rm7000_reset_tags", "rm7000_reset_uncached"):
        start = syms[name]
        regions.append((start, min(a for a in syms.values() if a > start)))     # to the next symbol
    n = 0
    for header, lines in stock_cases(FIXTURES + "/cpu_families_stock.txt"):
        fields = dict(f.split("=") for f in header.split()[2:])
        prid, config = int(fields["prid"], 0), int(fields["config"], 0)
        m, _, init, _ = rust_machine(elf, regions)
        m.cp0 = {15: prid, 16: config}
        m.sc_size = int(fields.get("sc_size", "0"), 0)
        m.call(init)
        want_reqs, want_final = normalise_stock_init(lines)
        got_lines, inner = [], []
        for e in m.ev + [("END",)]:
            if (e[0] in "RMC" and e[-1] == 1) or (e[0] == "S" and e[1] == 1):
                inner.append(e)
                continue
            if inner:
                texts = [line(x) for x in inner]
                reads = [x[2] for x in inner if x[0] == "R"]
                got_lines.append("~ n=%d sha1=%s last_read=%s" % (
                    len(texts), hashlib.sha1("\n".join(texts).encode()).hexdigest()[:12],
                    "%#x" % reads[-1] if reads else "-"))
                if len(texts) <= 40:
                    got_lines.extend(texts)
                inner = []
            if e[0] == "END" or e[0] == "W":
                continue
            got_lines.append(text(m, e))
        want = [text_norm(w) for w in want_reqs]
        n += 1
        if got_lines != want:
            bad += 1
            print("DIFF init", header)
            for a, b in zip(got_lines, want):
                if a != b:
                    print("  rust ", a)
                    print("  stock", b)
                    break
            else:
                print("  length", len(got_lines), len(want))
        final = {}
        for e in m.ev:
            if e[0] == "W":
                final[e[1]] = e[2]
        for k, v in want_final.items():
            if k == "Ready" and any(l.startswith("CALL assert") for l in lines):
                continue                                  # the assertion does not return in the firmware
            gv = final.get(k, 0)
            if gv != v:
                bad += 1
                print("DIFF final", header.split()[1], k, "rust", gv, "stock", v)
    print("%d routine scenarios and %d init cases compared, %d differences" % (len(fixture), n, bad))
    return bad


R10K = ("cache_flush_all", "icache_index_inv", "icache_fill_tags", "icache_fill", "icache_hit_inv_18", "icache_hit_inv_1c",
        "cache_nothing", "dcache_index_inv", "dcache_set_tags", "dcache_probe", "dcache_op_19", "dcache_op_1d",
        "scache_index_inv", "scache_set_tags", "dcache_op_17", "dcache_op_1b", "dcache_op_1f", "scache_probe")


# SGI's epilogue stores its saved return address instead of loading it, so the routine re-enters itself after
# the call it makes and never returns; the Rust returns. No boot calls it.
NEVER_RETURNS = ("scache_set_tags",)


def r10k_scenarios():
    """(name, routine, a0, geometry, tags, Status) for the R10000 routines: no stock answers exist for them, so two
    builds of the firmware are compared. The probe's tag word is compared with the address bits unshifted, so a0 is
    chosen with a zero low byte in `a0 << 3 >> 15`."""
    out = []
    for g in ("g32", "g32s", "g16"):
        out.append(("cache_flush_all-%s" % g, "cache_flush_all", 0, GEOM[g], [], 0))
    hit = 0x81200000
    want = (hit << 3 & M32) >> 15
    tagsets = {"none": [], "hit0": [(want | 0xC0, 0)], "hit1": [(0, 0), (want | 0xC0, 0)], "state0": [(want, 0)] * 2,
               "state-then-hit": [(want, 0), (want | 0x40, 0)], "other": [(want + 0x100 | 0xC0, 0)] * 2}
    for a0 in (0x80001234, 0xA0005678, 0x80000000, hit):
        for n in R10K:
            if n in ("cache_flush_all", "icache_fill_tags") and a0 != hit:
                continue
            for label, tags in tagsets.items():
                if n not in ("dcache_probe", "scache_probe") and label != "none":
                    continue
                for status in (0, 0x40000):
                    if n != "dcache_op_17" and status:
                        continue
                    out.append(("%s-%x-%s-%x" % (n, a0, label, status), n, a0, GEOM["g32"], tags, status))
    return out


def run_r10k(m, addrs, sc):
    name, routine, a0, geom, tags, status = sc
    for k, v in derived(geom).items():
        m.put(k, v)
    m.taglo = list(tags)
    m.cp0 = {12: status}
    m.ev = []
    m.loads = True
    if routine == "icache_fill_tags":
        m.mu.reg_write(reg(9), 0xFFFFFFFF)          # the routine ANDs the address with the caller's $9
    fault = []
    try:
        ret = m.call(addrs[routine], (a0,))
    except Exception as ex:
        ret, fault = 0, ["fault"]
    ev = [text(m, e) for e in m.ev if e[0] != "W"]
    if routine == "cache_flush_all" and ev and ev[0].startswith("C 0x14 0xa"):
        ev[0] = "C 0x14 <the loops' uncached alias>"          # a code address: the one operand that moves with the build
    return ev + fault + (["ret %#x" % ret] if routine == "scache_probe" else [])    # the others return nothing


def cmd_r10k(old, new):
    bad = n = 0
    for sc in r10k_scenarios():
        got = []
        for elf in (old, new):
            m, _, _, syms = rust_machine(elf)
            got.append(run_r10k(m, {r: syms[r] for r in R10K}, sc))
        n += 1
        if sc[1] in NEVER_RETURNS:          # SGI's loops on its own return address: its first pass must be the whole new run
            if got[0][:len(got[1])] == got[1]:
                continue
        if got[0] != got[1]:
            bad += 1
            print("DIFF", sc[0])
            for a, b in zip(*got):
                if a != b:
                    print("  old", a)
                    print("  new", b)
                    break
            else:
                print("  length", len(got[0]), len(got[1]))
    print("%d R10000 scenarios compared, %d differences" % (n, bad))
    return bad



def text_norm(l):
    """The recorded text of a printf or assert call, with the addresses of the strings replaced by the strings."""
    if l.startswith("CALL printf"):
        return "CALL printf %r %s" % (b"Not supported CPU type. PRid<impl>=0x%x\n", l.split()[3])
    if l.startswith("CALL assert"):
        return "CALL assert " + assert_text(b"IMPOSSIBLE", b"cache_mi.c", int(l.split()[4], 0))
    return l


if __name__ == "__main__":
    if sys.argv[1] == "stock":
        cmd_stock()
    elif sys.argv[1] == "r10k":
        sys.exit(1 if cmd_r10k(sys.argv[2], sys.argv[3]) else 0)
    else:
        FIXTURES = sys.argv[3] if len(sys.argv) > 3 else FIXTURES
        sys.exit(1 if cmd_check(sys.argv[2]) else 0)
