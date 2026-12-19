"""Run: python3 -m unittest test_cache_self_test_tables (from this directory).

The cache self-tests read SGI's pattern tables (flash 0x74b30 and 0x74b90) with `lw`. The little-endian image keeps SGI's data
as it is, big-endian, so a plain `lw` returns each word byte-reversed and the tag the test writes is not the one SGI means. The test
runs the straight-line instructions from each test's loads to the CP0 writes and checks the values written are the table's big-endian
words, for both builds."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src" / "cache.rs"
M64 = (1 << 64) - 1
CFG = re.compile(r'#\[cfg\((not\()?target_endian = "(little|big)"\)?\)\]')
TABLES = {"icache_self_test": 0x74B30, "dcache_self_test": 0x74B90}
# Entry 0 of the instruction-cache table as it stands in the image: the words the test must write (tag, tag, data).
ICACHE_ENTRY0 = bytes.fromhex("0000000f ffffff4d 00000001 00000000 0000000f ffffffff")


def sext32(v):
    v &= 0xFFFFFFFF
    return (v - (1 << 32) if v >> 31 else v) & M64


def macro_text(name, order):
    """The string a `macro_rules! name` body concatenates for `order`; `$r` is returned as the marker {r}."""
    text = SRC.read_text()
    for m in re.finditer(r'#\[cfg\(target_endian = "(little|big)"\)\]\s*macro_rules! %s \{(.*?)\n\}' % name, text, re.S):
        if m.group(1) == order:
            body = m.group(2)
            parts = re.findall(r'"((?:[^"\\]|\\.)*)"|(\$r)', body.split("=>", 1)[1])
            return "".join("{r}" if r else s.encode().decode("unicode_escape") for s, r in parts)
    raise AssertionError("no macro %s for %s" % (name, order))


def expand(call, order):
    name, _, args = call.partition("!(")
    a = re.findall(r'"([^"]*)"', args)
    if name == "mapped":
        r, hi, lo = a
        return ("lui {r},0xc000\n daddiu {r},{r},0\n dsll {r},{r},16\n daddiu {r},{r},{hi}\n dsll {r},{r},16\n"
                " daddiu {r},{r},{lo}").format(r=r, hi=hi, lo=lo)
    if name == "cache_index_base":
        return "addiu $14,$zero,21\n dsll32 $14,$14,27"
    return macro_text(name, order).replace("{r}", a[0]) if a else macro_text(name, order)


def asm_lines(name, order):
    """The instructions of naked function `name` for `order`, macros expanded, one per line, labels kept."""
    text = SRC.read_text()
    start = text.index('pub unsafe extern "C" fn %s()' % name)
    body = text[text.index("naked_asm!(", start):]
    body = body[:body.index("\n    );\n}")]
    out = []
    for line in body.splitlines()[1:]:
        line = line.strip()
        if CFG.fullmatch(line):
            continue
        lit = re.match(r'"((?:[^"\\]|\\.)*)",', line)
        call = re.match(r"(\w+!\(.*\)),", line)
        if lit:
            chunks = [lit.group(1).replace("\\n", "\n")]
        elif call:
            chunks = [expand(call.group(1), order)]
        else:
            continue
        for chunk in chunks:
            for ins in chunk.splitlines():
                ins = ins.strip()
                label = re.match(r"(\d+):\s*(.*)", ins)
                if label:
                    out.append(label.group(1) + ":")
                    ins = label.group(2)
                if ins and not ins.startswith("//"):
                    out.append(re.sub(r"\s*//.*", "", ins))
    return out


def run(lines, label, mem, order):
    """Executes from `label` (None: the start) up to a phase's last CP0 write, returns the CP0 writes in order (register, value).
    Branches are taken only to skip: the table's end test falls through."""
    r = {"$zero": 0, "$0": 0}
    get = lambda s: r.get(s, 0)
    i = lines.index(label + ":") + 1 if label else 0
    writes = []
    last = ("mtc0 $15,$28", "mtc0 $11,$26", "dmtc0 $15,$26")  # each phase's final CP0 write
    for text in lines[i:]:
        if re.fullmatch(r"\d+:", text) or text in ("nop",) or text.startswith(".set"):
            continue
        op, _, args = text.partition(" ")
        a = [x.strip() for x in args.split(",")]
        if op == "jal":
            r["$2"] = 0x10000  # the cache size routines: 64 KiB, so 512 sets of the instruction cache
        elif op in ("slt",):
            r[a[0]] = 1 if get(a[1]) < get(a[2]) else 0
        elif op == "beqz":
            assert get(a[0]) != 0, "the table is empty: %s" % text
        elif op == "lw":
            off, _, base = a[1].partition("(")
            at = get(base.rstrip(")")) + int(off) - 0xC000_0000_1FC0_0000
            r[a[0]] = sext32(int.from_bytes(mem[at:at + 4], order))
        elif op in ("mtc0", "dmtc0"):
            writes.append((a[1], get(a[0])))
            if text in last:
                return writes
        elif op == "or":
            r[a[0]] = get(a[1]) | get(a[2])
        elif op == "srl":
            r[a[0]] = sext32((get(a[1]) & 0xFFFFFFFF) >> int(a[2]))
        elif op == "sll":
            r[a[0]] = sext32(get(a[1]) << int(a[2]))
        elif op == "andi":
            r[a[0]] = get(a[1]) & int(a[2], 0)
        elif op == "lui":
            r[a[0]] = sext32(int(a[1], 0) << 16)
        elif op == "addiu":
            r[a[0]] = sext32(get(a[1]) + int(a[2], 0))
        elif op == "daddiu":
            r[a[0]] = (get(a[1]) + int(a[2], 0)) & M64
        elif op == "dsll":
            r[a[0]] = (get(a[1]) << int(a[2])) & M64
        elif op == "dsll32":
            r[a[0]] = (get(a[1]) << (int(a[2]) + 32)) & M64
        else:
            raise AssertionError("the test does not model %r" % text)
    raise AssertionError("no CP0 write after the loads")


