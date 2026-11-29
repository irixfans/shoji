#!/bin/sh
# usage: [COUNT_ARGS='--hot 20'] tools/toolchain/ctr WORK sh /src/tools/glbench/mips-count.sh [SCENE...]   (default: the six named scenes)
# Builds tools/glbench/guest for the user-mode target's CPU and ABI (MIPS II, o32, hard float, no odd FP registers) with
# the flags the drivers use (opt-level 2, one function per codegen unit, cross-crate inlining of small functions), counts
# the instructions each scene takes under Unicorn, and checks the frame hashes against the host's: the same bits on MIPS.
set -eu
rm -rf /w/g /w/count-*
mkdir -p /w/g/tools/glbench
# the guest finds gl-core at ../../../crates/gl-core: lay the copy out the same way
cp -r /src/crates /w/g/crates
cp -r /src/tools/glbench/guest /src/tools/glbench/mipsel-none.json /w/g/tools/glbench/
cd /w/g/tools/glbench/guest
export CARGO_TARGET_DIR=/w/target-guest CARGO_PROFILE_RELEASE_CODEGEN_UNITS=10000 RUSTFLAGS="-Zcross-crate-inline-threshold=always -C link-arg=-T/w/g/tools/glbench/guest/link.ld"
cargo build --release --target /w/g/tools/glbench/mipsel-none.json -Zjson-target-spec -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem
[ $# -gt 0 ] || set -- fixed spheres ground blend tiny fill
# one Unicorn process per scene: a heavy scene takes minutes
for s in "$@"; do
  python3 -I /src/tools/glbench/count.py /w/target-guest/mipsel-none/release/glbench-guest --scene $s ${COUNT_ARGS:-} --json /w/count-$s.json > /w/count-$s.txt &
done
wait
for s in "$@"; do cat /w/count-$s.txt; done
