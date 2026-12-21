#!/bin/sh
# usage: [FEATURES=indigo2] build.sh OUTDIR   Builds the boot program `OSLoader=nt` names into OUTDIR/nt.elf, in the toolchain image. FEATURES=indigo2
# links the Indigo2's PROM flip routine (the Indy's is the default). CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$here/../../tools/toolchain/ctr" "$w" env FEATURES="${FEATURES:-}" sh /src/chainload/ip22/build.sh "$out"
  exit
fi
cd "$here"
CARGO_TARGET_DIR=$out/target cargo build --release --bin nt ${FEATURES:+--features $FEATURES}
cp "$out/target/mips-chainload/release/nt" "$out/nt.elf"
ls -l "$out/nt.elf"
