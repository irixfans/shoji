#!/bin/sh
# usage: build.sh OUTDIR   Runs in the toolchain image: builds the runtime's probe for every PROM target, lints and tests it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
out=$1
mkdir -p "$out"
for spec in ip32/targets/mips-r5000-none ip32/targets/mipsel-r5000-none ip27/prom/targets/mips64-r10000-none ip27/prom/targets/mips64el-r10000-none; do
  target=${spec##*/}
  (cd "$here" && CARGO_TARGET_DIR=$out cargo build --locked --release --target "$root/$spec.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec)
  (cd "$here" && CARGO_TARGET_DIR=$out cargo clippy --release --target "$root/$spec.json" -Zbuild-std=core,compiler_builtins -Zjson-target-spec -- -D warnings)
  echo "== $target"
  RECOMP_TARGET=$target RECOMP_PROBE_ELF=$out/$target/release/recomp-probe PYTHONDONTWRITEBYTECODE=1 python3 "$here/test_rt.py"
done
