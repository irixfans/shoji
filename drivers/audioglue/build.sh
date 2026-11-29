#!/bin/sh
# Runs inside the toolchain image like drivers/newport-gl/build.sh. Builds /w/out/maceaud.dll, hal2.dll and rad1.dll, the user-mode audio DLLs
# for NT 4.0 MIPS (imports kernel32, advapi32 and winmm), and checks their shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always"
EXP=DriverProc,auxMessage,mxdMessage,widMessage,wodMessage
# SGIAUDIO_FEATURES=trace builds the versions that log every message to D:\sgiaudio.log
K32=CloseHandle,CreateEventW,CreateFileW,CreateIoCompletionPort,CreateThread,DeviceIoControl,GetFileAttributesW,GetLastError,GetOverlappedResult,GetProcessHeap,GetQueuedCompletionStatus,GetSystemDirectoryW,HeapAlloc,HeapFree,InterlockedDecrement,InterlockedIncrement,ReadFile,Sleep,WriteFile
A32=CloseServiceHandle,CreateServiceW,OpenSCManagerW
WM=DriverCallback
case "${SGIAUDIO_FEATURES:-}" in *trace*) K32=$K32,CreateFileA,SetFilePointer ;; esac
sh $S/tools/toolchain/winimp.sh $OUT/impaudio kernel32:$K32 advapi32:$A32 winmm:$WM
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
base=0x10000000
for chip in maceaud hal2 rad1; do
  ROOT=$(echo $EXP,DllEntryPoint | tr "," "\n") TARGET=mipsel-nt-user sh $S/tools/toolchain/driver-objs.sh drivers $chip-dll $OUT/$chip-dll-build ${SGIAUDIO_FEATURES:-}
  # LINK32 2.42 ignores -export: here; LIB32 -def makes the .exp object that carries the export table
  { echo "LIBRARY $chip"; echo EXPORTS; echo $EXP | tr ',' '\n'; } > $chip.def
  wine LIB32.EXE -out:$chip.lib -machine:mips -def:$chip.def $chip-dll-build/objs/*.obj
  wine $LINKDIR/LINK32.EXE -dll -out:$chip.dll -machine:mips -subsystem:windows,4.00 -base:$base -align:0x1000 \
    -entry:DllEntryPoint -version:4.00 -debug:none $chip.exp $chip-dll-build/objs/*.obj impaudio/kernel32.lib impaudio/advapi32.lib impaudio/winmm.lib
  python3 -I $S/tools/toolchain/check-videoport.py $chip.dll --subsystem 2 --allow-fp --allow kernel32.dll:$K32 --allow advapi32.dll:$A32 --allow winmm.dll:$WM \
    --require CreateFileW,DeviceIoControl,CreateIoCompletionPort,DriverCallback --export $EXP
  base=$(printf '0x%x' $((base + 0x100000)))
done
