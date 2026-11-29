#!/bin/sh
# usage: SHOJI_WORK=DIR build.sh OUTDIR [mips64|mips64el]...   Builds the interpreter's size binary for the PROM target of each
# byte order in the toolchain image and prints the size of its code. With SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$(dirname "$(dirname "$here")")")")
out=$1
shift
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  [ -n "${SHOJI_WORK:-}" ] || { echo "build.sh: set SHOJI_WORK to a scratch directory" >&2; exit 2; }
  mkdir -p "$SHOJI_WORK"
  CTR_MOUNTS="-v $out:$out -e SHOJI_NATIVE=1 -e OPT=${OPT:-}" "$root/tools/toolchain/ctr" "$SHOJI_WORK" sh /src/tools/pack/elite/vm/build.sh "$out" "$@"
  exit
fi
[ $# -gt 0 ] || set -- mips64 mips64el
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/Cargo.toml "$here"/link.ld "$here"/link-run.ld "$here"/src "$here"/targets "$tree"/
cp "$here"/../../../../ip27/prom/targets/mips64-r10000-none.json "$tree/targets/"
cd "$tree"
[ -z "${OPT:-}" ] || export CARGO_PROFILE_RELEASE_OPT_LEVEL=$OPT
sysroot=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
for arch in "$@"; do
  RUSTFLAGS="-C link-arg=-T$tree/link.ld -C link-arg=--gc-sections" CARGO_TARGET_DIR=$out/target \
    cargo build --release --features size --bin size --target "targets/$arch-r10000-none.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec
  elf=$out/target/$arch-r10000-none/release/size
  echo "== $arch"
  "$sysroot/llvm-size" -A "$elf" | grep -E '^\.(text|rodata|data|bss)'
  # the same binary linked at a kseg0 address, which Unicorn runs without a TLB
  RUSTFLAGS="-C link-arg=-T$tree/link-run.ld -C link-arg=--gc-sections" CARGO_TARGET_DIR=$out/target-run \
    cargo build --release --features size --bin size --target "targets/$arch-r10000-none.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec
done
