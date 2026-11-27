#!/usr/bin/env python3
"""usage: surfacegen.py REF_HAL.dll HALLIB.nm OUT.tsv   One row per export of REF_HAL: name, ordinal, decorated name from the import library ('-' if absent), code|data."""
import re, sys, pefile
ref, nm, out = sys.argv[1:4]
pe = pefile.PE(ref, fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
code = [(s.VirtualAddress, s.VirtualAddress + max(s.Misc_VirtualSize, s.SizeOfRawData)) for s in pe.sections if s.Characteristics & 0x20000000]
syms = {}
for l in open(nm):
    m = re.match(r'[0-9a-f]+ T (\S+)', l.strip())
    if m and not m.group(1).startswith('__imp_'):
        syms[re.sub(r'@\d+$', '', m.group(1)).lstrip('_@')] = m.group(1)
rows, miss = [], []
for s in sorted(pe.DIRECTORY_ENTRY_EXPORT.symbols, key=lambda s: s.ordinal):
    n = s.name.decode()
    kind = 'code' if any(a <= s.address < b for a, b in code) else 'data'
    dec = syms.get(n, '-')
    if dec == '-' and kind == 'code':
        miss.append(n)
    rows.append('%s\t%d\t%s\t%s' % (n, s.ordinal, dec, kind))
open(out, 'w').write('\n'.join(rows) + '\n')
print(ref.split('/')[-1], len(rows), 'exports; no import-library entry for', miss)
