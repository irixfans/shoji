#!/usr/bin/env python3
"""usage: mkhal.py SURFACE.tsv OUTDIR [x64]   Writes stubs.s (clang) and hal.def for a do-nothing HAL.

SURFACE.tsv: name, ordinal, decorated name from the kit's hal.lib ('-' if absent), code|data.
The four partition routines the import library lacks take their stack size from the stock
HAL's ret N (16, 16, 16, 20)."""
import re, sys
tsv, out = sys.argv[1], sys.argv[2]
x64 = len(sys.argv) > 3 and sys.argv[3] == 'x64'
EXTRA = {'IoAssignDriveLetters': '_IoAssignDriveLetters@16', 'IoReadPartitionTable': '_IoReadPartitionTable@16',
         'IoSetPartitionInformation': '_IoSetPartitionInformation@16', 'IoWritePartitionTable': '_IoWritePartitionTable@20'}
asm = ['.intel_syntax noprefix', '.text']
dfn = ['LIBRARY HAL.dll', 'EXPORTS']
data = []
for l in open(tsv):
    name, ordn, dec, kind = l.rstrip('\n').split('\t')
    if kind == 'data':
        data.append(name)
        dfn.append('    %s @%s DATA' % (name, ordn))
        continue
    if x64:
        dec, pop = name, 0
    else:
        dec = EXTRA.get(name, dec) if dec == '-' else dec
        m = re.match(r'^(@|_)(.+?)(?:@(\d+))?$', dec)
        conv, n = m.group(1), m.group(3)
        # fastcall passes two arguments in registers
        pop = max(0, int(n) - 8) if conv == '@' and n else (int(n) if n else 0)
    asm += ['.globl "%s"' % dec, '.def "%s"; .scl 2; .type 32; .endef' % dec, '"%s":' % dec,
            '    xor eax, eax', '    ret %d' % pop if pop else '    ret']
    dfn.append('    %s @%s' % (name, ordn) if x64 else '    %s="%s" @%s' % (name, dec, ordn))
sym = lambda d: d if x64 else '_' + d
for d in data:
    asm += ['.data', '.globl %s' % sym(d), '.def %s; .scl 2; .type 0; .endef' % sym(d), '.balign 4', '%s:' % sym(d), '    .long 0']
open(out + '/stubs.s', 'w').write('\n'.join(asm) + '\n')
open(out + '/hal.def', 'w').write('\n'.join(dfn) + '\n')
print('stubs', len(dfn) - 2 - len(data), 'data', data)
