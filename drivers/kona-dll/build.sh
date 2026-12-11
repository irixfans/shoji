#!/bin/sh
# Runs inside the toolchain image like drivers/kona/build.sh. Builds /w/out/kona.dll, the display driver DLL
# for stock win32k.sys (the ship build: it answers no test escape), /w/out/kona-bench.dll (with the test escapes) and /w/out/kona-punt.dll
# (every call written from the mirror, with the test escapes), and checks their shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
export RUSTFLAGS="-Zcross-crate-inline-threshold=always"
export ROOT=DrvEnableDriver
cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)

# what the DLL may import: the engine calls it makes, nothing else
ALLOWED=EngAllocMem,EngFreeMem,EngDeviceIoControl,EngQueryPerformanceCounter,EngQueryPerformanceFrequency,EngCreateBitmap,EngCreateDeviceSurface,EngAssociateSurface,EngDeleteSurface,EngLockSurface,EngUnlockSurface,EngCreatePalette,EngDeletePalette,PALOBJ_cGetColors,EngBitBlt,EngCopyBits,EngTextOut,EngStrokePath,EngFillPath,EngPaint,PATHOBJ_vGetBounds,CLIPOBJ_cEnumStart,CLIPOBJ_bEnum,STROBJ_vEnumStart,STROBJ_bEnum,EngCreateWnd,WNDOBJ_vSetConsumer

# user32 faults in csrss without the display driver's RCDATA 1 resource (see mkdisplayres.py)
python3 -I $S/tools/toolchain/mkdisplayres.py kona.res
wine CVTRES.EXE -r -mips -o kona-rsrc.obj kona.res

build() { # NAME FEATURES
  sh $S/tools/toolchain/driver-objs.sh drivers kona-dll $OUT/$1-build "$2"
  wine LIB32.EXE -out:win32k.lib -machine:mips -def:winddi.def
  wine $LINKDIR/LINK32.EXE -dll -out:$1.dll -machine:mips -subsystem:native,4.00 -base:0x62200000 \
    -align:0x1000 -entry:DrvEnableDriver -export:DrvEnableDriver -version:4.00 -debug:none $1-build/objs/*.obj kona-rsrc.obj win32k.lib
  python3 -I $S/tools/toolchain/check-videoport.py $1.dll --allow-sd --allow win32k.sys:$ALLOWED --require EngCreateBitmap
}
build kona ""
build kona-bench test-hooks
build kona-punt punt,test-hooks
# the feature must change the image, or the bench checks would read a build that answers nothing
if cmp -s kona.dll kona-bench.dll; then echo "kona-bench.dll equals the ship build" >&2; exit 1; fi
