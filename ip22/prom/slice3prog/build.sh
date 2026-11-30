#!/bin/sh
# usage: build.sh OUTDIR   Builds the slice 3 test program in the toolchain image and writes slice3prog.elf into OUTDIR.
# With SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$(dirname "$here")")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/ip22/prom/slice3prog/build.sh "$out"
  exit
fi
# The checkout is read-only in the image and the target spec is in the chain loader's directory: build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree/chainload/ip22" "$tree/ip22/prom"
cp "$root/chainload/ip22/mips-chainload.json" "$tree/chainload/ip22/"
cp -r "$here" "$tree/ip22/prom/slice3prog"
cd "$tree/ip22/prom/slice3prog"
CARGO_TARGET_DIR=$out/target cargo build --release
cp "$out/target/mips-chainload/release/slice3prog" "$out/slice3prog.elf"
ls -l "$out/slice3prog.elf"
