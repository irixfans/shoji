#!/bin/sh
# usage: link.sh ip24|ip27|io6|ip30|ip32|ip35 [--big-endian] [--trap-missing]   In the toolchain image with build-image's work directory at /w.
set -eu
image=$1
shift
order=mipsel
if [ "${1:-}" = --big-endian ]; then
  order=mips
  shift
fi
case $image in ip24 | ip27 | io6 | ip30 | ip35) crate=$image ;; ip32) crate=o2 ;; *) echo "link.sh: ip24, ip27, io6, ip30, ip32 or ip35" >&2; exit 2 ;; esac
sh /src/tools/recomp-crate/count.sh --image "$crate" --registers /w/units/rules/registers.rs /w/units/out/rust /w/results.json /w/count
link=/w/count/tool/release/recomp-link
export CARGO_TARGET_DIR=/w/count/target

# devarc's layers and the O2's seeded boot variables only mean something little-endian
if [ "$image" = ip24 ]; then
  if [ $order = mipsel ]; then
    FEATURES=,newport SHOJI_NATIVE=1 sh /src/devarc/build.sh ip22chain /w/arcfw
    set -- --layer /w/arcfw/layer-ip22.bin "$@"
  fi
  exec "$link" /w/count/$order-r4000-none/crate /src/ip22/prom/targets/$order-r4000-none.json /w/link \
    --facts /w/facts/software/firmware/ip22/generated/ip24prom-5.3revb10.bin --segment /w/in/ip24prom-5.3revb10.bin "$@"
fi

if [ "$image" != ip32 ]; then
  [ $order = mips ] || { echo "link.sh: $image is only built big-endian" >&2; exit 2; }
  # the base I/O monitor's segment is compressed in its card image, the CPU PROM's is the flash itself
  case $image in
  ip27) segment=ip27prom facts=ip27/generated/ip27prom-6.156.img ;;
  io6) segment=io6prom facts=ip27/generated/io6prom-6.156.img ;;
  ip30) segment=image facts=ip30/generated/ip30prom-4.17.bin ;;
  ip35) segment=ip35prom facts=ip35/generated/ip35prom-6.210.img ;;
  esac
  "$link" /w/count/mips64-r10000-none/crate /src/ip27/prom/targets/mips64-r10000-none.json /w/link \
    --facts /w/facts/software/firmware/$facts \
    --segment /w/units/base/unpack/segments/$segment.bin "$@"
  if [ "$image" = io6 ]; then
    for mark in "" -with-traps; do
      [ ! -f /w/link/monitor$mark.bin ] ||
        python3 -I /src/tools/pack/baseio.py card-embed /w/in/io6prom-6.156.img /w/link/monitor$mark.bin /w/link/prom$mark.bin
    done
  fi
  exit
fi

# the flash's other segments are ours
for c in sloader post1 version; do SHOJI_NATIVE=1 sh /src/ip32/toolchain/build.sh $c $order-r5000-none /w/rom/$c; done
if [ $order = mipsel ]; then
  FEATURES= SHOJI_NATIVE=1 sh /src/devarc/build.sh o2prom /w/arcfw
  set -- --env console=g --env AutoLoad=Yes --append arcfw=/w/arcfw/flash-o2prom.bin "$@"
fi
# the pipeline's unpack of the user's image holds the firmware segment
exec "$link" /w/count/$order-r5000-none/crate /src/ip32/targets/$order-r5000-none.json /w/link /src/ip32/prom/layout.json \
  --facts /w/facts/software/firmware/ip32/generated/ip32prom-4.18.image --segment /w/units/base/unpack/segments/firmware.bin \
  --replace sloader=/w/rom/sloader/sloader.bin --replace post1=/w/rom/post1/post1.bin --replace version=/w/rom/version/version.bin "$@"
