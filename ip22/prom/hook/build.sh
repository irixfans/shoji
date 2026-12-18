#!/bin/sh
# usage: HOOK_AT=0xOFFSET PRINTF_AT=0xADDRESS build.sh OUTDIR   Builds the os_type hook in the toolchain image and writes ip24hook.elf into OUTDIR.
# HOOK_AT and PRINTF_AT are what `tools/pack/ip22dual.py hook-env` prints. CONTAINER_ENGINE picks podman or a wrapper around it; with
# SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$(dirname "$here")")")
: "${HOOK_AT:?the hook's flash offset: tools/pack/ip22dual.py hook-env}"
: "${PRINTF_AT:?the PROM printf's RAM address: tools/pack/ip22dual.py hook-env}"
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" env HOOK_AT="$HOOK_AT" PRINTF_AT="$PRINTF_AT" sh /src/ip22/prom/hook/build.sh "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy. The check is src/ostype.rs's, shared with the little-endian half.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree/ip22/prom/hook" "$tree/ip22/prom/src"
cp -r "$here"/. "$tree/ip22/prom/hook"/
cp "$here"/../src/ostype.rs "$tree/ip22/prom/src/"
cp "$here"/../targets/mips-r4000-none.json "$tree/ip22/prom/hook/target.json"
cd "$tree/ip22/prom/hook"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec
elf=$out/target/target/release/ip24hook
cp "$elf" "$out/ip24hook.elf"
ls -l "$out/ip24hook.elf"
