#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), SHOJI_RUN_TOOL, M5_QEMU[_R5K].
# usage: bin-build.sh SHOJI_DIR OUTDIR   builds the proof firmware (no boot art)
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
export CONTAINER_ENGINE=${CONTAINER_ENGINE:?set it to a container engine, such as podman}
SHOJI_VARIANT=proof sh "$1/ip32/toolchain/build.sh" firmware mips-r5000-none "$2" 2>&1 | tail -3
