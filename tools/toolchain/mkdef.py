#!/usr/bin/env python3
"""usage: mkdef.py UNDEFINED.txt KERNEL_EXPORTS.txt

Writes a .def for ntoskrnl.exe covering the symbols an image leaves undefined. `__imp_X`
names are data imports. A name the kernel does not export is an error: the image would
not load.
"""
import sys

undefined = [l.strip() for l in open(sys.argv[1]) if l.strip()]
exports = {}
for l in open(sys.argv[2]):
    f = l.split()
    if f:
        exports[f[0]] = len(f) > 1
missing = []
lines = []
for n in undefined:
    if n not in exports:
        missing.append(n)
    lines.append('    %s CONSTANT' % n if exports.get(n) else '    %s' % n)
if missing:
    sys.exit('mkdef: not exported by ntoskrnl.exe: ' + ', '.join(missing))
print('NAME ntoskrnl.exe\nEXPORTS')
print('\n'.join(sorted(set(lines))))
