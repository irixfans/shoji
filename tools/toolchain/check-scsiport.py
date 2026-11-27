#!/usr/bin/env python3
"""Image-shape check for a Windy ScsiPort miniport.
usage: check-scsiport.py FILE.sys   (run with python3 -I; needs pefile)

Fails unless the image is a MIPS (0x166) native-subsystem PE that imports only
scsiport.sys, only names the miniport is expected to use, and has relocations."""
import sys
import pefile

ALLOWED = {
    "scsiport.sys": {
        "ScsiPortInitialize", "ScsiPortGetDeviceBase", "ScsiPortGetUncachedExtension",
        "ScsiPortGetPhysicalAddress", "ScsiPortNotification", "ScsiPortStallExecution",
        "ScsiPortReadRegisterUchar", "ScsiPortWriteRegisterUchar",
        "ScsiPortReadRegisterUshort", "ScsiPortWriteRegisterUshort",
        "ScsiPortReadRegisterUlong", "ScsiPortWriteRegisterUlong", "ScsiPortGetBusData",
    },
}
REQUIRED = {"ScsiPortInitialize", "ScsiPortGetPhysicalAddress", "ScsiPortNotification"}

pe = pefile.PE(sys.argv[1])
fail = []
print(f"machine        {pe.FILE_HEADER.Machine:#06x}")
print(f"subsystem      {pe.OPTIONAL_HEADER.Subsystem}")
print(f"image base     {pe.OPTIONAL_HEADER.ImageBase:#x}  entry RVA {pe.OPTIONAL_HEADER.AddressOfEntryPoint:#x}")
print("sections       " + " ".join(s.Name.rstrip(b"\0").decode() for s in pe.sections))
if pe.FILE_HEADER.Machine != 0x166:
    fail.append("machine is not 0x166 (R4000)")
if pe.OPTIONAL_HEADER.Subsystem != 1:
    fail.append("subsystem is not native")
if not hasattr(pe, "DIRECTORY_ENTRY_BASERELOC"):
    fail.append("no base relocations")
seen = set()
for imp in getattr(pe, "DIRECTORY_ENTRY_IMPORT", []):
    dll = imp.dll.decode().lower()
    names = {i.name.decode() for i in imp.imports if i.name}
    print(f"imports        {dll}: {', '.join(sorted(names))}")
    seen |= names
    if dll not in ALLOWED:
        fail.append(f"imports from {dll}")
    else:
        for n in sorted(names - ALLOWED[dll]):
            fail.append(f"unexpected import {dll}!{n}")
for n in sorted(REQUIRED - seen):
    fail.append(f"missing import {n}")
if fail:
    print("FAIL: " + "; ".join(fail))
    sys.exit(1)
print("image shape ok")
