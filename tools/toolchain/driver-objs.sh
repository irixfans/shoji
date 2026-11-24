#!/bin/sh
# usage: [ROOT=SYMBOL] driver-objs.sh PORT PACKAGE OUTDIR [FEATURES]   Runs in the toolchain image like build-hal.sh: builds a
# driver crate and every crate it depends on to COFF objects, one function per object, then keeps
# the members reachable from ROOT (default DriverEntry) in OUTDIR/objs/*.obj for LINK32. The unresolved symbols
# are left in OUTDIR/imports.txt. PORT is the workspace directory holding PACKAGE; FEATURES are
# PACKAGE's cargo features to enable.
set -eu
port=$1 pkg=$2 out=$3 feat=${4:-}
T=/src/tools/toolchain
export CARGO_TARGET_DIR=/w/target-nt-$pkg CARGO_PROFILE_RELEASE_CODEGEN_UNITS=10000
rm -rf "$CARGO_TARGET_DIR/mipsel-nt-coff" "$out/objs"
mkdir -p "$out/objs"
(cd /src/$port && cargo rustc -p "$pkg" ${feat:+--features "$feat"} --release --target $T/mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj)
echo "${ROOT:-DriverEntry}" > "$out/roots.txt"
python3 -I $T/ldmembers.py "$out/objs" "$out/roots.txt" \
  $(ls "$CARGO_TARGET_DIR"/mipsel-nt-coff/release/build/*/*/out/lib*.rlib) > "$out/imports.txt"
