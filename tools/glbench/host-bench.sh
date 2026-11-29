#!/bin/sh
# usage: tools/toolchain/ctr WORK sh /src/tools/glbench/host-bench.sh [bench args]
# Runs gl-core's host bench in the toolchain image (release profile, the build host's own target).
set -eu
rm -rf /w/t /w/crates
cp -r /src/crates /w/crates
cp -r /src/crates/gl-core /w/t
cd /w/t
CARGO_TARGET_DIR=/w/target-host exec cargo bench --bench raster -- "$@"
