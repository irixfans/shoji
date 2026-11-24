#!/bin/sh
# Runs inside the toolchain image like the drivers' build.sh (scratch dir at /w, kits in /w/kits, the
# repository at /src). Builds /w/out/envtest/autochk.exe, a native program that takes autochk.exe's
# place on a boot-check disk (the session manager runs it at boot).
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/envtest
rm -rf "$OUT"
mkdir -p "$OUT"
ROOT=NtProcessStartup sh $S/tools/toolchain/driver-objs.sh tools/bootcheck/envtest envtest $OUT/build
NT=NtDisplayString,NtTerminateProcess,NtQuerySystemEnvironmentValue,NtSetSystemEnvironmentValue,RtlAdjustPrivilege
{ printf 'NAME ntdll.dll\nEXPORTS\n'; echo $NT | tr , '\n'; } > $OUT/ntdll.def
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ntdll.lib -machine:mips -def:ntdll.def
wine $LINKDIR/LINK32.EXE -out:autochk.exe -machine:mips -subsystem:native,4.00 -base:0x10000 -fixed:no \
  -align:0x1000 -entry:NtProcessStartup -version:4.00 -debug:none build/objs/*.obj ntdll.lib
python3 -I $S/tools/toolchain/fixpe.py autochk.exe
python3 -I $S/tools/toolchain/peinfo.py autochk.exe
