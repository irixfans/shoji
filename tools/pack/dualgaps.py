#!/usr/bin/env python3
"""The longest stretch of the dual image's unpack step with nothing on the console, from a pc-trace capture.

    dualgaps.py TRACE.jsonl [--clock-hz N]

TRACE is a tools/compare/scenario.py capture of the big-endian half on QEMU's o2. The step runs from the first block at stage two
(0x8108044c, the big-endian build) to the firmware's first block (0x81000000). A visible byte is a console write of a dot; the
silence is measured from the step's start to the first dot, between dots, and from the last dot to the step's end, as instruction
counts and as time at the design's clock (195 MHz, one instruction per cycle, an estimate).
"""
import argparse
import json
import sys

UART = '"pa":"0x1f390007"'
STAGE_TWO, FIRMWARE = "0xffffffff8108044c", "0xffffffff81000000"


def window_and_dots(lines):
    start = end = None
    dots = []
    for line in lines:
        if start is None and f'"va":"{STAGE_TWO}"' in line and '"k":"tb"' in line:
            start = json.loads(line)["ic"]
        elif start is not None and end is None:
            if '"k":"tb"' in line and f'"va":"{FIRMWARE}"' in line:
                end = json.loads(line)["ic"]
            elif UART in line and '"d":"w"' in line:
                r = json.loads(line)
                if int(r["v"], 16) == ord("."):
                    dots.append(r["ic"])
    return start, end, dots


def longest(start, end, dots):
    marks = [start, *dots, end]
    return max(b - a for a, b in zip(marks, marks[1:]))


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--clock-hz", type=int, default=195_000_000)
    a = ap.parse_args(argv)
    with open(a.trace) as f:
        start, end, dots = window_and_dots(f)
    if start is None or end is None:
        sys.exit("dualgaps: the trace never reaches the step's start and end")
    gap = longest(start, end, dots)
    print(json.dumps({"step_first_ic": start, "step_last_ic": end, "step_instructions": end - start, "dots": len(dots),
                      "longest_silence_instructions": gap, "longest_silence_ms": round(gap * 1000 / a.clock_hz, 1),
                      "gaps_instructions": [b - a_ for a_, b in zip([start, *dots], [*dots, end])]}))


if __name__ == "__main__":
    main(sys.argv[1:])
