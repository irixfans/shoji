#!/bin/sh
# usage: [FEATURES=a,b] build-hal.sh PORT [hal|smoke]   Runs in the toolchain image: /src is the shoji checkout
# (ro), /w the work directory with the unpacked kits (tools/toolchain/extract.sh) and /w/out for
# results. PORT is the directory of a port (ip32, ip27) holding the cargo workspace, the
# `hal` and `smoke` crates and optionally prebuild.sh, which is sourced before cargo runs.
# rustc writes Microsoft MIPS COFF objects, tools/toolchain adds .pdata, LINK32 under Wine links (linkpad.py pads the image when
# LINK32 gives up placing code at the end of a page).
set -eu
port=$1
what=${2:-hal}
T=/src/tools/toolchain
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
export WINEPATH=$(winepath -w $LINKDIR)
. $T/shared-target.sh
shared_target /w/target "/src/$port/Cargo.lock" release mipsel-nt-coff
export CARGO_HOME=${CARGO_HOME:-/w/cargo-home}
OUT=/w/out/$what
rm -rf "$OUT" /w/b
mkdir -p "$OUT/objs" /w/gen
rm -rf /w/crates
cp -r /src/crates /w/crates
cp -r /src/$port /w/b
[ -f /w/b/prebuild.sh ] && . /w/b/prebuild.sh

cd /w/b
# one codegen unit per function so the rlibs hold one object each, for ldmembers
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=10000
# nt-bindings then writes its .def files into its OUT_DIR, which cargo keeps; they are copied out below
def_dir=${NT_DDK_DEF_DIR:-}; unset NT_DDK_DEF_DIR
cargo rustc -p "$what" ${FEATURES:+--features "$FEATURES"} --release --target $T/mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec --message-format=json-render-diagnostics -- --emit obj > "$OUT/cargo.json"
[ -z "$def_dir" ] || python3 -I $T/cargo-outputs.py defs "$def_dir" < "$OUT/cargo.json" > /dev/null
rlibs=$(python3 -I $T/cargo-outputs.py rlibs "$CARGO_TARGET_DIR/mipsel-nt-coff" < "$OUT/cargo.json")
case $what in
hal) sed -n '3,$s/^ *//p' /w/crates/hal-common/hal.def > "$OUT/roots.txt"
  # exports only this port's HAL has (a driver of the same machine imports them), numbered after the media HALs' 69
  if [ -f /w/b/hal-extra.def ]; then sed 's/^ *//; s/ .*//' /w/b/hal-extra.def >> "$OUT/roots.txt"; fi ;;
smoke) echo DriverEntry > "$OUT/roots.txt" ;;
esac

# LINK32 cannot read Rust archives: pull the members the image needs out of the rlibs
python3 -I $T/ldmembers.py "$OUT/objs" "$OUT/roots.txt" $rlibs > "$OUT/imports.txt"
rm -f "$OUT/cargo.json"
python3 -I $T/mkpdata.py "$OUT/pdata.obj" "$OUT"/objs/*.obj

# import library from a .def (the DDK's .lib files are not usable, see the toolchain notes)
python3 -I $T/exports.py /w/nt4/MIPS/NTOSKRNL.EXE > /w/kernel-exports.txt
python3 -I $T/mkdef.py "$OUT/imports.txt" /w/kernel-exports.txt > "$OUT/ntoskrnl.def"
cd "$OUT"
wine LIB32.EXE -out:ntimports.lib -machine:mips -def:ntoskrnl.def >/dev/null
case $what in
hal)
  cp /w/crates/hal-common/hal.def .
  if [ -f /w/b/hal-extra.def ]; then sed 's/^/    /' /w/b/hal-extra.def >> hal.def; fi
  cd objs && wine LIB32.EXE -out:../hal.lib -machine:mips -def:../hal.def *.obj >/dev/null 2>&1 || true
  cd ..
  python3 -I $T/linkpad.py -- wine $LINKDIR/LINK32.EXE -out:hal.dll -machine:mips -subsystem:native,4.00 -base:0x80010000 \
    -align:0x1000 -dll -entry:HalInitSystem -version:4.00 -debug:none hal.exp @PAD@ objs/*.obj pdata.obj ntimports.lib
  python3 -I $T/fixpe.py hal.dll --dll
  ;;
smoke)
  python3 -I $T/linkpad.py -- wine $LINKDIR/LINK32.EXE -out:smoke.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none @PAD@ objs/*.obj pdata.obj ntimports.lib
  python3 -I $T/fixpe.py smoke.sys
  ;;
esac
ls -l
