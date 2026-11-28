#!/usr/bin/env python3
"""Image-shape check for the Windy video miniport.
usage: check-videoport.py FILE.sys [--allow DLL:NAME,NAME...] [--allow-sd] [--allow-fp] [--subsystem N] [--fixed] [--export NAME,NAME...]   (run with python3 -I; needs pefile)

`--allow-fp` permits `sdc1`, which an image built for the FPU uses to store a double; `--subsystem N` expects another subsystem than native (2 for a Win32 program or DLL), `--fixed` an image
with no base relocations (a program loaded at its own base) and `--export` names the image must export. `--allow` replaces the import lists of Windy's miniport with the one given (repeatable, one
DLL each) for another driver built the same way; only `VideoPortInitialize` is then required,
or the names of `--require NAME,NAME...` when that is given.

Fails unless the image is a MIPS (0x166) native-subsystem PE with an entry
point and relocations that imports only videoprt.sys and ntoskrnl.exe, only
names the miniport is expected to use, and has no doubleword store in its code
(REX3 registers are 64-bit pairs and take word stores only). `--allow-sd` permits `sd` for a
driver whose device wants doubleword accesses (the O2's MACE)."""
import struct
import sys
import pefile

ALLOWED = {
    "videoprt.sys": {
        "VideoPortInitialize", "VideoPortGetDeviceData", "VideoPortVerifyAccessRanges",
        "VideoPortGetDeviceBase", "VideoPortMapMemory", "VideoPortUnmapMemory",
        "VideoPortStallExecution", "VideoPortZeroDeviceMemory",
    },
    "ntoskrnl.exe": {
        "ExAllocatePool", "KeInitializeSpinLock", "KeInitializeTimerEx", "KeInitializeDpc",
        "KeSetTimerEx", "KeCancelTimer", "KeAcquireSpinLockRaiseToDpc", "KeReleaseSpinLock",
        "KeAcquireSpinLockAtDpcLevel", "KeReleaseSpinLockFromDpcLevel",
    },
}
REQUIRED = {
    "VideoPortInitialize", "VideoPortGetDeviceData", "VideoPortMapMemory", "VideoPortGetDeviceBase",
    "KeSetTimerEx", "KeInitializeDpc", "KeAcquireSpinLockRaiseToDpc",
}
# MIPS opcodes (top six bits) that store a doubleword: sd, sdl, sdr, sdc1
DOUBLE_STORES = {0x3F: "sd", 0x2C: "sdl", 0x2D: "sdr", 0x3D: "sdc1"}

args = sys.argv[1:]
SUBSYSTEM = 1
if "--subsystem" in args:
    i = args.index("--subsystem")
    SUBSYSTEM = int(args[i + 1])
    del args[i:i + 2]
EXPORTS = set()
if "--export" in args:
    i = args.index("--export")
    EXPORTS = set(args[i + 1].split(","))
    del args[i:i + 2]
FIXED = "--fixed" in args
if FIXED:
    args.remove("--fixed")
ALLOW_SD = "--allow-sd" in args
if ALLOW_SD:
    args.remove("--allow-sd")
ALLOW_FP = "--allow-fp" in args
if ALLOW_FP:
    args.remove("--allow-fp")
if "--allow" in args:
    ALLOWED = {}
    while "--allow" in args:
        i = args.index("--allow")
        dll, names = args[i + 1].split(":")
        ALLOWED[dll] = set(names.split(","))
        del args[i:i + 2]
    REQUIRED = {"VideoPortInitialize"}
    if "--require" in args:
        i = args.index("--require")
        REQUIRED = set(args[i + 1].split(","))
        del args[i:i + 2]
pe = pefile.PE(args[0])
fail = []
print(f"machine        {pe.FILE_HEADER.Machine:#06x}")
print(f"subsystem      {pe.OPTIONAL_HEADER.Subsystem}")
print(f"image base     {pe.OPTIONAL_HEADER.ImageBase:#x}  entry RVA {pe.OPTIONAL_HEADER.AddressOfEntryPoint:#x}")
print("sections       " + " ".join(s.Name.rstrip(b"\0").decode() for s in pe.sections))
if pe.FILE_HEADER.Machine != 0x166:
    fail.append("machine is not 0x166 (R4000)")
if pe.OPTIONAL_HEADER.Subsystem != SUBSYSTEM:
    fail.append(f"subsystem is not {SUBSYSTEM}")
if pe.OPTIONAL_HEADER.AddressOfEntryPoint == 0:
    fail.append("no entry point")
if any(s.Name.startswith(b".bss") for s in pe.sections):
    fail.append(".bss section (LINK32 2.42 gives it a raw size and no file offset)")
if not FIXED and not hasattr(pe, "DIRECTORY_ENTRY_BASERELOC"):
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
have = {e.name.decode() for e in getattr(getattr(pe, "DIRECTORY_ENTRY_EXPORT", None), "symbols", []) if e.name}
for n in sorted(EXPORTS - have):
    fail.append(f"missing export {n}")
for n in sorted(REQUIRED - seen):
    fail.append(f"missing import {n}")

# every word of .text is an instruction: no literal pools on MIPS
text = next(s for s in pe.sections if s.Name.startswith(b".text"))
code = text.get_data()
bad = {}
for i in range(0, len(code) - 3, 4):
    op = struct.unpack_from("<I", code, i)[0] >> 26
    if op in DOUBLE_STORES and not (ALLOW_SD and op == 0x3F) and not (ALLOW_FP and op == 0x3D):
        bad.setdefault(DOUBLE_STORES[op], []).append(text.VirtualAddress + i)
print(f"code           {len(code)} bytes, doubleword stores: {sum(map(len, bad.values()))}")
for name, at in bad.items():
    fail.append(f"{name} at RVA {', '.join(hex(a) for a in at[:4])}")
if fail:
    print("FAIL: " + "; ".join(fail))
    sys.exit(1)
print("image shape ok")
