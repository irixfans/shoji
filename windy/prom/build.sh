#!/bin/sh
# usage: build.sh OUTDIR   Builds the Indy PROM rebuild in the toolchain image and writes ip24prom.elf into
# OUTDIR. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs
# in place. FEATURES names cargo features (boot-art, off by default). The target is 32-bit big-endian MIPS III (o32),
# the R4000 family's.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" env FEATURES="${FEATURES:-}" sh /src/windy/prom/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cp "$tree/targets/mips-r4000-none.json" "$tree/target.json"
cd "$tree"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${FEATURES:+--features "$FEATURES"}
elf=$out/target/target/release/ip24prom
cp "$elf" "$out/ip24prom.elf"
ls -l "$out/ip24prom.elf"
