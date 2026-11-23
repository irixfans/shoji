#!/bin/sh
# usage: build.sh BOARD OUTDIR   BOARD is o2, ip27 or ip22. Builds the loader
# into OUTDIR, in the toolchain image, then scans the code for instructions
# outside MIPS IV (MIPS III for ip22: the Indy's R4400 lacks movz, movn, pref). The o2 and ip27 boards give flash-BOARD.bin, a raw image from
# the reset vector. The ip22 board gives layer-ip22.bin (the RAM image), stub.elf
# (the big-endian program SGI's PROM loads) and prom-patch.txt (the reset-path
# patch and hook). CONTAINER_ENGINE picks podman or a wrapper around it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
board=$1
out=$2
engine=${CONTAINER_ENGINE:-podman}
mkdir -p "$out"
$engine build --memory 8g -t localhost/shoji-rust-fw -f "$here/Containerfile" "$here" >/dev/null
$engine run --rm --memory 8g --userns=keep-id -e HOME=/tmp -e CARGO_HOME=/tmp/cargo \
  -v "$here":/src -v "$out":/out -e CARGO_TARGET_DIR=/out/target -e BOARD="$board" -e FEATURES="${FEATURES:-}" -w /src \
  localhost/shoji-rust-fw sh -eu -c '
    tgt=mipsel-devarc-none
    [ "$BOARD" = ip22 ] && tgt=mipsel-devarc3-none
    cargo build --release --features "$BOARD$FEATURES" --target $tgt.json
    elf=/out/target/$tgt/release/devarc
    bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
    if [ "$BOARD" = ip22 ]; then
      cp "$elf" /out/layer-ip22.elf
      "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* /out/layer-ip22.elf /out/layer-ip22.bin
      sh /src/scan-isa.sh "$bin"/llvm-objdump /out/layer-ip22.elf mips3
      (cd /src/stub && cargo build --release)
      st=/out/target/mips-devarc-stub/release
      cp $st/stub /out/stub.elf
      "$bin"/llvm-objcopy -O binary --only-section=.text $st/hook /out/hook.bin
      sh /src/stub/mkpatch.sh /out/hook.bin > /out/prom-patch.txt
      ls -l /out/stub.elf /out/hook.bin /out/prom-patch.txt
    else
      cp "$elf" /out/flash-$BOARD.elf
      "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* /out/flash-$BOARD.elf /out/flash-$BOARD.bin
      sh /src/scan-isa.sh "$bin"/llvm-objdump /out/flash-$BOARD.elf
    fi
  '
ls -l "$out"/flash-$board.bin "$out"/layer-$board.bin 2>/dev/null || true
