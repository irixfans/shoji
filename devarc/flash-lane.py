#!/usr/bin/env python3
"""usage: flash-lane.py IMAGE   Rewrites a little-endian flash image in place for QEMU's node flash.

QEMU hands a little-endian IP27 CPU each flash doubleword unchanged (the word at A is the image's big-endian word at A ^ 4),
so every doubleword is stored byte-reversed and the image padded to a whole doubleword."""
import sys


def wordpairs(image):
    image = image + b"\0" * (-len(image) % 8)
    return b"".join(image[i:i + 8][::-1] for i in range(0, len(image), 8))


if __name__ == "__main__":
    path = sys.argv[1]
    with open(path, "rb") as f:
        data = f.read()
    with open(path, "wb") as f:
        f.write(wordpairs(data))
