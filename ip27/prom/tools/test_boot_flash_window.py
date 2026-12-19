"""Run: python3 -m unittest test_boot_flash_window (from this directory).

`map_boot_flash`'s mapped flash page must carry uncached attribute 3 on the little-endian build: QEMU's little-endian flash lane is
only in that window, and attribute 0 (SGI's, kept on the big-endian build) reads raw flash reversed. The test runs the function's
instruction text up to its call of the TLB writer and reads the arguments."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src" / "cpu.rs"
M64 = (1 << 64) - 1
CFG = re.compile(r'#\[cfg\((not\()?target_endian = "(little|big)"\)?\)\]')


def asm_lines(name, order):
    """The template lines of naked function `name` that the build for `order` keeps."""
    text = SRC.read_text()
    start = text.index('pub unsafe extern "C" fn %s()' % name)
    body = text[text.index("naked_asm!(", start):]
    body = body[:body.index("\n    )\n}")]
    keep = True
    out = []
    for line in body.splitlines()[1:]:
        line = line.strip()
        m = CFG.fullmatch(line)
        if m:
            keep = (m.group(2) == order) != bool(m.group(1))
            continue
        lit = re.match(r'"([^"]*)",', line)
        if lit:
            if keep:
                out.append(lit.group(1))
            keep = True
    return out


def sext32(v):
    v &= 0xFFFFFFFF
    return (v - (1 << 32) if v >> 31 else v) & M64


def run_to_call(lines):
    """Registers at the first `jal`, from the straight-line instructions before it (the entry hop to label 2 is skipped)."""
    r = {}
    get = lambda s: r.get(s, 0)
    for text in lines:
        if text.startswith(("dla", "jr", ".set")) or text == "nop" or text.endswith(":"):
            continue
        op, _, args = text.partition(" ")
        a = [x.strip() for x in args.split(",")]
        if op == "jal":
            return r
        elif op == "move":
            r[a[0]] = get(a[1])
        elif op == "li":
            r[a[0]] = int(a[1], 0) & M64
        elif op == "lui":
            r[a[0]] = sext32(int(a[1], 0) << 16)
        elif op == "ori":
            r[a[0]] = get(a[1]) | int(a[2], 0)
        elif op == "or":
            r[a[0]] = get(a[1]) | get(a[2])
        elif op == "daddiu":
            r[a[0]] = (get(a[1]) + int(a[2], 0)) & M64
        elif op == "dsll":
            r[a[0]] = (get(a[1]) << int(a[2], 0)) & M64
        elif op == "dsll32":
            r[a[0]] = (get(a[1]) << (int(a[2], 0) + 32)) & M64
        elif op in ("mtc0", "dmtc0"):
            pass
        else:
            raise AssertionError("the test does not model %r" % text)
    raise AssertionError("no call to the TLB writer")


class BootFlashWindow(unittest.TestCase):
    def entry(self, order):
        r = run_to_call(asm_lines("map_boot_flash", order))
        self.assertEqual((r["$4"], r["$5"], r["$6"]), (62, 1, 0xC000_0000_1FC0_0000))
        return r["$7"], r["$8"]

    def test_both_orders_map_the_two_megabytes_at_the_flash(self):
        for order in ("little", "big"):
            for lo, phys in zip(self.entry(order), (0x1FC0_0000, 0x1FD0_0000)):
                self.assertEqual((lo & ((1 << 62) - 1)) >> 6 << 12, phys, order)
                self.assertEqual(lo & 0x3F, 0x12, order)  # uncached, valid

    def test_little_endian_window_carries_the_memory_attribute(self):
        for lo in self.entry("little"):
            self.assertEqual(lo >> 62, 3)

    def test_big_endian_window_is_sgis_entry(self):
        self.assertEqual(self.entry("big"), (0x7F0012, 0x7F4012))


if __name__ == "__main__":
    unittest.main()
