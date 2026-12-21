#!/bin/sh
# usage: build.sh [--order be|le] [--layout free|sgi] [--features LIST] OUTDIR   Builds the IP27 PROM rebuild in the toolchain image and writes ip27prom.elf
# (big-endian, the default) or ip27prom-le.elf into OUTDIR: the free layout, which tools/pack/freelink.py lays over the payload.
# --layout sgi links every function at SGI's address instead (ip27prom-sgi.elf, ip27prom-sgi-le.elf), kept for reference and for the
# little-endian scenario checks, which the free layout cannot run yet. CONTAINER_ENGINE picks podman or a wrapper around it;
# with SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$here")")
order=be
layout=free
features=
while [ $# -gt 1 ]; do
  case $1 in
  --order) order=${2:-}; shift 2 ;;
  --layout) layout=${2:-}; shift 2 ;;
  --features) features=${2:-}; shift 2 ;;
  *) break ;;
  esac
done
case $layout in free | sgi) ;; *) echo "usage: build.sh [--order be|le] [--layout free|sgi] [--features LIST] OUTDIR" >&2; exit 2 ;; esac
case $order in
be) target=mips64-r10000-none suffix= ;;
le) target=mips64el-r10000-none suffix=-le ;;
*) echo "usage: build.sh [--order be|le] [--layout free|sgi] [--features LIST] OUTDIR" >&2; exit 2 ;;
esac
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$root/tools/toolchain/ctr" "$w" sh /src/ip27/prom/build.sh --order "$order" --layout "$layout" ${features:+--features "$features"} "$out"
  exit
fi
# The checkout is read-only in the image; cargo wants to write the lock file, so build a copy.
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/. "$tree"/
# SGI's instruction sequences move big-endian values; the little-endian build reverses them (the source stays SGI's).
if [ "$order" = le ]; then
  set --
  set -- --jumps "$tree/data.txt"
  [ "$layout" = free ] && set -- "$@" --cfg free_link
  for f in $(echo "$features" | tr , ' '); do set -- "$@" --cfg "feature=$f"; done
  python3 -I "$root/tools/pack/leasm.py" "$@" "$tree/src"
fi
cd "$tree"
export CARGO_TARGET_DIR=$out/target
if [ "$order" = le ] && [ "$layout" = sgi ]; then
  # Some little-endian functions outgrow SGI's spans, so keep the output when sections overlap. The free link must not.
  build() { cargo rustc --release --target "targets/$target.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${features:+--features "$features"} --bin ip27prom -- -Clink-arg=--noinhibit-exec; }
else
  build() { cargo build --release --target "targets/$target.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec ${features:+--features "$features"}; }
fi
elf=$out/target/$target/release/ip27prom
# Pass one measures the overflow functions in the flash tail; pass two links each in the free flash
# ovf_layout.py chose for it (the tail alone is too small once every package has rebuilt its functions).
# The free link: pass one measures every section, freelink.py layout places them (SGI's data stays put, the pinned set
# stays at SGI's offsets), pass two links them there. The image itself needs the user's payload (freelink.py image).
if [ "$layout" = free ]; then
  export PROM_LAYOUT=free
  rm -f free-layout.txt
  build
  python3 -I "$root/tools/pack/freelink.py" layout ip27 "$elf" free-layout.txt
  cp free-layout.txt "$out/free-layout.txt"
  build
  python3 -I "$here/tools/check_frameless.py" "$elf"
  cp "$elf" "$out/ip27prom$suffix.elf"
  ls -l "$out/ip27prom$suffix.elf"
  exit 0
fi
rm -f ovf-layout.txt
build
if python3 -I -c 'import sys; sys.exit(0 if b".text.ovf." in open(sys.argv[1], "rb").read() else 1)' "$elf" 2>/dev/null; then
  python3 -I "$here/tools/ovf_layout.py" "$elf" functions.txt ovf-layout.txt
  build
fi
python3 -I "$here/tools/check_frameless.py" "$elf"
cp "$elf" "$out/ip27prom-sgi$suffix.elf"
ls -l "$out/ip27prom-sgi$suffix.elf"
