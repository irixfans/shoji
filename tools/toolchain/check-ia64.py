#!/usr/bin/env python3
"""Check an image from the IA-64 spike: machine 0x200, the subsystem, and an entry point that is a
function descriptor (code address, gp) whose code lies in .text; a driver must import DbgPrint.
usage: check-ia64.py efi|drv FILE   (run with python3 -I)"""
import pefile, struct, sys

kind, path = sys.argv[1:3]
pe = pefile.PE(path)
o = pe.OPTIONAL_HEADER
assert pe.FILE_HEADER.Machine == 0x200, f"machine {pe.FILE_HEADER.Machine:#x}, not IA-64"
assert o.Subsystem == {"efi": 10, "drv": 1}[kind], f"subsystem {o.Subsystem}"
code, gp = struct.unpack("<QQ", pe.get_data(o.AddressOfEntryPoint, 16))
text = next(s for s in pe.sections if s.Name.rstrip(b"\0") == b".text")
start = o.ImageBase + text.VirtualAddress
assert start <= code < start + text.Misc_VirtualSize, f"entry code {code:#x} is outside .text"
if kind == "drv":
    imports = {e.dll.decode().lower(): [i.name.decode() for i in e.imports]
               for e in getattr(pe, "DIRECTORY_ENTRY_IMPORT", [])}
    assert "DbgPrint" in imports.get("ntoskrnl.exe", []), f"imports {imports}"
print(f"{path}: IA-64 {kind}, entry descriptor code {code:#x} gp {gp:#x}")
