#!/bin/sh
# usage: install-ia64-rustc.sh   Builds rustc with an ia64 architecture, as root, on top of install-ia64.sh:
# the pinned nightly's source plus ia64/rustc-patches/*.patch, installed in /opt/ia64/rust, and the
# rustc_codegen_gcc in that source tree, in /opt/ia64/lib. The compiler keeps LLVM for x86-64 only
# (bootstrap cannot build a GCC-only rustc without building libgccjit for the host too): cargo
# compiles build scripts for the host with it, and ia64 code goes through GCC. The download is
# pinned and checked by sha256. RUSTC_BUILD, if set, is the build directory (about 10 GB).
set -eu
P=/opt/ia64
NIGHTLY=nightly-2026-11-26
JOBS=${JOBS:-24}
export DEBIAN_FRONTEND=noninteractive RUSTUP_HOME=${RUSTUP_HOME:-/usr/local/rustup}
export CARGO_HOME=${CARGO_HOME:-/usr/local/cargo} PATH=${CARGO_HOME:-/usr/local/cargo}/bin:$PATH

apt-get update
apt-get install -y --no-install-recommends cmake ninja-build pkg-config
rm -rf /var/lib/apt/lists/*

# cargo, and the library source that -Zbuild-std compiles, are the stock nightly's
rustup toolchain install $NIGHTLY --profile minimal -c rust-src

b=${RUSTC_BUILD:-$(mktemp -d /var/tmp/ia64rustc.XXXXXX)}
mkdir -p "$b" && cd "$b"
curl -fsSL -o rustc-src.tar.xz https://static.rust-lang.org/dist/2026-11-26/rustc-nightly-src.tar.xz
echo "9e87bd095abea62a84eef96b55defd297660df6653f2de043492350bbb9f1080  rustc-src.tar.xz" | sha256sum -c -
tar xf rustc-src.tar.xz
cd rustc-nightly-src
for p in /opt/shoji/rustc-patches/*.patch; do patch -p1 < "$p"; done

cat > bootstrap.toml <<TOML
change-id = "ignore"
[build]
build-dir = "$b/build"
docs = false
extended = false
submodules = false
jobs = $JOBS
[llvm]
download-ci-llvm = false
targets = "X86"
experimental-targets = ""
ninja = true
[rust]
channel = "nightly"
lld = false
deny-warnings = false
codegen-backends = ["llvm"]
llvm-tools = false
TOML
python3 x.py build --stage 1 library compiler/rustc rustc_codegen_gcc

out=$b/build/x86_64-unknown-linux-gnu
rm -rf $P/rust
cp -a $out/stage1 $P/rust
# bootstrap links the source tree here; build-std wants the library source of the stock nightly
rm -rf $P/rust/lib/rustlib/src $P/rust/lib/rustlib/rustc-src
cp -a "$RUSTUP_HOME"/toolchains/$NIGHTLY-*/lib/rustlib/src $P/rust/lib/rustlib/src
install -m 755 $out/stage1-codegen/x86_64-unknown-linux-gnu/release/librustc_codegen_gcc.so $P/lib/

cd / && rm -rf "$b/rustc-nightly-src" "$b/build" "$b/rustc-src.tar.xz" "$CARGO_HOME/registry" "$CARGO_HOME/git"
rmdir "$b" 2>/dev/null || true
chmod -R a+rwX "$RUSTUP_HOME" "$CARGO_HOME"
