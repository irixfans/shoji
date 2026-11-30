#!/bin/bash
# Builds the O2's one-image dual flash (both byte orders, ship builds) into OUT/prom.bin and checks it on the host; no boot.
# usage: ship-image.sh SHOJI_DIR OUT     needs PROM_UNPACK (promkit's unpack of SGI's PROM 4.18)
# PROM_CONSOLE, PROM_AUTOLOAD and PROM_MONITOR seed the image's boot variables (tools/bootcheck/o2prom-image.sh).
# Run it under tools/bootslot/bootslot; it ends with "ship-image: all steps ok" only when the image check passed.
set -eu
repo=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
: "${PROM_UNPACK:?}"
mkdir -p "$out/ctr/home"
export TOOLCHAIN_IMAGE=${TOOLCHAIN_IMAGE:-localhost/shoji-kits}
export CTR_MOUNTS="-v $out:/o"
ctr() { env -u TMPDIR "$repo/tools/toolchain/ctr" "$out/ctr" "$@"; }
. "$repo/tools/bootcheck/o2prom-image.sh"
PROM_DUAL=1 PROM_VARIANT=ship o2prom_image
cat "$out/image-check.log"
sha256sum "$out/prom.bin"
echo "ship-image: all steps ok"