def flash(table_at, entry0):
    """A flash of SGI's big-endian bytes: `entry0` at the table, filler words after it up to the table's end."""
    mem = bytearray(0x80000)
    for i in range(0, 0x60, 4):
        mem[table_at + i:table_at + i + 4] = bytes([0x11 * (i // 4 % 14 + 1), 0x22, 0x33, 0x44 + i % 3])
    mem[table_at:table_at + len(entry0)] = entry0
    return mem


class CacheSelfTestTables(unittest.TestCase):
    def check(self, fn, start_label, want_regs, entry0, order):
        at = TABLES[fn]
        mem = flash(at, entry0)
        w = run(asm_lines(fn, order), start_label, mem, order)
        for (reg, got), want in zip(w, want_regs):
            self.assertEqual(got, sext32(want), "%s %s %s: %s wrote %#x" % (fn, order, start_label, reg, got))

    def test_icache_tag_words_are_sgis(self):
        for order in ("little", "big"):
            self.check("icache_self_test", None, (0xF, 0xFFFFFF4D), ICACHE_ENTRY0, order)

    def test_icache_data_words_are_sgis(self):
        for order in ("little", "big"):
            self.check("icache_self_test", "5", (0xF, 0xFFFFFFFF, 0x1), ICACHE_ENTRY0, order)

    def test_dcache_tag_words_are_sgis(self):
        e = bytes.fromhex("01020304 a5b6c7d8 0badf00d 12345678 80000001 cafebabe")
        for order in ("little", "big"):
            self.check("dcache_self_test", None, (0x01020304, 0xA5B6C7D8), e, order)

    def test_dcache_data_words_are_sgis(self):
        e = bytes.fromhex("01020304 a5b6c7d8 0badf00d 12345678 80000001 cafebabe")
        for order in ("little", "big"):
            self.check("dcache_self_test", "5", (0xCAFEBABE, 0x0BADF00D), e, order)


if __name__ == "__main__":
    unittest.main()
