#!/bin/sh
# usage: build-hal-x86.sh xp-sp3|w2k-sp4|xp64-sp2   Runs in the toolchain image: /src is the shoji checkout (ro), /w the
# work directory with the kits (extract.sh: wdk71 ddk03 xpsp3 w2ksp4 xp64sp2). Builds a do-nothing HAL that exports
# the stock HAL's surface into /w/out/visws-TARGET/HAL.dll with clang and lld-link, and runs the structure checks on it.
# The surface read from the stock HAL must equal the committed visws/surface/TARGET.tsv.
set -eu
t=$1
T=/src/tools/toolchain
K=/w/kits
case $t in
xp-sp3)   stock=$K/xpsp3;   ref=halacpi.dll; libs=$K/wdk71/i386;     arch=x86; subsys=5.01 ;;
w2k-sp4)  stock=$K/w2ksp4;  ref=halacpi.dll; libs=$K/ddk03/w2k/i386; arch=x86; subsys=5.00 ;;
xp64-sp2) stock=$K/xp64sp2; ref=hal.dll;     libs=$K/wdk71/amd64;    arch=x64; subsys=5.02 ;;
*) echo "build-hal-x86: unknown target $t" >&2; exit 2 ;;
esac
out=/w/out/visws-$t
rm -rf "$out"; mkdir -p "$out"; cd "$out"
base=$(python3 -I -c "import pefile;print(hex(pefile.PE('$stock/$ref',fast_load=True).OPTIONAL_HEADER.ImageBase))")
llvm-nm "$libs/hal.lib" > nm.txt
python3 -I $T/hal-x86/surfacegen.py "$stock/$ref" nm.txt surface.tsv
diff -u /src/visws/surface/$t.tsv surface.tsv
python3 -I $T/hal-x86/mkhal.py surface.tsv . $( [ $arch = x64 ] && echo x64 )
if [ $arch = x64 ]; then cpu=x86_64; entry=HalEntry; more=/highentropyva:no; else cpu=i686; entry=HalEntry@12; more="/safeseh:no /largeaddressaware"; fi
clang -target $cpu-pc-windows-msvc -c stubs.s -o stubs.obj
clang -target $cpu-pc-windows-msvc -O2 -c $T/hal-x86/entry.c -o entry.obj
# 128-byte alignment is what the stock XP HALs use; lld warns that it is below a page
lld-link /nodefaultlib /dll /machine:$arch /subsystem:native,$subsys /base:$base /entry:$entry /def:hal.def \
  /out:HAL.dll /release /brepro /debug:none /merge:.rdata=.text /dynamicbase:no /nxcompat:no /version:$subsys \
  /align:128 /filealign:128 $more stubs.obj entry.obj "$libs/ntoskrnl.lib" 2>&1 | grep -v 'warning: /align' || true
python3 -I $T/check-hal-x86.py HAL.dll "$stock" $ref
