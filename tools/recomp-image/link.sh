#!/bin/sh
# usage: link.sh ip24|ip32 [--big-endian] [--trap-missing]   In the toolchain image with build-image's work directory at /w.
set -eu
image=$1
shift
order=mipsel
if [ "${1:-}" = --big-endian ]; then
  order=mips
  shift
fi
case $image in ip24) crate=ip24 ;; ip32) crate=o2 ;; *) echo "link.sh: ip24 or ip32" >&2; exit 2 ;; esac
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
