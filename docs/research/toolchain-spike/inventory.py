#!/usr/bin/env python3
"""List PE/COFF files under a tree with machine type and subsystem.

usage (inside the spike image): inventory.py ROOT [REGEX]
Prints: machine<TAB>subsystem<TAB>size<TAB>path. Non-PE files are skipped;
files whose first bytes are a compress.exe SZDD header are tagged SZDD.
"""
import os, re, sys
import pefile

M = {0x14c: "i386", 0x162: "MIPS-R3000", 0x166: "MIPS-R4000", 0x168: "MIPS-R10000",
     0x169: "MIPS-WCE", 0x184: "Alpha", 0x1f0: "PPC", 0x1f1: "PPC-FP", 0x266: "MIPS16",
     0x366: "MIPS-FPU", 0x466: "MIPS16-FPU", 0x183: "Alpha-0x183"}
root = sys.argv[1]
pat = re.compile(sys.argv[2], re.I) if len(sys.argv) > 2 else None
for d, _, fs in os.walk(root):
    for f in sorted(fs):
        p = os.path.join(d, f)
        if pat and not pat.search(p):
            continue
        try:
            with open(p, "rb") as fh:
                head = fh.read(8)
            if head[:4] == b"SZDD":
                print(f"SZDD\t-\t{os.path.getsize(p)}\t{p}")
                continue
            if head[:2] != b"MZ":
                continue
            pe = pefile.PE(p, fast_load=True)
            m = pe.FILE_HEADER.Machine
            sub = pe.OPTIONAL_HEADER.Subsystem if hasattr(pe, "OPTIONAL_HEADER") else "-"
            print(f"{M.get(m, hex(m))}\t{sub}\t{os.path.getsize(p)}\t{p}")
        except Exception as e:
            pass
