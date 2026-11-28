#!/bin/sh
# usage: build.sh efi|drv OUTDIR   Inside the IA-64 image (tools/build ia64-image), checkout at /src.
#   efi  OUTDIR/hello.efi, an EFI application, and hello.img, a FAT disk holding it for the EFI shell
#   drv  OUTDIR/hello.sys, a kernel driver linked by the WDK 7.1's IA-64 LINK under Wine; needs the
#        wdk71ia64 kit under KITS (default /w/kits)
# Rust goes through rustc_codegen_gcc to IA-64 ELF objects; check-ia64.py checks each image.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
T=$here/..
what=$1
out=$2
P=/opt/ia64
export PATH=$P/bin:$PATH CG_GCCJIT_LIBRARY_PATH=$P/lib/libgccjit.so
mkdir -p "$out"
out=$(cd "$out" && pwd)

# copies the crate (cargo writes its lock file) and builds its staticlib with core
crate() {
  rm -rf "$out/$1"
  cp -r "$here/$1" "$out/$1"
  (cd "$out/$1" && CARGO_TARGET_DIR=$out/target \
    RUSTFLAGS="-Zcodegen-backend=$P/lib/librustc_codegen_gcc.so" \
    cargo +nightly-2026-11-26 build --release --target "$here/ia64-gcc.json" -Zjson-target-spec \
      -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem)
}

cd "$out"
case $what in
efi)
  crate hello-efi
  G=$P/gnu-efi
  ia64-linux-gnu-gcc -c -o crt0.o $G/crt0-efi-ia64.S
  ia64-linux-gnu-gcc -c -o reloc.o $G/reloc_ia64.S
  ia64-linux-gnu-ld -nostdlib --no-undefined -shared -Bsymbolic --gc-sections -znocombreloc \
    -T $G/elf_ia64_efi.lds crt0.o reloc.o target/ia64-gcc/release/libia64_hello_efi.a -o hello.so
  ia64-linux-gnu-objcopy -j .text -j .sdata -j .data -j .dynamic -j .rela -j .reloc \
    -O efi-app-ia64 hello.so hello.efi
  python3 -I $T/peinfo.py hello.efi
  python3 -I $T/check-ia64.py efi hello.efi
  # 64 MiB with one FAT16 partition: SGI's EFI did not mount a FAT32 volume this small
  rm -f hello.img
  python3 -c 'import struct,sys; m=bytearray(512); m[446:462]=struct.pack("<B3sB3sII",0,bytes(3),6,bytes(3),2048,129024); m[510:]=b"\x55\xaa"; f=open(sys.argv[1],"wb"); f.write(m); f.truncate(64<<20)' hello.img
  mformat -i hello.img@@1M -v HELLO ::
  mcopy -i hello.img@@1M hello.efi ::/hello.efi
  ;;
drv)
  K=${KITS:-/w/kits}/wdk71ia64
  crate hello-drv
  ia64-linux-gnu-ld -r --gc-sections -e DriverEntry -o hello-drv.o \
    target/ia64-gcc/release/libia64_hello_drv.a
  python3 -I $T/elf2coff-ia64.py hello-drv.o hello-drv.obj
  # LINK reads a leading / as an option, so the library goes by its Windows path
  WINEPATH=$(winepath -w $K) wine $K/link.exe /nologo /machine:ia64 /driver /subsystem:native,5.02 \
    /entry:DriverEntry /nodefaultlib /base:0x10000 /out:hello.sys hello-drv.obj "$(winepath -w $K/ntoskrnl.lib)"
  python3 -I $T/peinfo.py hello.sys
  python3 -I $T/check-ia64.py drv hello.sys
  ;;
*) echo "build.sh: efi or drv" >&2; exit 2 ;;
esac
