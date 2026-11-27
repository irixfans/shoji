#!/bin/sh
# usage: build.sh OUTDIR   Builds the Origin shim into OUTDIR/shim.elf, in the toolchain image, and scans it for
# instructions outside MIPS IV. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set
# (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$here/../../tools/toolchain/ctr" "$w" sh /src/chainload/ip27/build.sh "$out"
  exit
fi
cd "$here"
CARGO_TARGET_DIR=$out/target cargo build --release
cp "$out/target/mips64-chainload/release/shim" "$out/shim.elf"
bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
SCAN_PAD=1 sh "$here/../../devarc/scan-isa.sh" "$bin"/llvm-objdump "$out/shim.elf"
ls -l "$out/shim.elf"
