#!/bin/sh
# Runs inside the toolchain image like drivers/mgras-dll/build.sh. Builds /w/out/mgrasgl.dll, a user-mode OpenGL installable
# client driver for NT 4.0 MIPS (hard-float, imports kernel32, user32 and gdi32 only), and checks its shape. mgrasgl-bench.dll is the same with the test hooks, for the bench checks.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
# the board back end's host tests
sh $S/tools/toolchain/test-host.sh drivers -p mgras-gl
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always"
# every export is a root: ldmembers keeps only what the roots reach
ICD=DrvCopyContext,DrvCreateContext,DrvCreateLayerContext,DrvDeleteContext,DrvDescribeLayerPlane,DrvGetLayerPaletteEntries,DrvGetProcAddress,DrvRealizeLayerPalette,DrvReleaseContext,DrvSetCallbackProcs,DrvSetContext,DrvSetLayerPaletteEntries,DrvShareLists,DrvSwapLayerBuffers,DrvValidateVersion
ROOTS=$(echo $ICD,DllEntryPoint,_RNvCsSpIW33BCx0_7___rustc35___rust_no_alloc_shim_is_unstable_v2,_RNvCsSpIW33BCx0_7___rustc26___rust_alloc_error_handler | tr ',' '\n')
K32=GetProcessHeap,HeapAlloc,HeapFree
U32=WindowFromDC,GetClientRect,ClientToScreen
G32=ExtEscape
sh $S/tools/toolchain/winimp.sh $OUT/impgl kernel32:$K32 user32:$U32 gdi32:$G32
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
# NAME FEATURES: mgrasgl.dll is the ship build; the bench build adds the test hooks
build() {
  ROOT=$ROOTS TARGET=mipsel-nt-user BUILD_STD=core,alloc sh $S/tools/toolchain/driver-objs.sh drivers mgras-gl $OUT/$1-build "$2"
  # LINK32 2.42 ignores -export: here; LIB32 -def makes the .exp object that carries the export table
  { echo "LIBRARY $1"; echo EXPORTS; echo $ICD | tr ',' '\n'; } > $1.def
  wine LIB32.EXE -out:$1.lib -machine:mips -def:$1.def $1-build/objs/*.obj
  wine $LINKDIR/LINK32.EXE -dll -out:$1.dll -machine:mips -subsystem:windows,4.00 -base:0x10000000 -align:0x1000 \
    -entry:DllEntryPoint -version:4.00 -debug:none $1.exp $1-build/objs/*.obj impgl/kernel32.lib impgl/user32.lib impgl/gdi32.lib
  python3 -I $S/tools/toolchain/check-videoport.py $1.dll --subsystem 2 --allow-fp --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
    --allow gdi32.dll:$G32 --require HeapAlloc,ExtEscape,WindowFromDC --export $ICD
}
build mgrasgl ""
build mgrasgl-bench test-hooks
# the hook names are looked up as strings, so a ship build that kept them would show here
if grep -q -a -e glGetOrigamiStats -e glOrigamiHardware mgrasgl.dll; then echo "mgrasgl.dll carries a test hook" >&2; exit 1; fi
grep -q -a glGetOrigamiStats mgrasgl-bench.dll || { echo "mgrasgl-bench.dll lacks glGetOrigamiStats" >&2; exit 1; }
