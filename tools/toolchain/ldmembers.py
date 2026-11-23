#!/usr/bin/env python3
"""usage: ldmembers.py OUTDIR ROOTS.txt LIB.rlib...

LINK32 cannot read Rust archives, and no linker here drops unused code. Built with one
codegen unit per function, the rlibs hold one small object per function, so this extracts
them with llvm-ar and keeps the members reachable from the root symbols (one name per line
in ROOTS.txt), writing them to OUTDIR as .obj files. Symbols still undefined are printed,
one per line: the imports a .def must supply.
"""
import os
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # -I drops it
import coff  # noqa: E402


def load_members(rlibs, tmp):
    members = []  # (name, raw, Obj)
    for n, lib in enumerate(rlibs):
        d = os.path.join(tmp, str(n))
        os.makedirs(d)
        subprocess.run(['llvm-ar', 'x', os.path.abspath(lib)], cwd=d, check=True)
        for f in sorted(os.listdir(d)):
            raw = open(os.path.join(d, f), 'rb').read()
            try:
                members.append(('%s-%s' % (os.path.basename(lib).split('-')[0], f), raw, coff.Obj(raw)))
            except (ValueError, struct.error):
                continue  # lib.rmeta and the like
    return members


def main(argv):
    outdir, roots_file, rlibs = argv[0], argv[1], argv[2:]
    roots = [l.strip() for l in open(roots_file) if l.strip()]
    os.makedirs(outdir, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as tmp:
        members = load_members(rlibs, tmp)
        owner = {}
        for k, (_, _, o) in enumerate(members):
            for s in o.defined():
                owner.setdefault(s.name, k)
        picked, order, imports = set(), [], []
        queue = list(reversed(roots))
        while queue:
            name = queue.pop()
            k = owner.get(name)
            if k is None:
                if name not in imports:
                    imports.append(name)
                continue
            if k in picked:
                continue
            picked.add(k)
            order.append(k)
            queue += [s.name for s in members[k][2].undefined()]
        for n, k in enumerate(order):
            name, raw, _ = members[k]
            open(os.path.join(outdir, '%03d-%s.obj' % (n, name)), 'wb').write(coff.normalize(raw))
    print('\n'.join(sorted(imports)))


if __name__ == '__main__':
    main(sys.argv[1:])
