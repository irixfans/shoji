#!/usr/bin/env python3
"""usage: flash-conf.py IMAGE   Writes the node's configuration record into an Origin flash image in place.

A cold reset loads the processors' byte order from bit 15 of the record's mode word, at 0x64, big-endian whatever the image's order.
It is clear here, for little-endian; the machine fills in the rest of the record."""
import sys

RECORD, SIZE = 0x60, 0x50
SIGNATURE_AT, SIGNATURE = 0x68, b"ip27conf"


def with_record(image):
    if any(image[RECORD:RECORD + SIZE]):
        sys.exit(f"flash-conf: the image has code or data in the record's place, {RECORD:#x}..{RECORD + SIZE:#x}")
    return image[:SIGNATURE_AT] + SIGNATURE + image[SIGNATURE_AT + len(SIGNATURE):]


if __name__ == "__main__":
    path = sys.argv[1]
    with open(path, "rb") as f:
        data = f.read()
    with open(path, "wb") as f:
        f.write(with_record(data))
