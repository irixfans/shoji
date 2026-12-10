#!/bin/sh
# Runs inside the toolchain image like drivers/audioglue/build.sh, which builds the other chips' audio DLLs. Builds /w/out/ice1724.dll,
# the user-mode audio DLL for NT 4.0 MIPS (imports kernel32, advapi32 and winmm), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
chip=ice1724
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always"
EXP=DriverProc,auxMessage,mxdMessage,widMessage,wodMessage
# SGIAUDIO_FEATURES=trace builds the version that logs every message to D:\sgiaudio.log
K32=CloseHandle,CreateEventW,CreateFileW,CreateIoCompletionPort,CreateThread,DeviceIoControl,GetLastError,GetOverlappedResult,GetProcessHeap,GetQueuedCompletionStatus,HeapAlloc,HeapFree,InterlockedDecrement,InterlockedIncrement,ReadFile,Sleep,WriteFile
A32=CloseServiceHandle,CreateServiceW,DeleteService,OpenSCManagerW,OpenServiceW
WM=DriverCallback
case "${SGIAUDIO_FEATURES:-}" in *trace*) K32=$K32,CreateFileA,SetFilePointer ;; esac
sh $S/tools/toolchain/winimp.sh $OUT/imp$chip kernel32:$K32 advapi32:$A32 winmm:$WM
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
# the three older audio DLLs sit at 0x10000000, 0x10100000 and 0x10200000
base=0x10300000
ROOT=$(echo $EXP,DllEntryPoint | tr "," "\n") TARGET=mipsel-nt-user sh $S/tools/toolchain/driver-objs.sh drivers $chip-dll $OUT/$chip-dll-build ${SGIAUDIO_FEATURES:-}
# LINK32 2.42 ignores -export: here; LIB32 -def makes the .exp object that carries the export table
{ echo "LIBRARY $chip"; echo EXPORTS; echo $EXP | tr ',' '\n'; } > $chip.def
wine LIB32.EXE -out:$chip.lib -machine:mips -def:$chip.def $chip-dll-build/objs/*.obj
wine $LINKDIR/LINK32.EXE -dll -out:$chip.dll -machine:mips -subsystem:windows,4.00 -base:$base -align:0x1000 \
  -entry:DllEntryPoint -version:4.00 -debug:none $chip.exp $chip-dll-build/objs/*.obj imp$chip/kernel32.lib imp$chip/advapi32.lib imp$chip/winmm.lib
python3 -I $S/tools/toolchain/check-videoport.py $chip.dll --subsystem 2 --allow-fp --allow kernel32.dll:$K32 --allow advapi32.dll:$A32 --allow winmm.dll:$WM \
  --require CreateFileW,DeviceIoControl,CreateIoCompletionPort,DriverCallback --export $EXP
