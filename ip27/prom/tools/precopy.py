#!/usr/bin/env python3
"""List the functions a stock run executes only before the PROM copies itself to RAM.

    precopy.py [--link-map MAP] FUNCTIONS.txt UPTO TRACE... > pre_copy.txt

UPTO is the console text the captures end at; it goes in the header. TRACE is a stock capture made with
`--tb` (RAM stores are not needed) that runs past the copy. After the copy the PROM runs the same virtual
addresses from RAM, so a block that starts there has a RAM physical address (0x1a00000 and up) where the
flash block had 0x1fc00000 and up. A function with a block of each kind can run after the copy; one with
only flash blocks is pre-copy only for as long as the capture goes. Several traces are merged. What it
lists is what `ovf_layout.py` may put in flash that the copy leaves out. For a free-linked image MAP is its
address map (tools/compare/SPEC.md): the trace's pcs are ours, and each is taken back to SGI's function.
"""
import bisect
import importlib.util
import json
import pathlib
import sys

COPY_PA = (0x1A00000, 0x1C00000)        # where the PROM's copy of itself lands
FLASH_PA = (0x1FC00000, 0x20000000)


def link_map(path):
    """The comparer's reading of an address map."""
    src = pathlib.Path(__file__).resolve().parents[3] / "tools" / "compare" / "promtrace.py"
    spec = importlib.util.spec_from_file_location("promtrace", src)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.load_link_map(path)


def classify(starts, traces, link=None):
    """(before, after): the starts of the functions the traces run from flash and from the RAM copy."""
    before, after = set(), set()
    for path in traces:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if '"k":"tb"' not in line:
                    continue
                rec = json.loads(line)
                va, pa = int(rec["va"], 16), int(rec["pa"], 16) & 0xFFFFFFFF
                if va & 0xFFFFFFFFFFF00000 not in (0xC00000001FC00000, 0xFFFFFFFFBFC00000):
                    continue
                off = va & 0xFFFFF
                i = bisect.bisect_right(starts, link.named(off) if link else off) - 1
                if i < 0:
                    continue
                if COPY_PA[0] <= pa < COPY_PA[1]:
                    after.add(starts[i])
                elif FLASH_PA[0] <= pa < FLASH_PA[1]:
                    before.add(starts[i])
    return before, after


def main(argv):
    link = None
    if argv[1] == "--link-map":
        link, argv = link_map(argv[2]), argv[:1] + argv[3:]
    starts, names = [], {}
    for line in open(argv[1]):
        if line.strip() and not line.startswith("#"):
            off = int(line.split()[0], 16)
            starts.append(off)
            names[off] = line.split()[2]
    starts.sort()
    before, after = classify(starts, argv[3:], link)
    only = sorted(before - after)
    print("# functions the stock run executes only before the PROM copies itself to RAM, as far as it was")
    print("# captured (to the console text '%s'); tools/precopy.py writes this and ovf_layout.py reads it" % argv[2])
    for off in only:
        print("0x%05x %s" % (off, names[off]))
    print("precopy: %d functions ran before the copy, %d after, %d only before" %
          (len(before), len(after), len(only)), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
