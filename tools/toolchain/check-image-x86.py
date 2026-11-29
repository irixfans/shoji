#!/usr/bin/env python3
"""usage: check-image-x86.py FILE [--sys|--dll] [--allow DLL[:NAME,...]]... [--require NAME,...] [--export NAME,...] [--kits DIR]

Structure checks for an NT 4.0 x86 kernel driver (.sys, the default unless FILE ends in .dll) or user-mode DLL.
--allow lists the DLLs, and optionally the names, the image may import from (repeatable; DLL:* is any name); without
it a driver may import from ntoskrnl.exe and hal.dll and a DLL from kernel32.dll, advapi32.dll and winmm.dll.
--require names must be imported and --export names exported. When the ddk40x kit is under --kits (or $SHOJI_KITS,
/w/kits, /opt/nt/kits) each import must also be a name in that kit's matching import library; without it that check
prints "skipped: kits missing" and passes. One line per check; exit 1 on any FAIL. Needs llvm-objdump; run with python3 -I."""
import os
import re
import struct
import subprocess
import sys

import pefile

DEFAULT_ALLOW = {
    'sys': {'ntoskrnl.exe': None, 'hal.dll': None},
    'dll': {'kernel32.dll': None, 'advapi32.dll': None, 'winmm.dll': None},
}
KIT_LIBS = {'ntoskrnl.exe': 'NTOSKRNL.LIB', 'hal.dll': 'HAL.LIB', 'kernel32.dll': 'KERNEL32.LIB',
            'advapi32.dll': 'ADVAPI32.LIB', 'winmm.dll': 'WINMM.LIB'}
KIT_SUBDIRS = ('ddk40x/ddk/lib/i386/free', 'ddk40x/payload/ddk/lib/i386/free')
FPU = re.compile(r'%[xy]mm|%mm\d|\bemms\b')

bad = 0


def check(name, ok, detail=''):
    global bad
    print('%-4s %s%s' % ('ok' if ok else 'FAIL', name, ('  ' + detail) if detail else ''))
    bad += 0 if ok else 1


def parse_args(argv):
    a = {'kind': None, 'allow': {}, 'require': [], 'export': [], 'kits': None, 'file': None}
    it = iter(argv)
    for x in it:
        if x in ('--sys', '--dll'):
            a['kind'] = x[2:]
        elif x == '--allow':
            dll, _, names = next(it).partition(':')
            old = a['allow'].get(dll.lower(), set())
            a['allow'][dll.lower()] = None if names in ('', '*') or old is None else old | set(names.split(','))
        elif x in ('--require', '--export'):
            a[x[2:]] += next(it).split(',')
        elif x == '--kits':
            a['kits'] = next(it)
        elif x.startswith('-') or a['file']:
            sys.exit(__doc__)
        else:
            a['file'] = x
    if not a['file']:
        sys.exit(__doc__)
    a['kind'] = a['kind'] or ('dll' if a['file'].lower().endswith('.dll') else 'sys')
    return a


def kit_libdir(kits):
    roots = [kits] if kits else [os.environ.get('SHOJI_KITS'), '/w/kits', '/opt/nt/kits']
    for r in roots:
        for sub in KIT_SUBDIRS:
            if r and os.path.isdir(os.path.join(r, sub)):
                return os.path.join(r, sub)
    return None


def lib_names(path):
    """The undecorated names an old COFF import library defines, from its first linker member."""
    with open(path, 'rb') as f:
        d = f.read()
    if d[:8] != b'!<arch>\n' or d[8:24].rstrip() != b'/':
        raise ValueError('no first linker member')
    size = int(d[56:66])
    m = d[68:68 + size]
    n = struct.unpack('>I', m[:4])[0]
    names = set()
    for s in m[4 + 4 * n:].split(b'\0'):
        s = s.decode('ascii', 'replace')
        s = re.sub(r'^__imp_', '', s)
        s = re.sub(r'^[_@]', '', s)
        names.add(re.sub(r'@\d+$', '', s))
    return names


def imports(pe):
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_IMPORT']])
    out = {}
    for e in getattr(pe, 'DIRECTORY_ENTRY_IMPORT', []):
        out.setdefault(e.dll.decode().lower(), []).extend(i.name.decode() if i.name else '#%d' % i.ordinal for i in e.imports)
    return out


