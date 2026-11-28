#!/usr/bin/env python3
"""List the functions a stock run executes only before the PROM copies itself to RAM.

    precopy.py FUNCTIONS.txt UPTO TRACE... > pre_copy.txt

UPTO is the console text the captures end at; it goes in the header. TRACE is a stock capture made with
`--tb` (RAM stores are not needed) that runs past the copy. After the copy the PROM runs the same virtual
addresses from RAM, so a block that starts there has a RAM physical address (0x1a00000 and up) where the
flash block had 0x1fc00000 and up. A function with a block of each kind can run after the copy; one with
only flash blocks is pre-copy only for as long as the capture goes. Several traces are merged. What it
lists is what `ovf_layout.py` may put in flash that the copy leaves out.
"""
import bisect
import json
import sys

COPY_PA = (0x1A00000, 0x1C00000)        # where the PROM's copy of itself lands
FLASH_PA = (0x1FC00000, 0x20000000)


def main(argv):
    starts, names = [], {}
    for line in open(argv[1]):
        if line.strip() and not line.startswith("#"):
            off = int(line.split()[0], 16)
            starts.append(off)
            names[off] = line.split()[2]
    starts.sort()
    before, after = set(), set()
    for path in argv[3:]:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if '"k":"tb"' not in line:
                    continue
                rec = json.loads(line)
                va, pa = int(rec["va"], 16), int(rec["pa"], 16) & 0xFFFFFFFF
                if va & 0xFFFFFFFFFFF00000 not in (0xC00000001FC00000, 0xFFFFFFFFBFC00000):
                    continue
                i = bisect.bisect_right(starts, va & 0xFFFFF) - 1
                if i < 0:
                    continue
                if COPY_PA[0] <= pa < COPY_PA[1]:
                    after.add(starts[i])
                elif FLASH_PA[0] <= pa < FLASH_PA[1]:
                    before.add(starts[i])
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
