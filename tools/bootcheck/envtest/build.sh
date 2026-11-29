#!/bin/sh
# Runs inside the toolchain image like the drivers' build.sh (scratch dir at /w, kits in /w/kits, the
# repository at /src). Builds /w/out/envtest/autochk.exe, a native program that takes autochk.exe's
# place on a boot-check disk (the session manager runs it at boot), and osmode.exe, the same crate with its `osmode` feature.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/envtest
rm -rf "$OUT"
mkdir -p "$OUT"
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
# NAME IMPORTS [FEATURE]: the crate built with the feature, linked as NAME.exe against an ntdll.lib of just IMPORTS
# (the import hints are the lib's positions, so autochk.exe stays as the Indy check has always had it)
program() {
  { printf 'NAME ntdll.dll\nEXPORTS\n'; echo $2 | tr , '\n'; } > $1.def
  wine LIB32.EXE -out:$1.lib -machine:mips -def:$1.def
  ROOT=NtProcessStartup sh $S/tools/toolchain/driver-objs.sh tools/bootcheck/envtest envtest $OUT/build-$1 ${3:-}
  wine $LINKDIR/LINK32.EXE -out:$1.exe -machine:mips -subsystem:native,4.00 -base:0x10000 -fixed:no \
    -align:0x1000 -entry:NtProcessStartup -version:4.00 -debug:none build-$1/objs/*.obj $1.lib
  python3 -I $S/tools/toolchain/fixpe.py $1.exe
  python3 -I $S/tools/toolchain/peinfo.py $1.exe
}
NT=NtDisplayString,NtTerminateProcess,NtQuerySystemEnvironmentValue,NtSetSystemEnvironmentValue,RtlAdjustPrivilege
program autochk $NT
program osmode $NT,NtCreateFile,NtClose,NtShutdownSystem osmode
