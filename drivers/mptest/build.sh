#!/bin/sh
# Runs inside the toolchain image like drivers/proftest/build.sh. Builds /w/out/mptest.exe, a user-mode Win32 console
# program for NT 4.0 MIPS (imports from kernel32 and ntdll only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
sh $S/tools/toolchain/driver-objs.sh drivers mptest-app $OUT/mptest-build
K32=CloseHandle,CreateFileA,CreateThread,ExitProcess,FlushFileBuffers,GetCurrentThread,GetSystemInfo,ReadFile,SetFilePointer,SetThreadAffinityMask,SetThreadPriority,Sleep,WaitForSingleObject,WriteFile
NT=NtQuerySystemInformation,NtQuerySystemTime
sh $S/tools/toolchain/winimp.sh $OUT/impmp kernel32:$K32 ntdll:$NT
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:mptest.exe -machine:mips -subsystem:console,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 mptest-build/objs/*.obj impmp/kernel32.lib impmp/ntdll.lib
python3 -I $S/tools/toolchain/check-videoport.py mptest.exe --subsystem 3 --fixed --allow kernel32.dll:$K32 --allow ntdll.dll:$NT \
  --require ExitProcess,CreateThread,SetThreadAffinityMask,NtQuerySystemInformation
