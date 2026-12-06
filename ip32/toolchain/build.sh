#!/bin/sh
# usage: build.sh CRATE TARGET OUTDIR [FEATURES]
# Builds a windo2 crate for ip32/targets/TARGET.json in the toolchain image
# and writes CRATE.elf and CRATE.bin (raw, from the reset vector) into OUTDIR.
# FEATURES is a comma-separated cargo feature list. CONTAINER_ENGINE picks podman
# or a wrapper around it. With SHOJI_NATIVE set (the image, CI) it runs in place.
# SHOJI_VARIANT=proof (the default) is the build the comparisons run against stock; ship adds the boot art and os_type.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
crate=$1 target=$2 out=$3 features=${4:-}
case ${SHOJI_VARIANT:-proof} in
  proof) ;;
  # Both byte orders' ship builds draw the art: the cube big-endian, the flag little-endian. The big-endian
  # ship firmware only fits SGI's code chunk at -Oz (-Os overflows it by the cube's code).
  ship) case $crate-$target in
    firmware-mips-*) features=${features:+$features,}boot-art,os-type; SHOJI_FW_OPT=${SHOJI_FW_OPT:-z}; export SHOJI_FW_OPT ;;
    firmware-mipsel*) features=${features:+$features,}boot-art,os-type ;;
  esac ;;
  *) echo "build.sh: SHOJI_VARIANT must be proof or ship" >&2; exit 2 ;;
esac
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  # SHOJI_PROM_FIRMWARE: the user's unpacked stock firmware segment (promkit unpack), for the bitmaps the
  # graphical console copies at build time. Without it the crate builds with those bytes zero.
  mounts="-v $out:$out"
  [ -z "${SHOJI_PROM_FIRMWARE:-}" ] || mounts="$mounts -v $SHOJI_PROM_FIRMWARE:$SHOJI_PROM_FIRMWARE:ro -e SHOJI_PROM_FIRMWARE=$SHOJI_PROM_FIRMWARE"
  # SHOJI_FW_OPT: the firmware's opt-level (s or z) in place of the byte order's default, for measuring both halves alike.
  [ -z "${SHOJI_FW_OPT:-}" ] || mounts="$mounts -e SHOJI_FW_OPT=$SHOJI_FW_OPT"
  # SHOJI_FLASH_SHIFT: the flash offset (hex) of the little-endian loaders in the dual-order image.
  [ -z "${SHOJI_FLASH_SHIFT:-}" ] || mounts="$mounts -e SHOJI_FLASH_SHIFT=$SHOJI_FLASH_SHIFT"
  CTR_MOUNTS="$mounts" "$root/../tools/toolchain/ctr" "$w" \
    sh /src/ip32/toolchain/build.sh "$crate" "$target" "$out" "$features"
  exit
fi
cd "$root"
# A little-endian firmware segment reverses the bytes of every word it moves and does not fit SGI's layout
# at -Os; -Oz does.
case $crate-$target in firmware-mipsel*) export CARGO_PROFILE_FIRMWARE_OPT_LEVEL=z ;; esac
[ -z "${SHOJI_FW_OPT:-}" ] || export CARGO_PROFILE_FIRMWARE_OPT_LEVEL=$SHOJI_FW_OPT
export CARGO_TARGET_DIR=$out/target
cargo build --profile firmware -p "$crate" --target targets/"$target".json ${features:+--features "$features"} \
  -Zbuild-std=core,compiler_builtins -Zjson-target-spec
cp "$out/target/$target/firmware/$crate" "$out/$crate.elf"
"$(rustc --print sysroot)"/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy -O binary "$out/$crate.elf" "$out/$crate.bin"
ls -l "$out/$crate.bin"
