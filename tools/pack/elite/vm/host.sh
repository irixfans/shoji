#!/bin/sh
# usage: SHOJI_WORK=DIR host.sh OUTDIR   Builds the host runner (OUTDIR/elite_run) in the toolchain image, which
# `test_elite.py` compares with Unicorn. With SHOJI_NATIVE set it runs in place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$(dirname "$(dirname "$(dirname "$here")")")")
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  [ -n "${SHOJI_WORK:-}" ] || { echo "host.sh: set SHOJI_WORK to a scratch directory" >&2; exit 2; }
  mkdir -p "$SHOJI_WORK"
  CTR_MOUNTS="-v $out:$out -e SHOJI_NATIVE=1" "$root/tools/toolchain/ctr" "$SHOJI_WORK" sh /src/tools/pack/elite/vm/host.sh "$out"
  exit
fi
tree=$out/tree
rm -rf "$tree"
mkdir -p "$tree"
cp -r "$here"/Cargo.toml "$here"/Cargo.lock "$here"/src "$tree"/
cd "$tree"
export CARGO_TARGET_DIR=$out/target
cargo build --release --bin elite_run
cp "$out/target/release/elite_run" "$out/elite_run"
