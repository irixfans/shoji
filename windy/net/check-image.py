#!/usr/bin/env python3
"""Image-shape check for the Windy NDIS miniport.
usage: check-image.py FILE.sys   (run with python3 -I; needs pefile)

Fails unless the image is a MIPS (0x166) native-subsystem PE with an entry
point and relocations that imports only ndis.sys and ntoskrnl.exe, only names
the miniport is expected to use."""
import sys
import pefile

ALLOWED = {
    "ndis.sys": {
        "NdisInitializeWrapper", "NdisTerminateWrapper", "NdisMRegisterMiniport",
        "NdisMSetAttributes", "NdisMQueryAdapterResources", "NdisOpenConfiguration",
        "NdisReadNetworkAddress", "NdisCloseConfiguration", "NdisMMapIoSpace",
        "NdisMUnmapIoSpace", "NdisMAllocateSharedMemory", "NdisMFreeSharedMemory",
        "NdisMRegisterInterrupt", "NdisMDeregisterInterrupt", "NdisMSynchronizeWithInterrupt",
        "NdisMRegisterAdapterShutdownHandler", "NdisMDeregisterAdapterShutdownHandler",
        "NdisMSendResourcesAvailable", "EthFilterDprIndicateReceive",
        "EthFilterDprIndicateReceiveComplete",
    },
    "ntoskrnl.exe": {"KeStallExecutionProcessor"},
}
REQUIRED = {
    "NdisInitializeWrapper", "NdisMRegisterMiniport", "NdisMRegisterInterrupt",
    "NdisMAllocateSharedMemory", "EthFilterDprIndicateReceive", "KeStallExecutionProcessor",
}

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
if pe.OPTIONAL_HEADER.AddressOfEntryPoint == 0:
    fail.append("no entry point")
if any(s.Name.startswith(b".bss") for s in pe.sections):
    fail.append(".bss section (LINK32 2.42 gives it a raw size and no file offset)")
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
