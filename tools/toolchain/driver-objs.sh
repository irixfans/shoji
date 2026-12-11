#!/bin/sh
# usage: [ROOT=SYMBOL] driver-objs.sh PORT PACKAGE OUTDIR [FEATURES]   Runs in the toolchain image like build-hal.sh: builds a
# driver crate and every crate it depends on to COFF objects, one function per object, then keeps
# the members reachable from ROOT (default DriverEntry) in OUTDIR/objs/*.obj for LINK32. The unresolved symbols
# are left in OUTDIR/imports.txt. PORT is the workspace directory holding PACKAGE; FEATURES are
# PACKAGE's cargo features to enable. TARGET names the target file (default mipsel-nt-coff, the kernel's soft-float one;
# mipsel-nt-user is the user-mode one with the FPU) and BUILD_STD the crates built from source (default core; an ICD needs core,alloc).
set -eu
port=$1 pkg=$2 out=$3 feat=${4:-}
T=/src/tools/toolchain
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=10000
. $T/shared-target.sh
shared_target /w/target-nt-$pkg "/src/$port/Cargo.lock" release "${TARGET:-mipsel-nt-coff}"
rm -rf "$out/objs"
mkdir -p "$out/objs"
spec=$T/${TARGET:-mipsel-nt-coff}.json
# nt-bindings then writes its .def files into its OUT_DIR, which cargo keeps; they are copied out below
def_dir=${NT_DDK_DEF_DIR:-}; unset NT_DDK_DEF_DIR
(cd /src/$port && cargo rustc -p "$pkg" ${feat:+--features "$feat"} --release --target $spec \
  -Zbuild-std=${BUILD_STD:-core} -Zjson-target-spec --message-format=json-render-diagnostics -- --emit obj > "$out/cargo.json")
[ -z "$def_dir" ] || python3 -I $T/cargo-outputs.py defs "$def_dir" < "$out/cargo.json" > /dev/null
echo "${ROOT:-DriverEntry}" > "$out/roots.txt"
python3 -I $T/ldmembers.py "$out/objs" "$out/roots.txt" \
  $(python3 -I $T/cargo-outputs.py rlibs "$CARGO_TARGET_DIR/${TARGET:-mipsel-nt-coff}" < "$out/cargo.json") > "$out/imports.txt"
rm -f "$out/cargo.json"
