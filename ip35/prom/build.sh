#!/bin/sh
# usage: build.sh [--order be|le] [--layout sgi|free] [--features LIST] OUTDIR   Builds the IP35 PROM rebuild in the toolchain image and writes ip35prom.elf
# (big-endian, the default) or ip35prom-le.elf into OUTDIR. CONTAINER_ENGINE picks podman or a wrapper around it;
# with SHOJI_NATIVE set (the image, CI) it runs in place. The targets are the IP27 rebuild's: both PROMs are
# MIPS IV, n64, in either byte order.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
order=be
layout=sgi
features=
while [ $# -gt 1 ]; do
  case $1 in
  --order) order=${2:-}; shift 2 ;;
  --layout) layout=${2:-}; shift 2 ;;
  --features) features=${2:-}; shift 2 ;;
  *) break ;;
  esac
done
case $layout in sgi | free) ;; *) echo "usage: build.sh [--order be|le] [--layout sgi|free] [--features LIST] OUTDIR" >&2; exit 2 ;; esac
case $order in
be) json=mips64-r10000-none tname=target suffix= ;;
le) json=mips64el-r10000-none tname=target-le suffix=-le ;;
*) echo "usage: build.sh [--order be|le] [--layout sgi|free] [--features LIST] OUTDIR" >&2; exit 2 ;;
esac
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/ip35/prom/build.sh --order "$order" --layout "$layout" ${features:+--features "$features"} "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
cp "$root/ip27/prom/targets/$json.json" "$tree/$tname.json"
# SGI's instruction sequences move big-endian values; the little-endian build reverses them (the source stays SGI's).
if [ "$order" = le ]; then
  set --
  [ "$layout" = free ] && set -- --cfg free_link
  for f in $(echo "$features" | tr , ' '); do set -- "$@" --cfg "feature=$f"; done
  python3 -I "$root/tools/pack/leasm.py" "$@" "$tree/src"
fi
cd "$tree"
export CARGO_TARGET_DIR=$out/target
if [ "$order" = le ] && [ "$layout" = sgi ]; then
  # Some little-endian functions outgrow SGI's spans, so keep the output when sections overlap. The free link must not.
  build() { cargo rustc --release --target "$tname.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${features:+--features "$features"} --bin ip35prom -- -Clink-arg=--noinhibit-exec; }
else
  build() { cargo build --release --target "$tname.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${features:+--features "$features"}; }
fi
elf=$out/target/$tname/release/ip35prom
# Pass one measures the overflow functions past the payload; pass two links each into the hole inside the payload
# that ovf_layout.py chose for it (IP27's tool, with the IP35 copy end).
# The free link: pass one measures every section, freelink.py layout places them (SGI's data stays put, the pinned set
# stays at SGI's offsets), pass two links them there. The image itself needs the user's payload (freelink.py image).
if [ "$layout" = free ]; then
  export PROM_LAYOUT=free
  rm -f free-layout.txt
  build
  python3 -I "$root/tools/pack/freelink.py" layout ip35 "$elf" free-layout.txt
  cp free-layout.txt "$out/free-layout.txt"
  build
  cp "$elf" "$out/ip35prom$suffix-free.elf"
  ls -l "$out/ip35prom$suffix-free.elf"
  exit 0
fi
rm -f ovf-layout.txt
build
if python3 -I -c 'import sys; sys.exit(0 if b".text.ovf." in open(sys.argv[1], "rb").read() else 1)' "$elf" 2>/dev/null; then
  python3 -I "$root/ip27/prom/tools/ovf_layout.py" --port ip35 "$elf" functions.txt ovf-layout.txt
  build
fi
cp "$elf" "$out/ip35prom$suffix.elf"
ls -l "$out/ip35prom$suffix.elf"
