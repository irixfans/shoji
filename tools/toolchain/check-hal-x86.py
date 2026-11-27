#!/usr/bin/env python3
"""usage: check-hal-x86.py HAL.DLL STOCK_DIR [REF_HAL]   Structure checks for an x86 or x64 NT HAL image against a stock HAL and its kernels.

STOCK_DIR holds REF_HAL (default halacpi.dll), ntoskrnl.exe and ntkrnlmp.exe. One line per check; exit 1 on any FAIL."""
import os, sys, struct, pefile
D = pefile.DIRECTORY_ENTRY
bad = 0
def check(name, ok, detail=''):
    global bad
    print('%-4s %s%s' % ('ok' if ok else 'FAIL', name, ('  ' + detail) if detail else ''))
    bad += 0 if ok else 1
def exports(pe):
    pe.parse_data_directories(directories=[D['IMAGE_DIRECTORY_ENTRY_EXPORT']])
    return pe.DIRECTORY_ENTRY_EXPORT
path, stock = sys.argv[1], sys.argv[2]
refname = sys.argv[3] if len(sys.argv) > 3 else 'halacpi.dll'
pe = pefile.PE(path)
ref = pefile.PE(os.path.join(stock, refname))
X64 = ref.FILE_HEADER.Machine == 0x8664
o, f = pe.OPTIONAL_HEADER, pe.FILE_HEADER
check('machine matches stock (%#x)' % ref.FILE_HEADER.Machine, f.Machine == ref.FILE_HEADER.Machine)
want = 0x2002 | (0 if X64 else 0x100)
check('DLL, executable%s' % ('' if X64 else ', 32-bit'), f.Characteristics & want == want, hex(f.Characteristics))
check('optional header magic matches stock', o.Magic == ref.OPTIONAL_HEADER.Magic, hex(o.Magic))
ro = ref.OPTIONAL_HEADER
check('native subsystem, version as stock', (o.Subsystem, o.MajorSubsystemVersion, o.MinorSubsystemVersion) == (1, ro.MajorSubsystemVersion, ro.MinorSubsystemVersion), '%d.%d' % (o.MajorSubsystemVersion, o.MinorSubsystemVersion))
check('image base as stock', o.ImageBase == ref.OPTIONAL_HEADER.ImageBase, hex(o.ImageBase))
check('section alignment == file alignment or a page', o.SectionAlignment == o.FileAlignment or o.SectionAlignment == 0x1000,
      '%#x/%#x (stock %#x/%#x)' % (o.SectionAlignment, o.FileAlignment, ref.OPTIONAL_HEADER.SectionAlignment, ref.OPTIONAL_HEADER.FileAlignment))
sa, fa = o.SectionAlignment, o.FileAlignment
ok = all(s.VirtualAddress % sa == 0 and s.PointerToRawData % fa == 0 and s.SizeOfRawData % fa == 0 for s in pe.sections)
check('section VAs and file offsets aligned', ok)
prev = o.SizeOfHeaders
ok = o.SizeOfHeaders % fa == 0
for s in pe.sections:
    ok &= s.VirtualAddress >= prev
    prev = s.VirtualAddress + max(s.Misc_VirtualSize, 1)
check('sections ascending, no overlap, headers first', ok)
end = pe.sections[-1].VirtualAddress + pe.sections[-1].Misc_VirtualSize
check('SizeOfImage covers last section, aligned', o.SizeOfImage >= end and o.SizeOfImage % sa == 0, '%#x' % o.SizeOfImage)
check('checksum valid', o.CheckSum == pe.generate_checksum(), '%#x' % o.CheckSum)
ex = exports(pe)
rx = exports(ref)
names = {s.name.decode(): s.ordinal for s in ex.symbols}
rnames = {s.name.decode(): s.ordinal for s in rx.symbols}
check('export dll name HAL.dll', ex.name == b'HAL.dll', str(ex.name))
check('ordinal base 1', ex.struct.Base == 1)
check('%d exports, same names as stock, no extras' % len(rnames), set(names) == set(rnames), '%d' % len(names))
check('ordinals as stock', names == rnames)
sym = [s.name.decode() for s in ex.symbols]
check('name table sorted', sym == sorted(sym))
check('no forwarders', not any(s.forwarder for s in ex.symbols))
def is_code(rva):
    return any(s.VirtualAddress <= rva < s.VirtualAddress + max(s.Misc_VirtualSize, s.SizeOfRawData) and s.Characteristics & 0x20000000 for s in pe.sections)
bad_kind = [s.name.decode() for s in ex.symbols if is_code(s.address) != (s.name != b'KdComPortInUse')]
check('code exports in code sections, KdComPortInUse in data', not bad_kind, str(bad_kind))
ok = 0 < o.AddressOfEntryPoint and is_code(o.AddressOfEntryPoint)
check('entry point inside code', ok, '%#x' % o.AddressOfEntryPoint)
pe.parse_data_directories()
imps = {}
for e in getattr(pe, 'DIRECTORY_ENTRY_IMPORT', []):
    imps[e.dll.decode().lower()] = [i.name.decode() if i.name else '#%d' % i.ordinal for i in e.imports]
check('imports only ntoskrnl.exe (and kdcom.dll)', set(imps) <= {'ntoskrnl.exe', 'kdcom.dll'}, str({k: len(v) for k, v in imps.items()}))
nk = pefile.PE(os.path.join(stock, 'ntoskrnl.exe'), fast_load=True)
nk.parse_data_directories(directories=[D['IMAGE_DIRECTORY_ENTRY_EXPORT']])
kex = {s.name.decode() for s in nk.DIRECTORY_ENTRY_EXPORT.symbols if s.name}
missing = [n for n in imps.get('ntoskrnl.exe', []) if n not in kex]
check('every ntoskrnl import exists in the stock ntoskrnl', not missing, str(missing))
for kname in ('ntoskrnl.exe', 'ntkrnlmp.exe'):
    k = pefile.PE(os.path.join(stock, kname), fast_load=True)
    k.parse_data_directories(directories=[D['IMAGE_DIRECTORY_ENTRY_IMPORT']])
    need = {i.name.decode() for e in k.DIRECTORY_ENTRY_IMPORT if e.dll.decode().lower() == 'hal.dll' for i in e.imports}
    check('covers the %d names %s imports from hal.dll' % (len(need), kname), need <= set(names), str(sorted(need - set(names))))
# relocations: every HIGHLOW entry lands in the image and on a 4-byte-wide slot inside a section
rel = getattr(pe, 'DIRECTORY_ENTRY_BASERELOC', [])
ok = True; n = 0
for b in rel:
    for r in b.entries:
        n += 1
        if r.type == 0: continue
        ok &= r.type == (10 if X64 else 3) and any(s.VirtualAddress <= r.rva and r.rva + 4 <= s.VirtualAddress + s.Misc_VirtualSize for s in pe.sections)
check('relocation entries (%d) are %s inside sections' % (n, 'DIR64' if X64 else 'HIGHLOW'), ok)
check('relocation directory present when there are entries', n == 0 or o.DATA_DIRECTORY[5].Size > 0)
check('no TLS, no delay-load, no bound imports', not (o.DATA_DIRECTORY[9].Size or o.DATA_DIRECTORY[13].Size or o.DATA_DIRECTORY[11].Size))
sys.exit(1 if bad else 0)
