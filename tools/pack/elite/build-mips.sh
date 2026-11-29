#!/bin/sh
# usage: build-mips.sh WORK_DIR   Builds cm.c as a freestanding MIPS IV (o32) decoder in the toolchain image, both byte orders,
# both presets, at -Os and -Oz, into WORK_DIR/elite/<order>-p<preset>-<opt>/cm.{o,bin} with the symbol offset in cm.entry.
# Then reports each build's code and read-only data sizes.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$1
mkdir -p "$work"
work=$(cd "$work" && pwd)
exec "$here/../../toolchain/ctr" "$work" sh -c '
set -eu
src=/src/tools/pack/elite/cm.c
for order in mips mipsel; do for p in 0 1; do for opt in Os O2; do
  d=/w/elite/$order-p$p-$opt; mkdir -p $d
  clang --target=$order-unknown-none -march=mips4 -mabi=32 -msoft-float -mno-abicalls -fno-pic -fno-builtin -ffreestanding \
    -$opt -fno-unwind-tables -fno-asynchronous-unwind-tables -DCM_DECODER -DPRESET=$p -c $src -o $d/cm.o
  ld.lld -static -nostdlib -Ttext=0x81000000 -e cm_decode -z norelro --no-rosegment -o $d/cm.elf $d/cm.o
  llvm-objcopy -O binary $d/cm.elf $d/cm.bin
  nm $d/cm.elf | grep " cm_decode$" | cut -d" " -f1 > $d/cm.entry
  nm $d/cm.elf | grep -c " U " > $d/cm.undef || true
  echo "$order p$p $opt: $(llvm-size -A $d/cm.o | grep -E "^\.(text|rodata)" | tr -s " " | cut -d" " -f1,2 | tr "\n" " ") bin=$(wc -c < $d/cm.bin)"
done; done; done'
