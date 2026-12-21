#!/bin/bash
# Builds the O2 PROM images the boot checks use, one directory each under OUT, and prints their sha256 sums.
# usage: image-variants.sh SHOJI_DIR OUT [VARIANT...]     VARIANT: dual-ship dual-irix dual-proof le-ship (all by default)
# Run it under tools/bootslot/bootslot. Compare two trees' sums with `diff`: the PROM build takes no SGI image as an input,
# so the sums must not change with the environment (see ip32/prom/README.md, "Data from SGI's image").
set -euo pipefail
repo=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
shift 2
variants=${*:-dual-ship dual-irix dual-proof le-ship}
export TOOLCHAIN_IMAGE=${TOOLCHAIN_IMAGE:-localhost/shoji-kits}
for v in $variants; do
  d=$out/$v
  mkdir -p "$d/ctr/home"
  (
    out=$d
    export CTR_MOUNTS="-v $d:/o"
    ctr() { env -u TMPDIR "$repo/tools/toolchain/ctr" "$d/ctr" "$@"; }
    . "$repo/tools/bootcheck/o2prom-image.sh"
    case $v in
      dual-ship) PROM_DUAL=1 PROM_VARIANT=ship o2prom_image ;;
      dual-irix) PROM_DUAL=1 PROM_VARIANT=ship PROM_OS_TYPE=irix PROM_AUTOLOAD=No PROM_BOOT_ENV=irix o2prom_image ;;
      dual-proof) PROM_DUAL=1 PROM_VARIANT=proof o2prom_image ;;
      le-ship) PROM_VARIANT=ship o2prom_image ;;
      *) echo "image-variants: unknown variant $v" >&2; exit 2 ;;
    esac
  )
  (cd "$d" && sha256sum prom.bin devarc/flash-o2prom.bin prom/*/*.bin | sed "s|  |  $v/|")
done | tee "$out/SHA256SUMS"
echo "image-variants: all steps ok"
