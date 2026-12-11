#!/usr/bin/env python3
"""What a build left, from its cargo --message-format=json messages on stdin.
usage: cargo-outputs.py rlibs TARGET_DIR/TRIPLE   the rlibs under TARGET_DIR/TRIPLE the build used, sorted, one per line
       cargo-outputs.py defs DIR                  copies the .def files its build scripts wrote into DIR
A target kept between builds also holds rlibs of other features and older sources, which a glob of its build directory would hand to
ldmembers.py. And a build script's files outside OUT_DIR (nt-bindings' import definitions) are not redone when cargo finds the script's
output fresh, so the build scripts write them into OUT_DIR, which cargo keeps with the unit, and the build copies them from there."""
import json
import os
import shutil
import sys


def messages(lines, reason):
    for line in lines:
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if isinstance(message, dict) and message.get("reason") == reason:
            yield message


def rlibs(lines, prefix):
    prefixes = tuple({p.rstrip("/") + "/" for p in (prefix, os.path.realpath(prefix))})  # cargo may print a linked target's real path
    found = set()
    for message in messages(lines, "compiler-artifact"):
        found.update(f for f in message.get("filenames", []) if f.endswith(".rlib") and f.startswith(prefixes))
    return sorted(found)


def defs(lines, dest):
    """The .def files copied into dest, as their names."""
    copied = set()
    for message in messages(lines, "build-script-executed"):
        out = message.get("out_dir", "")
        for name in sorted(os.listdir(out)) if os.path.isdir(out) else []:
            if name.endswith(".def"):
                os.makedirs(dest, exist_ok=True)
                shutil.copyfile(os.path.join(out, name), os.path.join(dest, name))
                copied.add(name)
    return sorted(copied)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("rlibs", "defs"):
        sys.exit(__doc__)
    print("\n".join((rlibs if sys.argv[1] == "rlibs" else defs)(sys.stdin, sys.argv[2])))
