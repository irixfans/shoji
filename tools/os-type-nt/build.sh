#!/bin/sh
# Runs inside the toolchain image like the drivers' build.sh (scratch dir at /w, kits in /w/kits, the repository at /src).
# Builds /w/out/os-type-nt/os_type.exe, a Win32 console program for NT 4.0 MIPS that imports kernel32, user32 and ntdll only.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/os-type-nt
rm -rf "$OUT"
mkdir -p "$OUT"
cd "$OUT"
export ROOT=start
sh $S/tools/toolchain/driver-objs.sh tools/os-type-nt os-type-nt "$OUT/build"
K32=ExitProcess,GetCommandLineA,GetStdHandle,ReadFile,WriteFile
U32=ExitWindowsEx
NT=NtQuerySystemEnvironmentValue,NtSetSystemEnvironmentValue,RtlAdjustPrivilege
sh $S/tools/toolchain/winimp.sh "$OUT/imp" kernel32:$K32 user32:$U32 ntdll:$NT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:os_type.exe -machine:mips -subsystem:console,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 build/objs/*.obj imp/kernel32.lib imp/user32.lib imp/ntdll.lib
python3 -I $S/tools/toolchain/check-videoport.py os_type.exe --subsystem 3 --fixed --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow ntdll.dll:$NT --require ExitProcess,WriteFile,NtSetSystemEnvironmentValue,ExitWindowsEx
