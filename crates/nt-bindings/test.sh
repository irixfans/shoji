#!/bin/sh
# usage: test.sh   Run in the kits image with the checkout at /src and the kits at /w/kits (see README.md):
# TOOLCHAIN_IMAGE=localhost/shoji-kits tools/toolchain/ctr W sh -c 'ln -sfn /opt/nt/kits /w/kits; sh /src/crates/nt-bindings/test.sh'
# Checks the kernel file-call layouts against the DDK headers under clang, then runs the crate's host tests.
set -eu
src=${SHOJI_SRC:-/src} w=${SHOJI_W:-/w}
k=$w/kits
rm -rf $w/farm
sh $src/crates/nt-bindings/farm.sh $k/ddk40x/ddk $w/farm $k/vc40x/MSDEV/INCLUDE
for triple in mipsel-unknown-linux-gnu mipsel-pc-windows-msvc; do
  clang -target $triple -mcpu=mips3 -fsyntax-only -fms-extensions -fms-compatibility -fshort-wchar \
    -Wno-everything -D_MIPS_=1 -D_M_MRX000=4000 -DWIN32 -D_WIN32 -D__unaligned= -DSTRICT \
    -D_InterlockedIncrement=ddk_II -D_InterlockedDecrement=ddk_ID -D_InterlockedExchange=ddk_IX \
    -D_InterlockedExchangeAdd=ddk_IXA -D_InterlockedCompareExchange=ddk_ICX \
    -I$w/farm/inc -I$w/farm/crt $src/crates/nt-bindings/layout-probe.c
  echo "layout-probe.c: $triple ok"
done
# a workspace of its own: a Cargo.toml in $w itself would capture the spike crates built there
rm -rf $w/nb
mkdir $w/nb
cp -r $src/crates $w/nb/crates
cp $src/Cargo.toml $src/Cargo.lock $w/nb/
cd $w/nb
NT_DDK_FARM=$w/farm CARGO_TARGET_DIR=$w/target-nb cargo test -p nt-bindings --features kernel
