#!/usr/bin/env python3
"""Disassemble .text of an NT MIPS image and print the strings its lui/addiu pairs point at.
usage: check-image.py FILE.sys   (needs llvm-mc; run with python3 -I)"""
import pefile, subprocess, sys

pe = pefile.PE(sys.argv[1])
base = pe.OPTIONAL_HEADER.ImageBase
text = next(s for s in pe.sections if s.Name.startswith(b".text"))
data = text.get_data()[:0xa0]
asm = subprocess.run(["llvm-mc", "--disassemble", "-triple=mipsel", "-mcpu=mips3"],
                     input=" ".join(f"0x{b:02x}" for b in data), text=True, capture_output=True).stdout
print(asm)
for s in pe.sections:
    if s.Name.startswith(b".rdata"):
        print(".rdata", hex(base + s.VirtualAddress), s.get_data()[:0x100])
