#!/usr/bin/env python3
"""usage: mkimplib-x86.py OUTDIR DLL:NAME[@BYTES],... [DLL:...]

Writes OUTDIR/<dll stem>.lib, an x86 import library for each DLL, from the names and argument
bytes given. NAME@N is stdcall (symbol _NAME@N), a bare NAME is cdecl (_NAME) and @NAME@N is
fastcall. The image imports the undecorated NAME. The libraries come from llvm-dlltool -k:
llvm-lib /def keeps the @N in the import name, which NT would not find. The kit's own libraries
are not used: LINK32 2.42 fumbles them on MIPS and the old DDK format is untested under lld."""
import os
import re
import subprocess
import sys
import tempfile

NAME = re.compile(r'^(@?)([A-Za-z_][A-Za-z0-9_]*)(?:@(\d+))?$')


def parse(spec):
    dll, _, names = spec.partition(':')
    if not dll or not names:
        sys.exit('mkimplib-x86: bad spec %r, want DLL:NAME@BYTES,...' % spec)
    out = []
    for n in names.split(','):
        m = NAME.match(n)
        if not m or (m[1] and m[3] is None):
            sys.exit('mkimplib-x86: bad import %r in %s' % (n, spec))
        out.append(n)
    return dll, out


def write(outdir, dll, names):
    stem = dll.lower().rsplit('.', 1)[0]
    with tempfile.TemporaryDirectory(dir=outdir) as t:
        d = os.path.join(t, stem + '.def')
        with open(d, 'w') as f:
            f.write('LIBRARY %s\nEXPORTS\n%s\n' % (dll, '\n'.join(names)))
        lib = os.path.join(outdir, stem + '.lib')
        subprocess.run(['llvm-dlltool', '-m', 'i386', '-k', '-d', d, '-l', lib], check=True)
    return lib


def main(argv):
    if len(argv) < 2:
        sys.exit(__doc__)
    os.makedirs(argv[0], exist_ok=True)
    libs = {}
    for spec in argv[1:]:
        dll, names = parse(spec)
        libs.setdefault(dll.lower(), []).extend(n for n in names if n not in libs.get(dll.lower(), []))
    for dll, names in libs.items():
        print(write(argv[0], dll, names))


if __name__ == '__main__':
    main(sys.argv[1:])
