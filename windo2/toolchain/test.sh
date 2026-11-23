#!/bin/sh
# usage: test.sh CRATE [CARGO TEST ARGS]
# Runs a windo2 crate's host unit tests in the toolchain image, or in place with SHOJI_NATIVE set.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$(mktemp -d)
  trap 'rm -rf "$w"' EXIT
  "$root/../tools/toolchain/ctr" "$w" sh /src/windo2/toolchain/test.sh "$@"
  exit
fi
crate=$1
shift
cd "$root"
CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/shoji-fw-target} exec cargo test -p "$crate" "$@"
