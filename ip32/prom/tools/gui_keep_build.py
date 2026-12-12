#!/usr/bin/env python3
"""Build the firmware with every non-generic gui_toolkit function kept (the link drops the ones
nothing calls), for gui_compare.py. Works on a copy of the tree, so the checkout is not touched.

    gui_keep_build.py OUTDIR [FIRMWARE_SEGMENT]     # writes OUTDIR/firmware.elf; CONTAINER_ENGINE picks podman
"""
import os
import re
import shutil
import subprocess
import sys

repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
out = os.path.abspath(sys.argv[1])
segment = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else os.environ.get("SHOJI_PROM_FIRMWARE")
copy = os.path.join(out, "src")
shutil.rmtree(copy, ignore_errors=True)
os.makedirs(copy)
for d in ("ip32", "crates"):
    shutil.copytree(os.path.join(repo, d), os.path.join(copy, d), ignore=shutil.ignore_patterns("target", ".git"))
for f in ("Cargo.toml", "Cargo.lock"):
    if os.path.exists(os.path.join(repo, f)):
        shutil.copy(os.path.join(repo, f), copy)

gui = os.path.join(copy, "ip32/prom/firmware/src/gui_toolkit")
for f in sorted(os.listdir(gui)):
    if not f.endswith(".rs") or f in ("mod.rs", "device.rs"):
        continue
    path = os.path.join(gui, f)
    body, _, tests = open(path).read().partition("#[cfg(test)]")
    body = re.sub(r'(?m)^(\s*)(extern "C" fn |fn )(?!next\b)', r"\1pub \2", body)
    names = [m.group(2) for m in re.finditer(r'(?m)^(\s*)pub (?:extern "C" )?fn (\w+)(<[^>]*>)?\(([^)]*)\)', body)
             if not m.group(3) and "impl " not in m.group(0) and "&mut self" not in m.group(0)]
    keep = ('\n#[cfg(target_arch = "mips")]\n#[used]\n#[unsafe(no_mangle)]\npub static KEEP_%s: crate::spb_vectors::Vector<%d> = '
            'crate::spb_vectors::Vector([%s]);\n' % (f[:-3].upper(), len(names), ", ".join("%s as *const ()" % n for n in names)))
    open(path, "w").write(body + keep + ("#[cfg(test)]" + tests if tests else ""))

env = ["-e", "HOME=/tmp", "-e", "CARGO_HOME=/tmp/cargo", "-e", "CARGO_TARGET_DIR=/out/target"]
mounts = ["-v", copy + ":/src", "-v", out + ":/out"]
if segment:
    mounts += ["-v", segment + ":/stock-firmware.bin:ro"]
    env += ["-e", "SHOJI_PROM_FIRMWARE=/stock-firmware.bin"]
script = ("cargo build --profile firmware -p firmware --target targets/mips-r5000-none.json "
          "-Zbuild-std=core,compiler_builtins -Zjson-target-spec && "
          "cp /out/target/mips-r5000-none/firmware/firmware /out/firmware.elf")
subprocess.run([os.environ.get("CONTAINER_ENGINE", os.path.join(repo, "tools", "toolchain", "engine")), "run", "--rm", "--memory", "8g", "--userns=keep-id"]
               + env + mounts + ["-w", "/src/ip32", "localhost/shoji-rust-fw", "sh", "-eu", "-c", script], check=True)
