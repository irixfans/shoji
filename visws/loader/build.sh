#!/bin/sh
# usage: build.sh OUTDIR [WORKDIR]   Builds the Visual Workstation loader into OUTDIR/arcldrxp.exe (an x86 native PE the Visual Workstation's
# PROM starts as an ARC client), in the toolchain image, and runs the image check. Needs the image's Rust nightly with
# rust-src, and lld-link; it fails, never skips, when they are missing. CONTAINER_ENGINE picks podman or a wrapper
# around it; with SHOJI_NATIVE set (the image, CI) it runs in place. WORKDIR (default OUTDIR/work) is the container's
# home and cargo cache, so nothing lands in /tmp.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=${2:-$out/work}
  mkdir -p "$w"
  CTR_MOUNTS="-v $out:$out" "$here/../../tools/toolchain/ctr" "$w" sh /src/visws/loader/build.sh "$out"
  exit
fi
for t in cargo lld-link; do
  command -v $t >/dev/null || { echo "loader-x86: $t is missing" >&2; exit 1; }
done
cd "$here"
CARGO_TARGET_DIR=$out/target cargo build --release --locked
cp "$out/target/i586-nt-none/release/arcldrxp.exe" "$out/arcldrxp.exe"
python3 -I "$here/../../tools/toolchain/check-loader-x86.py" "$out/arcldrxp.exe"
ls -l "$out/arcldrxp.exe"
