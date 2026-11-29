#!/bin/sh
# usage: build.sh OUT   builds decode/ for the O2's big-endian target in the toolchain image: OUT/elitedec.elf and .bin
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
# the crate's directory is mounted writable so cargo can make its lock file; the rest of the checkout stays read-only
CTR_MOUNTS="-v $here/decode:/src/tools/pack/elite/decode" "$root/tools/toolchain/ctr" "$out" sh -c '
  cd /src/tools/pack/elite/decode && CARGO_TARGET_DIR=/w/target cargo build --profile firmware --target /src/ip32/targets/mips-r5000-none.json \
    -Zbuild-std=core,compiler_builtins -Zjson-target-spec &&
  cp /w/target/mips-r5000-none/firmware/elitedec /w/elitedec.elf &&
  "$(rustc --print sysroot)"/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy -O binary /w/elitedec.elf /w/elitedec.bin'
ls -l "$out/elitedec.bin"
