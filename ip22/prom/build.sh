#!/bin/sh
# usage: build.sh [--order be|le] OUTDIR   Builds the Indy PROM rebuild in the toolchain image and writes ip24prom.elf (big-endian, the
# default) or ip24prom-le.elf into OUTDIR. The little-endian build is the reset path and the NT hand-over only, so it always takes the
# nt-handover feature. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
# FEATURES names cargo features (boot-art, off by default). The target is 32-bit MIPS III (o32), the R4000 family's.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
order=be
if [ "${1:-}" = --order ]; then
  order=${2:-}
  shift 2
fi
case $order in
be) target=mips-r4000-none suffix= ;;
le) target=mipsel-r4000-none suffix=-le FEATURES=nt-handover${FEATURES:+,$FEATURES} ;;
*) echo "usage: build.sh [--order be|le] OUTDIR" >&2; exit 2 ;;
esac
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" env FEATURES="${FEATURES:-}" sh /src/ip22/prom/build.sh --order "$order" "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cp "$tree/targets/$target.json" "$tree/target.json"
cd "$tree"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${FEATURES:+--features "$FEATURES"}
elf=$out/target/target/release/ip24prom
cp "$elf" "$out/ip24prom$suffix.elf"
ls -l "$out/ip24prom$suffix.elf"
