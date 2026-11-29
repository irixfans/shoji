#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU[_R5K].
# usage: bin-build.sh SHOJI_DIR OUTDIR   builds the proof firmware (no boot art) with the user's assets
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
export CONTAINER_ENGINE=${CONTAINER_ENGINE:?Launcher tools/container-engine}
export SHOJI_PROM_FIRMWARE=${M5_RUN}/unpack/segments/firmware.bin
SHOJI_VARIANT=proof sh "$1/ip32/toolchain/build.sh" firmware mips-r5000-none "$2" 2>&1 | tail -3
