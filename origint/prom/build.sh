#!/bin/sh
# usage: build.sh OUTDIR   Builds the IP27 PROM rebuild in the toolchain image and writes ip27prom.elf
# into OUTDIR. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image,
# CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/origint/prom/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cd "$tree"
export CARGO_TARGET_DIR=$out/target
build() { cargo build --release --target targets/mips64-r10000-none.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec; }
elf=$out/target/mips64-r10000-none/release/ip27prom
# Pass one measures the overflow functions in the flash tail; pass two links each in the free flash
# ovf_layout.py chose for it (the tail alone is too small once every package has rebuilt its functions).
rm -f ovf-layout.txt
build
if python3 -I -c 'import sys; sys.exit(0 if b".text.ovf." in open(sys.argv[1], "rb").read() else 1)' "$elf" 2>/dev/null; then
  python3 -I "$here/tools/ovf_layout.py" "$elf" functions.txt ovf-layout.txt
  build
fi
python3 -I "$here/tools/check_frameless.py" "$elf"
cp "$elf" "$out/ip27prom.elf"
ls -l "$out/ip27prom.elf"
