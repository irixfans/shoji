#!/bin/sh
# Runs inside the toolchain image like drivers/stopdesk/build.sh. Builds /w/out/proftest.exe, a user-mode Win32 program for
# NT 4.0 MIPS (subsystem windows, imports from kernel32, user32, gdi32 and ntdll only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
sh $S/tools/toolchain/driver-objs.sh drivers proftest-app $OUT/proftest-build
K32=CloseHandle,CreateFileA,ExitProcess,FlushFileBuffers,GetCommandLineA,SetThreadAffinityMask,SetThreadPriority,Sleep,WriteFile
U32=GetDC
G32=CreateSolidBrush,GdiFlush,GetDeviceCaps,PatBlt,SelectObject
NT=NtCreateProfile,NtQuerySystemTime,NtSetIntervalProfile,NtStartProfile,NtStopProfile,RtlAdjustPrivilege
sh $S/tools/toolchain/winimp.sh $OUT/impprof kernel32:$K32 user32:$U32 gdi32:$G32 ntdll:$NT
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:proftest.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 proftest-build/objs/*.obj impprof/kernel32.lib impprof/user32.lib impprof/gdi32.lib impprof/ntdll.lib
python3 -I $S/tools/toolchain/check-videoport.py proftest.exe --subsystem 2 --fixed --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow gdi32.dll:$G32 --allow ntdll.dll:$NT --require ExitProcess,WriteFile,PatBlt,NtCreateProfile,NtStartProfile,NtStopProfile
