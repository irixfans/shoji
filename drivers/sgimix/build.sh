#!/bin/sh
# Runs inside the toolchain image like drivers/newport-gl/build.sh. Builds /w/out/sgimix.dll, a user-mode mixer driver for
# NT 4.0 MIPS (imports kernel32 only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always"
EXP=DriverProc,mxdMessage
# SGIMIX_FEATURES=trace builds the version that logs every message to D:\sgimix.log
ROOT=$(echo $EXP,DllEntryPoint | tr "," "\n") TARGET=mipsel-nt-user sh $S/tools/toolchain/driver-objs.sh drivers sgimix $OUT/sgimix-build ${SGIMIX_FEATURES:-}
K32=CloseHandle,CreateFileW,DeviceIoControl
case "${SGIMIX_FEATURES:-}" in *trace*) K32=$K32,CreateFileA,SetFilePointer,WriteFile ;; esac
sh $S/tools/toolchain/winimp.sh $OUT/impmix kernel32:$K32
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
# LINK32 2.42 ignores -export: here; LIB32 -def makes the .exp object that carries the export table
{ echo "LIBRARY sgimix"; echo EXPORTS; echo $EXP | tr ',' '\n'; } > sgimix.def
wine LIB32.EXE -out:sgimix.lib -machine:mips -def:sgimix.def sgimix-build/objs/*.obj
wine $LINKDIR/LINK32.EXE -dll -out:sgimix.dll -machine:mips -subsystem:windows,4.00 -base:0x10000000 -align:0x1000 \
  -entry:DllEntryPoint -version:4.00 -debug:none sgimix.exp sgimix-build/objs/*.obj impmix/kernel32.lib
python3 -I $S/tools/toolchain/check-videoport.py sgimix.dll --subsystem 2 --allow-fp --allow kernel32.dll:$K32 \
  --require CreateFileW,DeviceIoControl --export $EXP
