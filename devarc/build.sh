#!/bin/sh
# usage: build.sh BOARD OUTDIR   BOARD is o2, ip27 or ip22. Builds the loader
# into OUTDIR, in the toolchain image, then scans the code for instructions
# outside MIPS IV (MIPS III for ip22: the Indy's R4400 lacks movz, movn, pref). The o2 and ip27 boards give flash-BOARD.bin, a raw image from
# the reset vector. The ip22 board gives layer-ip22.bin (the RAM image), stub.elf
# (the big-endian program SGI's PROM loads) and prom-patch.txt (the reset-path
# patch and hook). CONTAINER_ENGINE picks podman or a wrapper around it; with
# SHOJI_NATIVE set (the image, CI) it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
board=$1
out=$2
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  CTR_MOUNTS="-v $out:$out" "$here/../tools/toolchain/ctr" "$w" \
    env FEATURES="${FEATURES:-}" sh /src/devarc/build.sh "$board" "$out"
  exit
fi
cd "$here"
export CARGO_TARGET_DIR=$out/target
tgt=mipsel-devarc-none
[ "$board" = ip22 ] && tgt=mipsel-devarc3-none
cargo build --release --features "$board${FEATURES:-}" --target $tgt.json
elf=$out/target/$tgt/release/devarc
bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
if [ "$board" = ip22 ]; then
  cp "$elf" "$out/layer-ip22.elf"
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/layer-ip22.elf" "$out/layer-ip22.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/layer-ip22.elf" mips3
  (cd "$here/../chainload/ip22" && cargo build --release)
  st=$out/target/mips-chainload/release
  cp $st/stub "$out/stub.elf"
  "$bin"/llvm-objcopy -O binary --only-section=.text $st/hook "$out/hook.bin"
  sh "$here/../chainload/ip22/mkpatch.sh" "$out/hook.bin" > "$out/prom-patch.txt"
  ls -l "$out/stub.elf" "$out/hook.bin" "$out/prom-patch.txt"
else
  cp "$elf" "$out/flash-$board.elf"
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/flash-$board.elf" "$out/flash-$board.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/flash-$board.elf"
fi
ls -l "$out"/flash-$board.bin "$out"/layer-$board.bin 2>/dev/null || true
