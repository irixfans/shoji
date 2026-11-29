#!/usr/bin/env python3
"""How much of the base I/O monitors is cold, what the elite bytecode makes of it, and what that saves in flash.

    survey.py --ip27 MONITOR.elf --ip35 MONITOR.elf [--vm-be SIZE.elf --vm-le SIZE.elf] [--o2-be FW.elf --o2-le FW.elf]

MONITOR.elf is `tools/pack/baseio.py extract` of the IP27 payload and the IP35 monitor's ELF; SIZE.elf is what `vm/build.sh`
links; FW.elf the O2 firmware builds of ip32/toolchain/build.sh. A function is cold when no stock capture ran a block in it
(ip27/baseio/executed.d). The IP35 monitor has no capture, so its cold set is an assumption, run three ways. Bytes are LZMA
bytes (lc 1, lp 2, pb 2) of the whole image: the image as it is, against the image with the cold functions that convert
replaced by stubs and the bytecode and its tables appended.
"""
import argparse
import bisect
import lzma
import random
import struct
import sys
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import bytecode as bc  # noqa: E402
import funcmap  # noqa: E402
import mips  # noqa: E402

ROOT = HERE.parents[2]
IP27_BASE, IP27_CODE_END = 0x11C00000, 0x7F520
IP35_BASE, IP35_CODE_END = 0x13000000, 0xE6778   # where the ELF's first doubleword pointer table starts
STUB = b"\x3c\x0c\x00\x00\x08\x00\x00\x00\x35\x8c\x00\x00"   # lui t0,hi; j elite_enter; ori t0,t0,lo
MIN_NATIVE = 24                                  # a function this short stays native: a stub is half of it


def read_list(path):
    return [tuple(int(x, 16) for x in line.split()[:2]) for line in Path(path).read_text().splitlines() if line and line[0] != "#"]


