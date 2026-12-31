#!/bin/sh
# Runs inside the toolchain image like drivers/proftest/build.sh. Builds /w/out/pageholes.exe, a user-mode Win32 program for
# NT 4.0 MIPS (subsystem windows, imports from kernel32, user32, advapi32 and ntdll only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
sh $S/tools/toolchain/driver-objs.sh drivers pageholes-app $OUT/pageholes-build
K32=CloseHandle,CreateFileA,ExitProcess,GetCommandLineA,SetEndOfFile,SetFilePointer,Sleep
U32=ExitWindowsEx
A32=RegCloseKey,RegOpenKeyExA,RegSetValueExA
NT=RtlAdjustPrivilege
sh $S/tools/toolchain/winimp.sh $OUT/imppage kernel32:$K32 user32:$U32 advapi32:$A32 ntdll:$NT
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:pageholes.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 pageholes-build/objs/*.obj \
  imppage/kernel32.lib imppage/user32.lib imppage/advapi32.lib imppage/ntdll.lib
python3 -I $S/tools/toolchain/check-videoport.py pageholes.exe --subsystem 2 --fixed --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow advapi32.dll:$A32 --allow ntdll.dll:$NT --require ExitProcess,SetEndOfFile,RegSetValueExA,ExitWindowsEx
