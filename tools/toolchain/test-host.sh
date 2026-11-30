#!/bin/sh
# usage: test-host.sh PORT [cargo test args]   Runs a port's host unit tests in the toolchain
# image: /src is the shoji checkout (read-only), /w the work directory. The logic crates run on
# the build host's own target.
set -eu
port=$1; shift
src=${SHOJI_SRC:-/src} w=${SHOJI_W:-/w}
rm -rf $w/t $w/crates
cp -r $src/crates $w/crates
cp -r $src/$port $w/t
# a worktree's .git file dangles once the worktree is removed, and the work dir can then not be released
rm -rf $w/t/.git
cd $w/t
. $src/tools/toolchain/shared-target.sh
shared_target $w/target-host "$src/$port/Cargo.lock" debug ""
exec cargo test "$@"
