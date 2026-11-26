#!/bin/sh
# usage: build.sh OUTDIR   Builds the IP35 PROM rebuild in the toolchain image and writes ip35prom.elf
# into OUTDIR. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image,
# CI) it runs in place. The target is the IP27 rebuild's: both PROMs are big-endian MIPS IV, n64.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/ip35/prom/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cp "$root/origint/prom/targets/mips64-r10000-none.json" "$tree/target.json"
cd "$tree"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec
elf=$out/target/target/release/ip35prom
cp "$elf" "$out/ip35prom.elf"
ls -l "$out/ip35prom.elf"
