#!/bin/sh
# usage: install-ia64.sh   Installs the IA-64 toolchain on top of the toolchain image, as root:
# binutils and GCC (C and libgccjit) for ia64-linux-gnu in /opt/ia64, and gnu-efi's IA-64 start-up
# files. install-ia64-rustc.sh adds rustc and its GCC backend. Every download is pinned by commit
# or release and checked by sha256.
set -eu
P=/opt/ia64
BINUTILS=2.47
# rust-lang/gcc: GCC master plus the libgccjit additions rustc_codegen_gcc needs
GCC=d6dc5f647d393b43edc840fd733b766223bdca81
GNUEFI=4.0.4
JOBS=${JOBS:-24}
export DEBIAN_FRONTEND=noninteractive

apt-get update
apt-get install -y --no-install-recommends libgmp-dev libmpfr-dev libmpc-dev flex bison texinfo \
  zlib1g-dev xz-utils
rm -rf /var/lib/apt/lists/*

b=$(mktemp -d /var/tmp/ia64.XXXXXX)
cd "$b"
get() { curl -fsSL -o "$2" "$1"; echo "$3  $2" | sha256sum -c -; }
get https://ftp.gnu.org/gnu/binutils/binutils-$BINUTILS.tar.xz binutils.tar.xz \
  154ab23b60070e8f27013c22977f1129425d67d1e8acd6e13010e617811e4cff
get https://github.com/rust-lang/gcc/archive/$GCC.tar.gz gcc.tar.gz \
  4abeeeb7b6941c822e97d1f9eb9c211a6c05ddf632799c14b7ad393d8eae47f9
get https://github.com/ncroxon/gnu-efi/archive/refs/tags/$GNUEFI.tar.gz gnu-efi.tar.gz \
  40b61e842a4efcbf80f3e53b2f220c044e8cfe46eb4dd6396c83b751240b1c0d
tar xf binutils.tar.xz && tar xf gcc.tar.gz && tar xf gnu-efi.tar.gz

mkdir bu && cd bu
../binutils-$BINUTILS/configure --target=ia64-linux-gnu --prefix=$P --disable-nls --disable-werror \
  --disable-gdb --disable-gdbserver --disable-sim --disable-gprofng
make -j"$JOBS" && make install
cd .. && mkdir gcc && cd gcc
# no libc: the C compiler is for start-up files, libgccjit for rustc_codegen_gcc
PATH=$P/bin:$PATH ../gcc-$GCC/configure --target=ia64-linux-gnu --prefix=$P \
  --enable-languages=c,jit --enable-host-shared --disable-bootstrap --disable-multilib \
  --without-headers --with-newlib --disable-nls --disable-shared --disable-threads
PATH=$P/bin:$PATH make -j"$JOBS" all-gcc && make install-gcc
cd ..

mkdir -p $P/gnu-efi
cp gnu-efi-$GNUEFI/gnuefi/crt0-efi-ia64.S gnu-efi-$GNUEFI/gnuefi/reloc_ia64.S \
  gnu-efi-$GNUEFI/gnuefi/elf_ia64_efi.lds $P/gnu-efi/

cd / && rm -rf "$b"
