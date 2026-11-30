#!/usr/bin/env python3
"""usage: check-loader-x86.py LOADER.EXE   Structure checks for the loader image the Visual Workstation's PROM starts.

One line per check; exit 1 on any FAIL. Needs llvm-objdump; run with python3 -I."""
import re, subprocess, sys, pefile

bad = 0
def check(name, ok, detail=''):
    global bad
    print('%-4s %s%s' % ('ok' if ok else 'FAIL', name, ('  ' + detail) if detail else ''))
    bad += 0 if ok else 1

pe = pefile.PE(sys.argv[1])
o, f = pe.OPTIONAL_HEADER, pe.FILE_HEADER
check('i386, executable, 32-bit, relocations stripped', f.Machine == 0x14c and f.Characteristics & 0x103 == 0x103, hex(f.Characteristics))
check('native subsystem', o.Subsystem == 1)
check('image base 0x300000, the base the shipped loaders use', o.ImageBase == 0x300000, hex(o.ImageBase))
# the XP kernel is read to physical 0x400000
check('image ends below 0x400000', o.ImageBase + o.SizeOfImage <= 0x400000, hex(o.ImageBase + o.SizeOfImage))
check('section VAs aligned and ascending', all(s.VirtualAddress % o.SectionAlignment == 0 for s in pe.sections)
      and [s.VirtualAddress for s in pe.sections] == sorted(s.VirtualAddress for s in pe.sections))
text = next((s for s in pe.sections if s.Characteristics & 0x20000000), None)
check('entry point inside code', text is not None and text.VirtualAddress <= o.AddressOfEntryPoint < text.VirtualAddress + text.Misc_VirtualSize,
      hex(o.AddressOfEntryPoint))
pe.parse_data_directories()
check('no imports', not getattr(pe, 'DIRECTORY_ENTRY_IMPORT', None))
# the project name stays out of the image: its strings, section and debug names
check('no "vix" anywhere in the image', b'vix' not in open(sys.argv[1], 'rb').read().lower())
asm = subprocess.run(['llvm-objdump', '-d', '--no-show-raw-insn', sys.argv[1]], capture_output=True, text=True, check=True).stdout
check('no SSE (the PROM leaves CR4.OSFXSR clear)', 'xmm' not in asm)
# llvm-objdump 14 prints the immediate in decimal, 15 and later in hex
check('returns with the stdcall ret $0xc', re.search(r'retl\s+\$(?:0xc|12)\b', asm, re.M) is not None)
sys.exit(1 if bad else 0)
