#!/usr/bin/env python3
"""Dump the PE facts the spike checks: machine, subsystem, imports, exports, relocs, sections.
usage: peinfo.py FILE...   (run with python3 -I inside the spike image)"""
import sys, pefile
from pefile import MACHINE_TYPE, SUBSYSTEM_TYPE

for path in sys.argv[1:]:
    pe = pefile.PE(path)
    f, o = pe.FILE_HEADER, pe.OPTIONAL_HEADER
    mt = {v: k for k, v in MACHINE_TYPE.items() if isinstance(v, int)}
    print(f"== {path}")
    print(f"machine        0x{f.Machine:04x} ({mt.get(f.Machine, '?')})")
    print(f"characteristics 0x{f.Characteristics:04x}")
    print(f"opt magic      0x{o.Magic:x}  linker {o.MajorLinkerVersion}.{o.MinorLinkerVersion}")
    print(f"subsystem      {o.Subsystem} ({SUBSYSTEM_TYPE.get(o.Subsystem, '?')}) ver {o.MajorSubsystemVersion}.{o.MinorSubsystemVersion}")
    print(f"os/image ver   {o.MajorOperatingSystemVersion}.{o.MinorOperatingSystemVersion} / {o.MajorImageVersion}.{o.MinorImageVersion}")
    print(f"image base     0x{o.ImageBase:x}  entry RVA 0x{o.AddressOfEntryPoint:x}  size 0x{o.SizeOfImage:x}")
    print(f"align          section 0x{o.SectionAlignment:x} file 0x{o.FileAlignment:x}")
    print(f"checksum       0x{o.CheckSum:x}  dll-characteristics 0x{o.DllCharacteristics:x}")
    print("sections:")
    for s in pe.sections:
        print(f"  {s.Name.rstrip(bytes(1)).decode():8} va=0x{s.VirtualAddress:06x} vsize=0x{s.Misc_VirtualSize:06x} raw=0x{s.SizeOfRawData:06x} flags=0x{s.Characteristics:08x}")
    print("imports:")
    for e in getattr(pe, "DIRECTORY_ENTRY_IMPORT", []):
        print(f"  {e.dll.decode()}: " + ", ".join(i.name.decode() if i.name else f"#{i.ordinal}" for i in e.imports))
    if hasattr(pe, "DIRECTORY_ENTRY_EXPORT"):
        print("exports:")
        for s in pe.DIRECTORY_ENTRY_EXPORT.symbols:
            print(f"  {s.ordinal} {s.name.decode() if s.name else '-'} RVA 0x{s.address:x}")
    rel = getattr(pe, "DIRECTORY_ENTRY_BASERELOC", None)
    if rel:
        types = {}
        for b in rel:
            for r in b.entries:
                types[r.type] = types.get(r.type, 0) + 1
        print(f"base relocs    {sum(types.values())} entries in {len(rel)} blocks, types {types}")
    else:
        print("base relocs    none (reloc dir "
              f"size {o.DATA_DIRECTORY[5].Size}, IMAGE_FILE_RELOCS_STRIPPED={bool(f.Characteristics & 1)})")
    ex = o.DATA_DIRECTORY[3]
    print(f"exception dir  RVA 0x{ex.VirtualAddress:x} size 0x{ex.Size:x}")
