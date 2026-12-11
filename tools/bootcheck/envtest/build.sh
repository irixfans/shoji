#!/bin/sh
# Runs inside the toolchain image like the drivers' build.sh (scratch dir at /w, kits in /w/kits, the repository at /src).
# Builds /w/out/envtest/envtest.exe, a Win32 console program for NT 4.0 MIPS that imports kernel32 and ntdll only.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/envtest
rm -rf "$OUT"
mkdir -p "$OUT"
cd "$OUT"
export ROOT=start
sh $S/tools/toolchain/driver-objs.sh tools/bootcheck/envtest envtest "$OUT/build"
K32=ExitProcess,GetStdHandle,WriteFile
NT=NtQuerySystemEnvironmentValue,NtSetSystemEnvironmentValue,RtlAdjustPrivilege
sh $S/tools/toolchain/winimp.sh "$OUT/imp" kernel32:$K32 ntdll:$NT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:envtest.exe -machine:mips -subsystem:console,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 build/objs/*.obj imp/kernel32.lib imp/ntdll.lib
python3 -I $S/tools/toolchain/check-videoport.py envtest.exe --subsystem 3 --fixed --allow kernel32.dll:$K32 --allow ntdll.dll:$NT \
  --require ExitProcess,WriteFile,NtSetSystemEnvironmentValue
