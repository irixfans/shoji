#!/bin/sh
# usage: build.sh CRATE TARGET OUTDIR [FEATURES]
# Builds a windo2 crate for windo2/targets/TARGET.json in the toolchain image
# and writes CRATE.elf and CRATE.bin (raw, from the reset vector) into OUTDIR.
# FEATURES is a comma-separated cargo feature list. CONTAINER_ENGINE picks podman
# or a wrapper around it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
repo=$(dirname "$root")
crate=$1 target=$2 out=$3 features=${4:-}
engine=${CONTAINER_ENGINE:-podman}
mkdir -p "$out"
$engine build --memory 8g -t localhost/shoji-rust-fw -f "$here/Containerfile" "$here" >/dev/null
$engine run --rm --memory 8g --userns=keep-id -e HOME=/tmp -e CARGO_HOME=/tmp/cargo \
  -v "$repo":/src -v "$out":/out -e CARGO_TARGET_DIR=/out/target -e FEATURES="$features" -w /src/windo2 \
  localhost/shoji-rust-fw sh -eu -c '
    cargo build --profile firmware -p '"$crate"' --target targets/'"$target"'.json ${FEATURES:+--features "$FEATURES"} \
      -Zbuild-std=core,compiler_builtins -Zjson-target-spec
    elf=/out/target/'"$target"'/firmware/'"$crate"'
    cp "$elf" /out/'"$crate"'.elf
    sysroot=$(rustc --print sysroot)
    "$sysroot"/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy -O binary /out/'"$crate"'.elf /out/'"$crate"'.bin
  '
ls -l "$out/$crate.bin"
