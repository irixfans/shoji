#!/bin/sh
# usage: winimp.sh OUTDIR DLL:NAME,NAME... ...   Inside the toolchain image: makes OUTDIR/DLL.lib import libraries for
# user-mode Win32 images from a list of names, as the kernel drivers do (the kit's own .lib files lay their
# import entries out wrongly under linker 2.42; see docs/research/spike-rust-nt-driver.md). Run LIB32 from OUTDIR.
set -eu
out=$1; shift
mkdir -p "$out"
cd "$out"
export WINEPATH=$(winepath -w /w/kits/win32sdk35/MSTOOLS/BIN/I386)
for spec in "$@"; do
  dll=${spec%%:*}
  { echo "NAME $dll.dll"; echo EXPORTS; echo "${spec#*:}" | tr ',' '\n'; } > "$dll.def"
  wine LIB32.EXE -out:"$dll.lib" -machine:mips -def:"$dll.def"
done
