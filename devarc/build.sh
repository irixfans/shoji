#!/bin/sh
# usage: build.sh BOARD OUTDIR   Builds devarc for one machine in the toolchain image, then scans the code for instructions
# outside MIPS IV (MIPS III for ip22: the Indy's R4400 lacks movz, movn, pref). BOARD is one of:
#   ip27, ip35, ip30, o2   flash-BOARD.bin, a raw image from the reset vector (devarc-BOARD.elf is the ELF)
#   ip27chain, ip35chain, ip30chain, ip22chain   layer-ip27.bin, layer-ip35.bin, layer-ip30.bin or layer-ip22.bin, the RAM image the chain
#                          loader's shim or the little-endian PROM's hand-over stages
#   ip22                   layer-ip22.bin (the RAM image), stub.elf (the big-endian program SGI's PROM loads) and prom-patch.txt
#                          (the reset-path patch and hook), and prom-patch-indigo2.txt, the same patch for the Indigo2's PROM
#   o2prom                 flash-o2prom.bin, the O2 PROM's ARC segment, linked for RAM
# FEATURES adds Cargo features, with a leading comma (for example FEATURES=,ramdisk; ip22 with FEATURES=,indigo2 builds the Indigo2's stub, patch and name). CONTAINER_ENGINE picks podman or a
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
    env FEATURES="${FEATURES:-}" sh /src/devarc/build.sh "$board" "$out"
  exit
fi
cd "$here"
export CARGO_TARGET_DIR=$out/target
tgt=mipsel-devarc-none
[ "$board" = ip22 ] && tgt=mipsel-devarc3-none
[ "$board" = ip22chain ] && tgt=mipsel-devarc3-none
feat=$board
[ "$board" = ip27chain ] && feat=ip27,chain
[ "$board" = ip30chain ] && feat=ip30,chain
[ "$board" = ip22chain ] && feat=ip22,chain
if [ "$board" = ip35chain ]; then
  # every IP35 board shares the 6.210 flash layout, so every stage image carries the way back to IRIX
  feat=ip35,chain,irix
  export DEVARC_MAP=$out/devarc.map
fi
cargo build --release --features "$feat${FEATURES:-}" --target $tgt.json
elf=$out/target/$tgt/release/devarc
bin=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
cp "$elf" "$out/devarc-$board.elf"
if [ "$board" = ip27chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/devarc-$board.elf" "$out/layer-ip27.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf"
  ls -l "$out/layer-ip27.bin"
elif [ "$board" = ip30chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/devarc-$board.elf" "$out/layer-ip30.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf"
  ls -l "$out/layer-ip30.bin"
elif [ "$board" = ip22chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/devarc-$board.elf" "$out/layer-ip22.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf" mips3
  ls -l "$out/layer-ip22.bin"
elif [ "$board" = ip35chain ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/devarc-$board.elf" "$out/layer-ip35.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf"
  # NT calls the way back to IRIX after it has taken the stage's temporary pages
  [ -z "${DEVARC_MAP:-}" ] || python3 -I "$here/check-switch.py" "$out/devarc-$board.elf" "$DEVARC_MAP"
  ls -l "$out/layer-ip35.bin"
elif [ "$board" = ip22 ]; then
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* "$out/devarc-$board.elf" "$out/layer-ip22.bin"
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf" mips3
  stubfeat=""; board22=
  case "${FEATURES:-}" in *ramdisk*) stubfeat=ramdisk ;; esac
  # the Indigo2's PROM has its flip routine elsewhere: the stub and the hook are built for it
  case ",${FEATURES:-}," in *,indigo2,*) stubfeat=${stubfeat:+$stubfeat,}indigo2 board22=indigo2 ;; esac
  (cd "$here/../chainload/ip22" && CARGO_TARGET_DIR=$out/stub-target cargo build --release ${stubfeat:+--features $stubfeat})
  st=$out/stub-target/mips-chainload/release
  cp "$st/stub" "$out/stub.elf"
  "$bin"/llvm-objcopy -O binary --only-section=.text "$st/hook" "$out/hook.bin"
  sh "$here/../chainload/ip22/mkpatch.sh" "$out/hook.bin" $board22 > "$out/prom-patch.txt"
  # the Indigo2's PROM has its flip routine elsewhere: its hook and patch, for the host test
  (cd "$here/../chainload/ip22" && CARGO_TARGET_DIR=$out/target-indigo2 cargo build --release --bin hook --features indigo2)
  "$bin"/llvm-objcopy -O binary --only-section=.text $out/target-indigo2/mips-chainload/release/hook "$out/hook-indigo2.bin"
  sh "$here/../chainload/ip22/mkpatch.sh" "$out/hook-indigo2.bin" indigo2 > "$out/prom-patch-indigo2.txt"
  ls -l "$out/layer-ip22.bin" "$out/stub.elf" "$out/prom-patch.txt"
else
  "$bin"/llvm-objcopy -O binary --only-section=.text* --only-section=.rodata* --only-section=.ramtext "$out/devarc-$board.elf" "$out/flash-$board.bin"
  # QEMU's IP27 node flash reads a little-endian CPU each doubleword unchanged (see flash-lane.py)
  if [ "$board" = ip27 ]; then
    python3 "$here/flash-lane.py" "$out/flash-$board.bin"
    python3 -I "$here/check-ramtext.py" "$out/devarc-$board.elf" "$out/flash-$board.bin"
  fi
  sh "$here/scan-isa.sh" "$bin"/llvm-objdump "$out/devarc-$board.elf"
  ls -l "$out/flash-$board.bin"
fi
