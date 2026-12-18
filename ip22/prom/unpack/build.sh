#!/bin/sh
# usage: UNPACK_AT=0xOFFSET build.sh OUTDIR   Builds the unpacker in the toolchain image and writes ip24unpack.elf into OUTDIR.
# UNPACK_AT is the flash offset of its descriptor (`tools/pack/ip22dual.py unpack-at`). CONTAINER_ENGINE picks podman or a wrapper
# around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$(dirname "$here")")")
: "${UNPACK_AT:?the unpacker's flash offset: tools/pack/ip22dual.py unpack-at}"
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" env UNPACK_AT="$UNPACK_AT" sh /src/ip22/prom/unpack/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy. The decoder is the IP27 unpacker's.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree/ip22/prom/unpack" "$tree/ip27/prom/unpack/src"
cp -r "$here"/. "$tree/ip22/prom/unpack"/
cp "$here"/../../../ip27/prom/unpack/src/lzma.rs "$tree/ip27/prom/unpack/src/"
cp "$here"/../targets/mips-r4000-none.json "$tree/ip22/prom/unpack/target.json"
cd "$tree/ip22/prom/unpack"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec
elf=$out/target/target/release/ip24unpack
cp "$elf" "$out/ip24unpack.elf"
ls -l "$out/ip24unpack.elf"
