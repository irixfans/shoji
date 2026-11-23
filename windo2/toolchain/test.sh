#!/bin/sh
# usage: test.sh CRATE [CARGO TEST ARGS]
# Runs a windo2 crate's host unit tests in the toolchain image.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
repo=$(dirname "$root")
crate=$1
shift
engine=${CONTAINER_ENGINE:-podman}
$engine build --memory 8g -t localhost/shoji-rust-fw -f "$here/Containerfile" "$here" >/dev/null
$engine run --rm --memory 8g --userns=keep-id -e HOME=/tmp -e CARGO_HOME=/tmp/cargo \
  -v "$repo":/src -e CARGO_TARGET_DIR=/tmp/target -w /src/windo2 \
  localhost/shoji-rust-fw cargo test -p "$crate" "$@"
