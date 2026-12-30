#!/bin/sh
# usage: test-host.sh PORT [cargo test args]   Runs a port's host unit tests in the toolchain
# image: /src is the shoji checkout (read-only), /w the work directory. The logic crates run on
# the build host's own target.
set -eu
port=$1; shift
src=${SHOJI_SRC:-/src} w=${SHOJI_W:-/w}
. $src/tools/toolchain/shared-target.sh
shared_target $w/target-host "$src/$port/Cargo.lock" debug ""
# copied only once this build holds the target's lock, so the files are newer than any earlier build's output in it
rm -rf $w/t $w/crates
cp -r --sparse=always $src/crates $w/crates
mkdir $w/t
# no .git (a worktree's dangles once it is removed), no scratch or build output; an NFS checkout hides holes from cp
for f in "$src/$port"/* "$src/$port"/.[!.]*; do
  case ${f##*/} in .git | .scratch | target | out) continue ;; esac
  [ ! -e "$f" ] || cp -r --sparse=always "$f" $w/t/
done
cd $w/t
exec cargo test "$@"
