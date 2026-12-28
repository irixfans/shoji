#!/bin/sh
# usage: build.sh [--order be|le] [--image b10|reve] OUTDIR   Builds the Indy PROM rebuild in the toolchain image and writes ip24prom.elf (big-endian, the
# default) or ip24prom-le.elf into OUTDIR. The little-endian build is the reset path and the NT hand-over only, so it always takes the
# nt-handover feature. CONTAINER_ENGINE picks podman or a wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
# --image reve builds the IP22 5.3 Rev E functions, generated from the image IP22PROM_PAYLOAD names, into ip24prom-reve.elf (big-endian only).
# The little-endian half of the one-image flash (tools/pack/ip22dual.py) is `LE_AT=0x20000 LE_ROOM=0x8800 FEATURES=dual-image build.sh --order le`
# (`ip22dual.py le-env` prints the pair): linked at that flash offset, and the Newport tables are read as the big-endian half keeps them.
# FEATURES names cargo features (boot-art, off by default). The target is 32-bit MIPS III (o32), the R4000 family's.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
order=be
image=b10
while [ $# -gt 1 ]; do
  case $1 in
  --order) order=${2:-} ;;
  --image) image=${2:-} ;;
  *) break ;;
  esac
  shift 2
done
case $image in
b10) ;;
reve) [ "$order" = be ] && [ -n "${IP22PROM_PAYLOAD:-}" ] || { echo "build.sh: --image reve needs --order be and IP22PROM_PAYLOAD" >&2; exit 2; } ;;
*) echo "usage: build.sh [--order be|le] [--image b10|reve] OUTDIR" >&2; exit 2 ;;
esac
case $order in
be) target=mips-r4000-none suffix= ;;
le) target=mipsel-r4000-none suffix=-le FEATURES=nt-handover${FEATURES:+,$FEATURES} ;;
*) echo "usage: build.sh [--order be|le] [--image b10|reve] OUTDIR" >&2; exit 2 ;;
esac
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  mounts="-v $out:$out"
  [ "$image" = reve ] && mounts="$mounts -v $IP22PROM_PAYLOAD:/ip22prom.bin:ro -e IP22PROM_PAYLOAD=/ip22prom.bin"
  CTR_MOUNTS="$mounts" "$root/tools/toolchain/ctr" "$w" env FEATURES="${FEATURES:-}" LE_AT="${LE_AT:-}" LE_ROOM="${LE_ROOM:-}" sh /src/ip22/prom/build.sh --order "$order" --image "$image" "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cp "$tree/targets/$target.json" "$tree/target.json"
cd "$tree"
if [ "$image" = reve ]; then
  modules=$tree/src
  python3 -I "$here/tools/genrebuild.py" "$IP22PROM_PAYLOAD" "$tree/functions-reve.txt" "$modules/pk_reve.rs"
  FEATURES=rev-e${FEATURES:+,$FEATURES}
  suffix=-reve
fi
export CARGO_TARGET_DIR=$out/target
cargo build --release --target target.json -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${FEATURES:+--features "$FEATURES"}
elf=$out/target/target/release/ip24prom
cp "$elf" "$out/ip24prom$suffix.elf"
ls -l "$out/ip24prom$suffix.elf"
