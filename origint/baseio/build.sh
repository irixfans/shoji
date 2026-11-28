#!/bin/sh
# usage: build.sh OUTDIR   Builds the base I/O PROM rebuild in the toolchain image and writes io6prom.elf into OUTDIR.
# CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/origint/baseio/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree/targets"
cp -r "$here"/. "$tree"/
cp "$here"/../prom/targets/mips64-r10000-none.json "$tree/targets"/
cd "$tree"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target targets/mips64-r10000-none.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec
elf=$out/target/mips64-r10000-none/release/io6prom
cp "$elf" "$out/io6prom.elf"
ls -l "$out/io6prom.elf"
