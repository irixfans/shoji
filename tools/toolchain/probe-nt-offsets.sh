#!/bin/sh
# usage: probe-nt-offsets.sh mipsel|i386   Prints "NAME VALUE" for each NT 4.0 structure offset in
# nt-offsets.c, from the DDK headers parsed by clang (run it in the kits image).
# NT_KITS_DIR is the kits root (default /opt/nt/kits); NT_DDK_ROOT and NT_CRT_INC override the
# DDK tree (ddk40x/payload/ddk or ddk40x/ddk) and the C runtime headers (vc40x/MSDEV/INCLUDE).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
arch=${1:?usage: probe-nt-offsets.sh mipsel|i386}
kits=${NT_KITS_DIR:-/opt/nt/kits}
ddk=${NT_DDK_ROOT:-}
if [ -z "$ddk" ]; then
  for d in "$kits/ddk40x/payload/ddk" "$kits/ddk40x/ddk"; do [ -d "$d/inc" ] && ddk=$d && break; done
fi
[ -d "$ddk/inc" ] || { echo "probe-nt-offsets: no ddk40x headers under $kits" >&2; exit 2; }
crt=${NT_CRT_INC:-$kits/vc40x/MSDEV/INCLUDE}
[ -d "$crt" ] || { echo "probe-nt-offsets: no C runtime headers at $crt" >&2; exit 2; }
case $arch in
  mipsel) args="-target mipsel-pc-windows-msvc -D_MIPS_=1 -D_M_MRX000=4000 -D__unaligned=" ;;
  i386) args="-target i386-pc-windows-msvc -D_X86_=1" ;;
  *) echo "probe-nt-offsets: ARCH is mipsel or i386" >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh "$here/../../crates/nt-bindings/farm.sh" "$ddk" "$work/farm" "$crt"
# On i386 ntddk.h's inline KeGetCurrentProcessorNumber fails to assemble under clang; it is outside
# every layout, so that one error is let through and any other fails the probe.
# shellcheck disable=SC2086
clang $args -fsyntax-only -fms-extensions -fms-compatibility -fshort-wchar -Wno-everything \
  -DWIN32 -D_WIN32 -DSTRICT \
  -D_InterlockedIncrement=ddk_II -D_InterlockedDecrement=ddk_ID -D_InterlockedExchange=ddk_IX \
  -D_InterlockedExchangeAdd=ddk_IXA -D_InterlockedCompareExchange=ddk_ICX \
  -I"$work/farm/inc" -I"$work/farm/crt" -Xclang -ast-print "$here/nt-offsets.c" \
  >"$work/ast.txt" 2>"$work/err.txt" || true
if grep ' error: ' "$work/err.txt" | grep -v "ambiguous operand size for instruction 'movzx'" | grep -q .; then
  grep ' error: ' "$work/err.txt" | head -5 >&2
  exit 1
fi
sed -n 's/^char nt_\([A-Z0-9_]*\)\[\([0-9]*\)\];$/\1 \2/p' "$work/ast.txt" | awk '{ print $1, $2 - 1 }' >"$work/out.txt"
want=$(grep -c '^V(' "$here/nt-offsets.c")
[ "$(wc -l <"$work/out.txt")" -eq "$want" ] || { echo "probe-nt-offsets: expected $want values" >&2; exit 1; }
cat "$work/out.txt"
