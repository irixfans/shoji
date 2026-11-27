#!/bin/sh
# usage: build.sh BOARD OUTDIR   BOARD is ip27, ip27chain, ip35, ip35chain, ip30, ip22, o2 or o2prom. Builds the NT ARC stage for that machine
# into OUTDIR, in the toolchain image. ip27, ip35, ip30 and o2 give flash-BOARD.bin, a raw image from the reset vector
# (the o2's code starts at 0x4400, after the PROM's env segment, which the stage writes on first boot).
# ip27chain gives layer-ip27.bin, the Origin 200's stage as the chain loader's shim stages it in RAM (entered from the
# boot block in flash, not at the reset vector); FEATURES=,origin2000 as for ip27.
# ip35chain gives layer-ip35.bin, the Origin 300's stage as the shim stages it in the flash tail (the boot block's stub copies it to RAM);
# FEATURES=,fuel builds the Fuel's (with ip35 or ip35chain).
# o2prom gives flash-o2prom.bin, the body of the PROM image's `ntarc` segment (tools/pack/pack.py --append).
# ip22 gives layer-ip22.bin (the little-endian image the PROM's hook enters, at physical 0x20000)
# and stub.elf (the big-endian program the stock PROM loads, from chainload/ip22 with its `ntarc`
# feature), and prom-patch.txt, the hook's load-time patch of the PROM (devarc's, unchanged).
# The build scans the code for instructions the CPU lacks (MIPS IV on the R5000 and R10000, MIPS III
# on the Indy's R4400). FEATURES=,origin2000 builds the Origin 2000; FEATURES=,newport the Indy's
# display node; FEATURES=,trace logs every firmware call. CONTAINER_ENGINE picks podman or a
# wrapper around it; with SHOJI_NATIVE set (the image, CI) it runs in place.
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
    env FEATURES="${FEATURES:-}" sh /src/ntarc/build.sh "$board" "$out"
  exit
fi
cd "$here"
export CARGO_TARGET_DIR=$out/target
tgt=mipsel-ntarc-none
[ "$board" = ip22 ] && tgt=mipsel-ntarc3-none
feat=$board
[ "$board" = ip27chain ] && feat=ip27,chain
[ "$board" = ip35chain ] && feat=ip35,chain
cargo build --release --features "$feat${FEATURES:-}" --target $tgt.json
elf=$out/target/$tgt/release/ntarc-stage
bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
cp "$elf" "$out/ntarc-$board.elf"
if [ "$board" = ip27chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/ntarc-$board.elf" "$out/layer-ip27.bin"
  sh "$here/../devarc/scan-isa.sh" "$bin"/llvm-objdump "$out/ntarc-$board.elf"
  ls -l "$out/layer-ip27.bin"
elif [ "$board" = ip35chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/ntarc-$board.elf" "$out/layer-ip35.bin"
  sh "$here/../devarc/scan-isa.sh" "$bin"/llvm-objdump "$out/ntarc-$board.elf"
  ls -l "$out/layer-ip35.bin"
elif [ "$board" = ip22 ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/ntarc-$board.elf" "$out/layer-ip22.bin"
  sh "$here/../devarc/scan-isa.sh" "$bin"/llvm-objdump "$out/ntarc-$board.elf" mips3
  (cd "$here/../chainload/ip22" && CARGO_TARGET_DIR=$out/stub-target cargo build --release --features ntarc)
  st=$out/stub-target/mips-chainload/release
  cp "$st/stub" "$out/stub.elf"
  "$bin"/llvm-objcopy -O binary --only-section=.text "$st/hook" "$out/hook.bin"
  sh "$here/../chainload/ip22/mkpatch.sh" "$out/hook.bin" > "$out/prom-patch.txt"
  ls -l "$out/layer-ip22.bin" "$out/stub.elf" "$out/prom-patch.txt"
else
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* --only-section=.ramtext "$out/ntarc-$board.elf" "$out/flash-$board.bin"
  sh "$here/../devarc/scan-isa.sh" "$bin"/llvm-objdump "$out/ntarc-$board.elf"
  ls -l "$out/flash-$board.bin"
fi
