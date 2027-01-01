#!/bin/sh
# usage: count.sh [--image o2|ip27|io6|ip35|ip24|ip30] [--registers FILE] [--strict] UNITS RESULTS.json WORKDIR   In the toolchain image, for each
# byte order, builds the generated crate, leaves out the routines rustc rejects and repeats until the rest build, then counts what
# recomp-lint and clippy find in it. With --strict it fails when there is any finding.
set -eu
registers= image=o2 strict= failed=
if [ "${1:-}" = --image ]; then
  image=$2
  shift 2
fi
if [ "${1:-}" = --registers ]; then
  registers=$2
  shift 2
fi
if [ "${1:-}" = --strict ]; then
  strict=$1
  shift
fi
case $image in
o2) specs="ip32/targets/mips-r5000-none ip32/targets/mipsel-r5000-none" ;;
ip27 | io6 | ip35 | ip30) specs="ip27/prom/targets/mips64-r10000-none ip27/prom/targets/mips64el-r10000-none" ;;
ip24) specs="ip22/prom/targets/mips-r4000-none ip22/prom/targets/mipsel-r4000-none" ;;
*) echo "count.sh: --image is o2, ip27, io6, ip35, ip24 or ip30" >&2; exit 2 ;;
esac
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
units=$1 results=$2
mkdir -p "$3"
work=$(cd "$3" && pwd)
cargo build --locked --release --manifest-path "$here/Cargo.toml" --target-dir "$work/tool"
tool=$work/tool/release/recomp-crate
for spec in $specs; do
  target=${spec##*/}
  dir=$work/$target
  mkdir -p "$dir"
  : >"$dir/skip"
  : >"$dir/errors"
  while :; do
    "$tool" --image "$image" ${registers:+--registers "$registers"} "$units" "$results" "$dir/crate" "$dir/skip"
    if (cd "$dir/crate" && CARGO_TARGET_DIR=$work/target cargo build --release --target "$root/$spec.json" \
      -Zbuild-std=core,compiler_builtins -Zjson-target-spec --message-format=short) >"$dir/log" 2>&1; then
      break
    fi
    new=$(sed -n 's/^src\/g_[0-9a-f]*\/r_\([0-9a-f]*\)\.rs:[0-9]*:[0-9]*: error.*/\1/p' "$dir/log" | sort -u)
    [ -n "$new" ] || { tail -40 "$dir/log"; echo "count.sh: $target: an error in no routine's file" >&2; exit 1; }
    echo "$new" >>"$dir/skip"
    grep '^src/g_.*: error' "$dir/log" >>"$dir/errors"
  done
  # capping lints keeps a denied one from ending the run before the rest are counted
  if ! (cd "$dir/crate" && CARGO_TARGET_DIR=$work/target cargo clippy --release --target "$root/$spec.json" \
    -Zbuild-std=core,compiler_builtins -Zjson-target-spec --message-format=json -- --cap-lints warn) >"$dir/clippy.json" 2>"$dir/clippy.log"; then
    tail -40 "$dir/clippy.log"; echo "count.sh: $target: clippy failed" >&2; exit 1
  fi
  echo "== $target: left out $(wc -l <"$dir/skip") routines that do not compile"
  grep '^included' "$dir/crate/report.tsv"
  "$tool" check $strict "$dir/crate" "$dir/clippy.json" || failed=1
  # each routine's first error, with names blanked so like errors group
  awk -F: '!seen[$1]++' "$dir/errors" | sed 's/^[^ ]* //; s/`[^`]*`/`_`/g' | sort | uniq -c | sort -rn
done
[ -z "$failed" ] || { echo "count.sh: the checks failed" >&2; exit 1; }
