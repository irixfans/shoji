#!/bin/sh
# Inside the spike image (uses llvm, clang and lld only
# emit or link MIPS PE/COFF.
cd /w
echo 'int f(void){return 0;}' > probe.c
echo "--- clang -target mipsel-pc-windows-msvc -c"
clang -target mipsel-pc-windows-msvc -c probe.c -o probe.obj 2>&1 | head -3; llvm-readobj --file-headers probe.obj 2>&1 | sed -n "2,3p"
echo "--- clang -target mipsel-unknown-windows-gnu -c"
clang -target mipsel-unknown-windows-gnu -c probe.c -o probe2.obj 2>&1 | head -3; llvm-readobj --file-headers probe2.obj 2>&1 | sed -n "2,3p"
echo "--- lld-link /machine:mips"
lld-link /machine:mips /out:x.exe out/driver.obj 2>&1 | head -3
echo "--- lld-link /machine values"
lld-link /help 2>&1 | grep -A2 -i '/machine' | head -4
echo "--- llvm-readobj on our driver.obj (COFF reader)"
llvm-readobj --file-headers out/driver.obj 2>&1 | head -8
echo "--- llvm-readobj on driver.sys"
llvm-readobj --file-headers out/driver.sys 2>&1 | head -8
echo "--- binutils (binutils-multiarch) PE/COFF targets"
objdump --version | head -1
objdump -i | grep -o -E '(pei?|ecoff)-[a-z0-9-]+' | sort -u | tr '\n' ' '; echo
echo "MIPS PE targets: $(objdump -i | grep -c -E 'pei?-.*mips')"
