#!/bin/sh
# usage: build.sh [--order be|le] [--features LIST] OUTDIR   Builds the IP30 PROM rebuild in the toolchain image and writes ip30prom.elf
# (big-endian, the default) or ip30prom-le.elf into OUTDIR. The little-endian build is the reset path and the NT hand-over only, so it
# always takes the nt-handover feature. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it
# runs in place. The targets are the IP27 rebuild's (MIPS IV, n64).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
order=be
features=
while [ $# -gt 1 ]; do
  case $1 in
  --order) order=${2:-}; shift 2 ;;
  --features) features=${2:-}; shift 2 ;;
  *) break ;;
  esac
done
case $order in
be) target=mips64-r10000-none suffix= ;;
le) target=mips64el-r10000-none suffix=-le features=nt-handover${features:+,$features} ;;
*) echo "usage: build.sh [--order be|le] [--features LIST] OUTDIR" >&2; exit 2 ;;
esac
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/ip30/prom/build.sh --order "$order" ${features:+--features "$features"} "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy. The V12's install (feature vpro) takes
# the crates beside it, so the copy keeps the checkout's layout.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree/ip30"
cp -r "$here" "$tree/ip30/prom"
cp -r "$root/crates" "$tree/crates"
cp "$root/ip27/prom/targets/$target.json" "$tree/ip30/prom/target.json"
cd "$tree/ip30/prom"
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${features:+--features "$features"}
elf=$out/target/target/release/ip30prom
cp "$elf" "$out/ip30prom$suffix.elf"
ls -l "$out/ip30prom$suffix.elf"
