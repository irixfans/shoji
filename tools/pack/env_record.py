#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Record the env segment layout the PROM itself writes.

    env_record.py WRITTEN_FLASH > env-record.json

WRITTEN_FLASH is the 512 KiB flash read back after a stock PROM's first
boot, which rewrites the env segment (the stock one is rejected and
replaced). The record keeps that segment's 0x40-byte header and its default
variables in order; pack.py rebuilds the segment from it.
"""
import json
import sys

ENV = 0x4000
data = open(sys.argv[1], "rb").read()
seg = data[ENV:ENV + 0x400]
length = int.from_bytes(seg[12:16], "big")
body = seg[0x40:length - 4]
defaults = [v.decode() for v in body.split(b"\0") if v]
print(json.dumps({"header": seg[:0x40].hex(), "length": length, "defaults": defaults}, indent=2))
