#!/bin/sh
# usage: test-host.sh PORT [cargo test args]   Runs a port's host unit tests in the toolchain
# image: /src is the shoji checkout (read-only), /w the work directory. The logic crates run on
# the build host's own target.
set -eu
port=$1; shift
rm -rf /w/t /w/crates
cp -r /src/crates /w/crates
cp -r /src/$port /w/t
cd /w/t
CARGO_TARGET_DIR=/w/target-host exec cargo test "$@"
