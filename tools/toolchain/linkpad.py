#!/usr/bin/env python3
"""usage: linkpad.py [--max-words N] [--pad FILE] -- LINK32-COMMAND...

Runs a link command in which the argument `@PAD@` stands for an object of leading padding, and links again with more padding
while LINK32 reports error 101, "Cannot adjust code". LINK32 2.42 checks the last word of every 4 KiB page of code (a branch, a
jump or a divide there, a load feeding it) and moves code with no-ops, and for some layouts it gives up, so a change of a few
words anywhere in a HAL or a shared crate can break the link. Shifting the whole image by a word or two finds a layout it
accepts. The padding is the smallest that links, so the same sources always build the same image; any other failure ends the
run at once.
"""
import argparse
import struct
import subprocess
import sys

TOKEN = "@PAD@"
# LINK32's message when the page-end check fails after its own adjustment
HAZARD = "error 101: Cannot adjust code"
MACHINE_R4000 = 0x166
# section flags: code, 4-byte alignment, executable, readable
TEXT_FLAGS = 0x20 | 0x300000 | 0x20000000 | 0x40000000


def pad_object(words):
    """A MIPS COFF object whose only section is `words` no-ops of code."""
    code = bytes(4 * words)
    raw = 20 + 40
    obj = struct.pack("<HHIIIHH", MACHINE_R4000, 1, 0, raw + len(code), 0, 0, 0)
    obj += struct.pack("<8sIIIIIIHHI", b".text", 0, 0, len(code), raw, 0, 0, 0, 0, TEXT_FLAGS)
    return obj + code + struct.pack("<I", 4)  # no symbols, an empty string table


def link(cmd, pad, max_words, run=subprocess.run, log=sys.stderr):
    """Runs `cmd` with the padding that first links. Returns (exit code, words of padding, last output)."""
    for words in range(max_words + 1):
        argv = []
        for a in cmd:
            if a != TOKEN:
                argv.append(a)
            elif words:
                with open(pad, "wb") as f:
                    f.write(pad_object(words))
                argv.append(pad)
        r = run(argv, capture_output=True, text=True)
        out = r.stdout + r.stderr
        if r.returncode == 0:
            return 0, words, out
        if HAZARD not in out:
            return r.returncode, words, out
        print("linkpad: LINK32 cannot place the code (%s)" % out.strip().splitlines()[-1], file=log)
    return 1, max_words, out


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--max-words", type=int, default=256)
    ap.add_argument("--pad", default="linkpad.obj")
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    args = ap.parse_args(argv)
    cmd = args.cmd[1:] if args.cmd[:1] == ["--"] else args.cmd
    if not cmd:
        ap.error("no command")
    rc, words, out = link(cmd, args.pad, args.max_words)
    sys.stdout.write(out)
    if rc == 0 and words:
        print("linkpad: linked with %d words of leading padding" % words, file=sys.stderr)
    elif rc and HAZARD in out:
        print("linkpad: no padding up to %d words links" % args.max_words, file=sys.stderr)
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
