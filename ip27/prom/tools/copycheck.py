#!/usr/bin/env python3
"""Check that the PROM's copy of itself in RAM holds the image the run was given.

    copycheck.py [--link-map MAP] TRACE IMAGE FLASH [PACKMAP]

TRACE is a capture made with `--ram`, IMAGE the flash image the run started from (the hybrid, or the
unmodified payload for a stock run) and FLASH the run's flash state afterwards (node0-flash.raw). The
copy is a loop of 8-byte stores into 0x1a00000 and up (a packed image's unpacker stores bytes, and its
probability model as well); this replays every store into that window and compares the first COPY_LEN bytes with IMAGE.
The PROM programs a few of its own flash bytes before it copies itself, so a byte may differ from IMAGE where FLASH differs too, and then it must equal FLASH.
PACKMAP is `ip27pack.py --map`'s list of the flash ranges the packing rewrote: FLASH is taken from IMAGE there.
With MAP (a free link's address map, tools/compare/SPEC.md) a differing byte is also named by SGI's offset.
"""
import importlib.util
import json
import pathlib
import struct
import sys

WINDOW = (0x1A00000, 0x1C00000)
LEN_WORD, START_WORD = 0xDD700, 0xDD708     # the end and start addresses the copy routine reads (SGI's data)


def load_link_map(path):
    src = pathlib.Path(__file__).resolve().parents[3] / "tools" / "compare" / "promtrace.py"
    spec = importlib.util.spec_from_file_location("promtrace", src)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.load_link_map(path)


def main(argv):
    link = None
    if argv[1] == "--link-map":
        link, argv = load_link_map(argv[2]), argv[:1] + argv[3:]
    image = open(argv[2], "rb").read()
    flash = open(argv[3], "rb").read()
    image = image.ljust(len(flash), b"\xff")
    if len(argv) > 4:
        flash = bytearray(flash)
        for line in open(argv[4]):
            lo, hi = (int(x, 16) for x in line.split())
            flash[lo:hi] = image[lo:hi]
    end, start = (struct.unpack_from(">Q", image, o)[0] for o in (LEN_WORD, START_WORD))
    copy_len = (end - start + 63) & ~63        # the copy loop moves 64 bytes at a time
    ram = bytearray(WINDOW[1] - WINDOW[0])
    stores = 0
    with open(argv[1], encoding="utf-8") as f:
        for line in f:
            if '"k":"ram"' not in line:
                continue
            r = json.loads(line)
            pa = int(r["pa"], 16)
            if r["d"] == "w" and WINDOW[0] <= pa and pa + r["w"] <= WINDOW[1]:
                ram[pa - WINDOW[0]:pa - WINDOW[0] + r["w"]] = int(r["v"], 16).to_bytes(r["w"], "big")
                stores += 1
    wrong = [i for i in range(copy_len) if ram[i] != image[i] and not (flash[i] != image[i] and ram[i] == flash[i])]
    programmed = sum(1 for i in range(copy_len) if ram[i] != image[i])
    if wrong:
        sgi = " (SGI's offset %#x)" % link.named(wrong[0]) if link else ""
        print("copy: %d of %d bytes differ from the image, first at flash offset %#x%s (ram %02x, image %02x)" %
              (len(wrong), copy_len, wrong[0], sgi, ram[wrong[0]], image[wrong[0]]))
        return 1
    print("copy: %#x bytes equal the image (%d of them as the PROM programmed them into flash first); "
          "%d stores replayed" % (copy_len, programmed, stores))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
