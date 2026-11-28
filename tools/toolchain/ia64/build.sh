#!/bin/sh
# usage: build.sh efi|tables|abi|probe|sintwo|drv OUTDIR   Inside the IA-64 image (tools/build ia64-image), checkout at /src.
#   efi     OUTDIR/hello.efi, an EFI application, and hello.img, a FAT disk holding it for the EFI shell
#   tables  OUTDIR/tables.efi and tables.img: dumps the ACPI and SAL tables the firmware publishes
#   probe   OUTDIR/probe.efi and probe.img: the loader's translation setup step by step (tables-efi's probe feature)
#   abi     OUTDIR/abi.efi and abi.img: calls C and is called by it with structs, HFAs and varargs;
#           boot it at the EFI shell, it prints how many checks failed
#   sintwo  OUTDIR/sintwo.efi and sintwo.img: the shim that readies SGI's EFI for a Windows loader
#   drv  OUTDIR/hello.sys, a kernel driver linked by the WDK 7.1's IA-64 LINK under Wine; needs the
#        wdk71ia64 kit under KITS (default /w/kits)
# Rust goes through rustc_codegen_gcc to IA-64 ELF objects; check-ia64.py checks each image.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
T=$here/..
what=$1
out=$2
P=/opt/ia64
# cargo is the stock nightly's; the compiler is the one patched for ia64
export PATH=$P/bin:$PATH CG_GCCJIT_LIBRARY_PATH=$P/lib/libgccjit.so RUSTC=$P/rust/bin/rustc
mkdir -p "$out"
out=$(cd "$out" && pwd)

# copies the crate (cargo writes its lock file) and builds its staticlib with core
crate() {
  rm -rf "$out/$1"
  cp -r "$here/$1" "$out/$1"
  (cd "$out/$1" && CARGO_TARGET_DIR=$out/target \
    RUSTFLAGS="-Zcodegen-backend=$P/lib/librustc_codegen_gcc.so" \
    cargo +nightly-2026-11-26 build --release --target "$here/ia64-gcc.json" -Zjson-target-spec \
      ${FEATURES:+--features $FEATURES} -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem)
}

cd "$out"
case $what in
efi | tables | abi | probe | sintwo)
  FEATURES=
  case $what in
  efi) crate=hello-efi; lib=libia64_hello_efi.a; name=hello ;;
  sintwo) crate=sintwo-efi; lib=libia64_sintwo_efi.a; name=sintwo ;;
  abi) crate=hello-abi; lib=libia64_hello_abi.a; name=abi ;;
  *) crate=tables-efi; lib=libia64_tables_efi.a; name=$what ;;
  esac
  [ "$what" != probe ] || FEATURES=probe
  crate $crate
  G=$P/gnu-efi
  # GCC puts small constants in .sdata.* and .srodata.*, which the stock script leaves as orphans that objcopy drops
  sed -e 's/\*(\.sdata)/*(.sdata .sdata.*)/; s/\*(\.srodata)/*(.srodata .srodata.*)/; s/\*(\.sbss)/*(.sbss .sbss.*)/' \
    $G/elf_ia64_efi.lds > efi.lds
  ia64-linux-gnu-gcc -c -o crt0.o $G/crt0-efi-ia64.S
  ia64-linux-gnu-gcc -c -o reloc.o $G/reloc_ia64.S
  # assembly the crate needs (rustc has no IA-64 inline assembly)
  objs=
  for f in $here/$crate/*.S; do
    [ -e "$f" ] || continue
    # probe.S holds the probe's privileged writes, which the table dump must not carry
    [ "$(basename $f)" != probe.S ] || [ $what = probe ] || continue
    ia64-linux-gnu-gcc -c -o $(basename $f .S).o $f
    objs="$objs $(basename $f .S).o"
  done
  # C the crate links with (the ABI test: GCC must classify the same types)
  for f in $here/$crate/*.c; do
    [ -e "$f" ] || continue
    ia64-linux-gnu-gcc -c -O2 -ffreestanding -fno-stack-protector -fPIC -mfixed-range=f32-f127 \
      -o $(basename $f .c).o $f
    objs="$objs $(basename $f .c).o"
  done
  ia64-linux-gnu-ld -nostdlib --no-undefined -shared -Bsymbolic --gc-sections -znocombreloc \
    -T efi.lds crt0.o reloc.o $objs target/ia64-gcc/release/$lib -o $name.so
  ia64-linux-gnu-objcopy -j .text -j .sdata -j .data -j .dynamic -j .dynsym -j .rela -j .reloc \
    -O efi-app-ia64 $name.so $name.efi
  python3 -I $T/peinfo.py $name.efi
  python3 -I $T/check-ia64.py efi $name.efi
  # 64 MiB with one FAT16 partition: SGI's EFI did not mount a FAT32 volume this small
  rm -f $name.img
  python3 -c 'import struct,sys; m=bytearray(512); m[446:462]=struct.pack("<B3sB3sII",0,bytes(3),6,bytes(3),2048,129024); m[510:]=b"\x55\xaa"; f=open(sys.argv[1],"wb"); f.write(m); f.truncate(64<<20)' $name.img
  mformat -i $name.img@@1M -v ${name} ::
  mcopy -i $name.img@@1M $name.efi ::/$name.efi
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
*) echo "build.sh: efi, tables, abi, probe, sintwo or drv" >&2; exit 2 ;;
esac
