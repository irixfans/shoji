#!/bin/sh
# usage: test.sh [cargo test args]   Runs the tool's host tests in the toolchain image (tools/toolchain/ctr W sh /src/tools/odsy-modes/test.sh).
# The tool reaches the crates by ../../crates, so it is copied to /w/tools/odsy-modes beside /w/crates.
set -eu
src=${SHOJI_SRC:-/src} w=${SHOJI_W:-/w}
rm -rf $w/crates $w/tools
mkdir -p $w/tools
cp -r $src/crates $w/crates
cp -r $src/tools/odsy-modes $w/tools/odsy-modes
cd $w/tools/odsy-modes
. $src/tools/toolchain/shared-target.sh
shared_target $w/target-host "$src/tools/odsy-modes/Cargo.lock" debug ""
exec cargo test "$@"