def words_of(data, a, n, order=">"):
    return list(struct.unpack("%s%dI" % (order, n // 4), data[a:a + n]))


def raw(words):
    return struct.pack(">%dI" % len(words), *words)


def lzma_size(b, params=((1, 2, 2),)):
    best = None
    for lc, lp, pb in params:
        f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "dict_size": max(1 << 16, len(b)), "lc": lc, "lp": lp, "pb": pb}]
        n = len(lzma.compress(b, format=lzma.FORMAT_RAW, filters=f))
        best = n if best is None else min(best, n)
    return best


def ip27_functions(data):
    """[(address, words)] of every function of the nested monitor (ip27/baseio/functions.txt)."""
    return [(IP27_BASE + a, words_of(data, a, n)) for a, n in read_list(ROOT / "ip27/baseio/functions.txt")]


def hot_indexes(funcs, base, blocks):
    """Indexes of the functions any block of `blocks` ([(offset, length)]) falls in."""
    starts = [a - base for a, _ in funcs]
    return {bisect.bisect_right(starts, off) - 1 for off, _ in blocks}


def cold_ip27(funcs):
    blocks = [b for n in ("b5", "b6") for b in read_list(ROOT / ("ip27/baseio/executed.d/%s.txt" % n))]
    hot = hot_indexes(funcs, IP27_BASE, blocks)
    return [f for k, f in enumerate(funcs) if k not in hot]


def ip35_functions(data, code_end=IP35_CODE_END):
    starts, _ = funcmap.scan(data, code_end, slots=0, base=IP35_BASE, hand=[0x140])
    starts = [s for s in starts if s >= 0x140] + [code_end]
    return [(IP35_BASE + a, words_of(data, a, b - a)) for a, b in zip(starts, starts[1:])]


def cpu_prom_cold(prom, exe):
    """(functions, cold functions, code bytes, cold bytes) of a CPU PROM from its function list and the blocks a run executed."""
    funcs = read_list(ROOT / prom / "functions.txt")
    hot = hot_indexes([(a, None) for a, _ in funcs], 0, read_list(ROOT / prom / exe))
    cold = [f for k, f in enumerate(funcs) if k not in hot]
    return len(funcs), len(cold), sum(n for _, n in funcs), sum(n for _, n in cold)


def stub_set(funcs, converted, image, base, code_end):
    """Indexes of converted functions that something other than converted code calls by address: a jal or j in native code,
    a pointer in the image's data, or a lui and addiu that build the address (in any code, since a converted function that
    builds an address calls it through the interpreter's native-call path)."""
    at = {a: k for k, (a, _) in enumerate(funcs)}
    conv = set(converted)
    need = set()
    for k, (addr, words) in enumerate(funcs):
        luis = {}
        for i, w in enumerate(words):
            ins = mips.decode(w)
            if ins is None:
                continue
            if ins.mn in ("jal", "j") and k not in conv:
                t = at.get((addr & 0xF0000000) | ins.imm << 2)
                if t in conv:
                    need.add(t)
            if ins.mn == "lui":
                luis[ins.rt] = (i, ins.imm)
            elif ins.mn in ("addiu", "daddiu", "ori") and ins.rs == ins.rt and ins.rt in luis and i - luis[ins.rt][0] < 8:
                v = (luis[ins.rt][1] << 16) + (ins.imm if ins.mn == "ori" else ins.imm) & 0xFFFFFFFF
                if at.get(v) in conv:
                    need.add(at[v])
    for off in range(code_end & ~3, len(image) - 3, 4):
        t = at.get(struct.unpack(">I", image[off:off + 4])[0])
        if t in conv:
            need.add(t)
    return need


def convert(funcs, mode="bits"):
    pick = [k for k, (_, w) in enumerate(funcs) if len(w) * 4 >= MIN_NATIVE]
    img, skipped, idx = bc.encode_functions([funcs[k] for k in pick], mode)
    return img, [pick[i] for i in idx], skipped


def variants(image, base, funcs, conv, img, stubbed):
    """(cold converted bodies zeroed, the same with stubs and bytecode appended) of `image`."""
    zero, new = bytearray(image), bytearray(image)
    for k in conv:
        addr, words = funcs[k]
        off, n = addr - base, len(words) * 4
        zero[off:off + n] = bytes(n)
        new[off:off + n] = (STUB + bytes(n - len(STUB))) if k in stubbed else bytes(n)
    calls = b"".join(struct.pack(">I", x) for x in bc.call_table(img, base))
    return bytes(zero), bytes(new) + img.blob + bc.shape_bytes(img.table) + calls


def image_delta(name, image, base, code_end, funcs, cold):
    """Measure one cold set on one image: the bytes of the native cold code and of its bytecode, in LZMA bytes of the image."""
    img, conv, skipped = convert(cold)
    index = {f[0]: k for k, f in enumerate(funcs)}
    convk = [index[cold[k][0]] for k in conv]
    stubbed = stub_set(funcs, convk, image, base, code_end)
    zero, new = variants(image, base, funcs, convk, img, stubbed)
    whole, none, with_bc = lzma_size(image), lzma_size(zero), lzma_size(new)
    nat = b"".join(raw(funcs[k][1]) for k in convk)
    row = dict(name=name, cold_funcs=len(cold), cold_bytes=sum(len(w) * 4 for _, w in cold), converted=len(conv),
               skipped=dict(Counter(why for _, why in skipped)), native_raw=len(nat), blob_raw=len(img.blob), shapes=len(img.table),
               calls=len(img.calls), stubs=len(stubbed), image_lzma=whole, C=whole - none, B=with_bc - none,
               native_alone=lzma_size(nat), blob_alone=lzma_size(img.blob))
    return row


def net(row, interp_be, interp_le, r):
    """(one order, both orders at little-endian cost ratio r) bytes saved."""
    one = row["C"] - row["B"] - interp_be
    both = row["C"] * (1 + r) - row["B"] - interp_be - interp_le
    return one, both


def section_bytes(path):
    """The .text and .rodata bytes of an ELF64 file."""
    d = Path(path).read_bytes()
    end = "<" if d[5] == 1 else ">"
    shoff, = struct.unpack(end + "Q", d[0x28:0x30])
    shentsize, shnum, shstr = struct.unpack(end + "HHH", d[0x3A:0x40])
    secs = [struct.unpack(end + "IIQQQQIIQQ", d[shoff + i * shentsize:shoff + (i + 1) * shentsize]) for i in range(shnum)]
    names = secs[shstr][4]
    out = b""
    for s in secs:
        if d[names + s[0]:d.index(b"\0", names + s[0])] in (b".text", b".rodata"):
            out += d[s[4]:s[4] + s[5]]
    return out


def elf32_functions(path):
    """[(address, words)] of every function symbol of an ELF32 firmware build, words in the file's byte order."""
    d = Path(path).read_bytes()
    end = "<" if d[5] == 1 else ">"
    shoff, = struct.unpack(end + "I", d[0x20:0x24])
    shentsize, shnum = struct.unpack(end + "HH", d[0x2E:0x32])
    secs = [struct.unpack(end + "IIIIIIIIII", d[shoff + i * shentsize:shoff + (i + 1) * shentsize]) for i in range(shnum)]
    sym = next(s for s in secs if s[1] == 2)
    out = {}
    for i in range(sym[5] // 16):
        _, value, size, info, _, shndx = struct.unpack(end + "IIIBBH", d[sym[4] + i * 16:sym[4] + i * 16 + 16])
        if info & 15 == 2 and size >= 8 and 0 < shndx < len(secs) and secs[shndx][2] & 4:
            sec = secs[shndx]
            a = sec[4] + value - sec[3]
            out[value] = list(struct.unpack("%s%dI" % (end, size // 4), d[a:a + size // 4 * 4]))
    return sorted(out.items())


def match_cold(f35, f27, cold27, threshold=0.6):
    """IP35 functions whose best IP27 match (shared four-grams of mnemonics, sizes within 1.7x) is a cold function, and those
    whose best match is a hot one."""
    def grams(words):
        o = []
        for w in words:
            op = w >> 26
            o.append(op if op > 1 else op << 8 | (w & 63 if op == 0 else w >> 16 & 31))
        return {tuple(o[i:i + 4]) for i in range(max(1, len(o) - 3))}
    cold_addrs = {a for a, _ in cold27}
    g27 = [(a, grams(w), len(w)) for a, w in f27]
    inv = defaultdict(list)
    for k, (_, g, _) in enumerate(g27):
        for x in g:
            inv[x].append(k)
    cold, hot = [], []
    for f in f35:
        g, n = grams(f[1]), len(f[1])
        cnt = Counter(k for x in g for k in inv.get(x, ()) if len(inv[x]) < 40)
        best = max(((c / (len(g) + len(g27[k][1]) - c), k) for k, c in cnt.most_common(6) if 0.6 <= n / g27[k][2] <= 1.7), default=(0, None))
        if best[0] >= threshold:
            (cold if g27[best[1]][0] in cold_addrs else hot).append(f)
    return cold, hot


def pick_bytes(funcs, target, seed):
    """A random set of functions that adds up to about `target` bytes."""
    r = random.Random(seed)
    order = list(range(len(funcs)))
    r.shuffle(order)
    out, n = [], 0
    for k in order:
        if n >= target:
            break
        out.append(funcs[k])
        n += len(funcs[k][1]) * 4
    return sorted(out)


def fmt(row):
    return ("  %-34s cold %5d fn %7d B | converted %4d (%7d B native raw, bytecode %7d = %.3f) | stubs %4d, shapes %3d, calls %4d\n"
            "  %-34s LZMA: native cold %6d, bytecode+stubs+tables %6d, bytecode alone %6d vs native alone %6d (%.3f)\n"
            "  %-34s not converted: %s") % (
        row["name"], row["cold_funcs"], row["cold_bytes"], row["converted"], row["native_raw"], row["blob_raw"],
        row["blob_raw"] / row["native_raw"], row["stubs"], row["shapes"], row["calls"], "", row["C"], row["B"], row["blob_alone"],
        row["native_alone"], row["blob_alone"] / row["native_alone"], "", row["skipped"])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ip27", required=True)
    ap.add_argument("--ip35", required=True)
    ap.add_argument("--vm-be")
    ap.add_argument("--vm-le")
    ap.add_argument("--o2-be")
    ap.add_argument("--o2-le")
    a = ap.parse_args()

    be = section_bytes(a.vm_be) if a.vm_be else b""
    le = section_bytes(a.vm_le) if a.vm_le else b""
    ibe = lzma_size(be) if be else 0
    ile = lzma_size(be + le) - ibe if be and le else 0
    print("interpreter: BE %d bytes (LZMA %d), LE %d bytes, LE after BE in one stream %d" % (len(be), ibe, len(le), ile))

    for name, prom, exe in (("IP27 CPU PROM", "ip27/prom", "executed.d/s6.txt"), ("IP35 CPU PROM", "ip35/prom", "executed.d/s3.txt")):
        n, c, code, cold = cpu_prom_cold(prom, exe)
        print("%s: %d functions %d B; cold %d functions %d B (%.1f%%), by the stock run to its last console line" % (name, n, code, c, cold, 100 * cold / code))

    d27 = Path(a.ip27).read_bytes()
    f27 = ip27_functions(d27)
    c27 = cold_ip27(f27)
    code27 = sum(len(w) * 4 for _, w in f27)
    cold27 = sum(len(w) * 4 for _, w in c27)
    print("IP27 monitor: %d functions %d B of code; cold %d functions %d B (%.1f%%)" % (len(f27), code27, len(c27), cold27, 100 * cold27 / code27))
    r27 = image_delta("IP27 cold (exact)", d27, IP27_BASE, IP27_CODE_END, f27, c27)
    print(fmt(r27))

    d35 = Path(a.ip35).read_bytes()
    f35 = ip35_functions(d35)
    code35 = sum(len(w) * 4 for _, w in f35)
    mc, mh = match_cold(f35, f27, c27)
    print("IP35 monitor: %d functions %d B of code; matched to IP27 cold %d fn %d B, to IP27 hot %d fn %d B" % (
        len(f35), code35, len(mc), sum(len(w) * 4 for _, w in mc), len(mh), sum(len(w) * 4 for _, w in mh)))
    rows35 = [image_delta("IP35 cold = matched to IP27 cold", d35, IP35_BASE, IP35_CODE_END, f35, mc)]
    for label, frac in (("IP35 cold = %.0f%% of code (IP27's)" % (100 * cold27 / code27), cold27 / code27), ("IP35 cold = 63% of code", 0.63)):
        rows35.append(image_delta(label, d35, IP35_BASE, IP35_CODE_END, f35, pick_bytes(f35, int(frac * code35), 1)))
    for r in rows35:
        print(fmt(r))

    print("net bytes saved (LZMA), per half-image and for a dual-order image at little-endian cost ratio r of the native pair:")
    for r in [r27] + rows35:
        print("  %-36s one order %7d | both: r=1.00 %7d, r=0.79 %7d, r=0.59 %7d" % ((r["name"], net(r, ibe, ile, 1)[0]) + tuple(net(r, ibe, ile, x)[1] for x in (1.0, .79, .59))))

    if a.o2_be and a.o2_le:
        print("O2 firmware (Rust, whole code, both orders):")
        bec, lec = elf32_functions(a.o2_be), elf32_functions(a.o2_le)
        rows = []
        for tag, funcs in (("BE", bec), ("LE", lec)):
            img, skipped, idx = bc.encode_functions(funcs)
            nat = b"".join(raw(funcs[k][1]) for k in idx)       # instruction words, so a little-endian build's are word-swapped
            rows.append((img, nat, skipped, len(funcs), idx))
            print("  %s: %d functions, %d converted (%d B native, bytecode %d = %.3f), skipped %s; LZMA native %d, bytecode %d (%.3f)" % (
                tag, len(funcs), len(idx), len(nat), len(img.blob), len(img.blob) / len(nat), dict(Counter(w for _, w in skipped)),
                lzma_size(nat), lzma_size(img.blob), lzma_size(img.blob) / lzma_size(nat)))
        (ib, nb, *_), (il, nl, *_) = rows
        print("  little-endian after big-endian in one stream: native %d of %d alone (%.2f), bytecode %d of %d alone (%.2f)" % (
            lzma_size(nb + nl) - lzma_size(nb), lzma_size(nl), (lzma_size(nb + nl) - lzma_size(nb)) / lzma_size(nl),
            lzma_size(ib.blob + il.blob) - lzma_size(ib.blob), lzma_size(il.blob), (lzma_size(ib.blob + il.blob) - lzma_size(ib.blob)) / lzma_size(il.blob)))


if __name__ == "__main__":
    main()
