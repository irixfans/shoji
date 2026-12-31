#!/bin/sh
# usage: link.sh [--trap-missing]   In the toolchain image with build-image's work directory at /w.
set -eu
sh /src/tools/recomp-crate/count.sh --image ip24 --registers /w/units/rules/registers.rs /w/units/out/rust /w/results.json /w/count
FEATURES=,newport SHOJI_NATIVE=1 sh /src/devarc/build.sh ip22chain /w/arcfw
CARGO_TARGET_DIR=/w/count/target /w/count/tool/release/recomp-link /w/count/mipsel-r4000-none/crate /src/ip22/prom/targets/mipsel-r4000-none.json /w/link \
  --facts /w/facts/software/firmware/ip22/generated/ip24prom-5.3revb10.bin --segment /w/in/ip24prom-5.3revb10.bin \
  --layer /w/arcfw/layer-ip22.bin "$@"
