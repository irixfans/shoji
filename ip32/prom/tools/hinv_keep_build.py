#!/usr/bin/env python3
"""Build the firmware with every hinv routine kept (the link drops the ones nothing calls), for
firmware/tests/record/hinv_check.py. Works on a copy of the tree, so the checkout is not touched.

    hinv_keep_build.py OUTDIR [FIRMWARE_SEGMENT]   # writes OUTDIR/firmware.{elf,bin,nm}; CONTAINER_ENGINE picks podman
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

path = os.path.join(copy, "ip32/prom/firmware/src/hinv.rs")
body, _, tests = open(path).read().partition("#[cfg(test)]")
names = re.findall(r"(?m)^    pub fn (\w+)\(", body.partition("mod target {")[2])
keep = ('#[cfg(target_arch = "mips")]\n#[used]\n#[unsafe(no_mangle)]\npub static KEEP_HINV: crate::spb_vectors::Vector<%d> = '
        'crate::spb_vectors::Vector([%s]);\n\n' % (len(names), ", ".join("%s as *const ()" % n for n in names)))
open(path, "w").write(body + keep + "#[cfg(test)]" + tests)

env = ["-e", "HOME=/tmp", "-e", "CARGO_HOME=/tmp/cargo", "-e", "CARGO_TARGET_DIR=/out/target"]
mounts = ["-v", copy + ":/src", "-v", out + ":/out"]
if segment:
    mounts += ["-v", segment + ":/stock-firmware.bin:ro"]
    env += ["-e", "SHOJI_PROM_FIRMWARE=/stock-firmware.bin"]
script = ("cargo build --profile firmware -p firmware --target targets/mips-r5000-none.json "
          "-Zbuild-std=core,compiler_builtins -Zjson-target-spec && "
          "cp /out/target/mips-r5000-none/firmware/firmware /out/firmware.elf && "
          "bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin && "
          "$bin/llvm-objcopy -O binary /out/firmware.elf /out/firmware.bin && "
          "$bin/llvm-nm -n /out/firmware.elf > /out/firmware.nm")
subprocess.run([os.environ.get("CONTAINER_ENGINE", os.path.join(repo, "tools", "toolchain", "engine")), "run", "--rm", "--memory", "8g", "--userns=keep-id"]
               + env + mounts + ["-w", "/src/ip32", "localhost/shoji-rust-fw", "sh", "-eu", "-c", script], check=True)