def main(argv):
    a = parse_args(argv)
    kind = a['kind']
    pe = pefile.PE(a['file'])
    o, f = pe.OPTIONAL_HEADER, pe.FILE_HEADER
    check('i386, 32-bit', f.Machine == 0x14c and f.Characteristics & 0x100, '%#x %#x' % (f.Machine, f.Characteristics))
    check('%s image' % kind, bool(f.Characteristics & 0x2000) == (kind == 'dll') and bool(f.Characteristics & 2), hex(f.Characteristics))
    want = 1 if kind == 'sys' else 2
    check('%s subsystem' % ('native' if kind == 'sys' else 'windows gui'), o.Subsystem == want, str(o.Subsystem))
    check('subsystem version 4.00', (o.MajorSubsystemVersion, o.MinorSubsystemVersion) == (4, 0),
          '%d.%d' % (o.MajorSubsystemVersion, o.MinorSubsystemVersion))
    check('OS version 4.00', (o.MajorOperatingSystemVersion, o.MinorOperatingSystemVersion) == (4, 0),
          '%d.%d' % (o.MajorOperatingSystemVersion, o.MinorOperatingSystemVersion))
    reloc = o.DATA_DIRECTORY[5].Size
    check('relocations present', not f.Characteristics & 1 and reloc > 0, 'stripped=%d size=%d' % (f.Characteristics & 1, reloc))
    zero = ['%s' % s.Name.rstrip(b'\0').decode() for s in pe.sections
            if s.Name.rstrip(b'\0') == b'.bss' or s.Characteristics & 0x80 or s.Misc_VirtualSize > s.SizeOfRawData]
    check('no .bss', not zero, 'zero-filled: ' + ','.join(zero) if zero else '')
    text = next((s for s in pe.sections if s.Name.rstrip(b'\0') == b'.text'), None)
    check('entry point inside .text', text is not None and text.VirtualAddress <= o.AddressOfEntryPoint
          < text.VirtualAddress + text.Misc_VirtualSize, hex(o.AddressOfEntryPoint))
    check('checksum non-zero and correct', o.CheckSum != 0 and o.CheckSum == pe.generate_checksum(), hex(o.CheckSum))
    imps = imports(pe)
    allow = a['allow'] or DEFAULT_ALLOW[kind]
    wrong = ['%s!%s' % (d, n) for d, ns in imps.items() for n in ns
             if d not in allow or (allow[d] is not None and n not in allow[d])]
    check('imports only from the allow lists', not wrong, 'not allowed: ' + ' '.join(wrong) if wrong else '')
    have = {n for ns in imps.values() for n in ns}
    check('required imports present', set(a['require']) <= have, 'missing: ' + ' '.join(sorted(set(a['require']) - have)) if set(a['require']) - have else '')
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
    exp = {s.name.decode() for s in getattr(getattr(pe, 'DIRECTORY_ENTRY_EXPORT', None), 'symbols', []) if s.name}
    check('required exports present', set(a['export']) <= exp, 'missing: ' + ' '.join(sorted(set(a['export']) - exp)) if set(a['export']) - exp else '')
    if kind == 'sys':
        asm = subprocess.run(['llvm-objdump', '-d', '--no-show-raw-insn', '-j', '.text', a['file']],
                             capture_output=True, text=True, check=True).stdout
        hits = []
        for line in asm.splitlines():
            m = re.match(r'\s*[0-9a-f]+:\s+(.*)', line)
            if m and (FPU.search(m[1]) or any(re.fullmatch(r'f[a-z0-9]+', t) for t in m[1].split()[:2])):
                hits.append(m[1].strip())
        check('no SSE or x87 in the driver', not hits, '%d, first: %s' % (len(hits), hits[0]) if hits else '')
    libdir = kit_libdir(a['kits'])
    if not libdir:
        print('skipped: kits missing (DDK name check)')
    else:
        unknown = []
        for d, ns in imps.items():
            lib = KIT_LIBS.get(d)
            have = lib_names(os.path.join(libdir, lib)) if lib else set()
            unknown += ['%s!%s' % (d, n) for n in ns if n not in have]
        check('every import is in the ddk40x import libraries', not unknown, 'not in the kit: ' + ' '.join(unknown) if unknown else '')
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
