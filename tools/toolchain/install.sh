#!/bin/sh
# usage: install.sh STAGE...   Installs the build tools on a Debian host as root: the
# Containerfile runs it, and so does CI on a stock runner image, so both build alike.
#   base  git and node (CI actions run in the image), compilers, GNU MIPS binutils, xorriso (the CD tests), unicorn (from PyPI), Rust nightly with rust-src, llvm-tools and clippy
#   kits  Wine, 7z and hivex for the NT kits, and bindgen
set -eu
RUST_NIGHTLY=${RUST_NIGHTLY:-nightly-2026-10-27}
export RUSTUP_HOME=${RUSTUP_HOME:-/usr/local/rustup} CARGO_HOME=${CARGO_HOME:-/usr/local/cargo}
export PATH=$CARGO_HOME/bin:$PATH DEBIAN_FRONTEND=noninteractive

apt_install() {
  apt-get update
  apt-get install -y --no-install-recommends "$@"
  rm -rf /var/lib/apt/lists/*
}

for stage in "$@"; do
  case $stage in
  base)
    apt_install build-essential git nodejs curl ca-certificates python3 python3-pip python3-pefile \
      clang llvm lld libclang-dev binutils-multiarch binutils-mips-linux-gnu \
      mtools dosfstools genisoimage xorriso
    # Pin and checksum are the ones the run tool's tools/build-env/Containerfile.iris uses.
    curl -fsSL -o /tmp/rustup-init \
      https://static.rust-lang.org/rustup/archive/1.29.2/x86_64-unknown-linux-gnu/rustup-init
    echo "5be191e8c70a5007074254cb74d78dbfdd25cd5a61c27de7b8e5410122ec24f4  /tmp/rustup-init" | sha256sum -c -
    chmod +x /tmp/rustup-init
    /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUST_NIGHTLY" \
      -c rust-src -c llvm-tools -c clippy
    rm /tmp/rustup-init
    # rustc's own LLD: bookworm's lld-14 rejects /release and the -exclude-symbols that compiler_builtins carries
    sysroot=$(RUSTUP_TOOLCHAIN=$RUST_NIGHTLY rustc --print sysroot)
    ln -sf "$sysroot/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" "$CARGO_HOME/bin/lld-link"
    chmod -R a+rwX "$RUSTUP_HOME" "$CARGO_HOME"
    # not Debian's 2.1.0/2.1.1: they fail 27 of the 28 sloader scenarios that 2.1.3 passes
    pip install --break-system-packages --no-cache-dir unicorn==2.1.3
    ;;
  kits)
    dpkg --add-architecture i386
    apt_install wine wine32 wine64 p7zip-full xvfb xauth cabextract libhivex-bin python3-hivex
    # ip32/gen-bindings.sh reads the DDK headers with it at build time
    export RUSTUP_TOOLCHAIN=$RUST_NIGHTLY
    cargo install bindgen-cli --locked --version 0.73.2 --root "$CARGO_HOME"
    rm -rf "$CARGO_HOME/registry" "$CARGO_HOME/git"
    chmod -R a+rwX "$CARGO_HOME"
    ;;
  *) echo "install.sh: unknown stage $stage" >&2; exit 2 ;;
  esac
done
