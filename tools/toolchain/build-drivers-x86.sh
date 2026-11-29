#!/bin/sh
# usage: build-drivers-x86.sh OUTDIR   Builds each package in drivers-x86.list (beside this script) into
# OUTDIR/NAME.sys or NAME.dll, in the toolchain image, and runs check-image-x86.py on it. A package is a no_std cargo
# crate whose staticlib is linked by lld-link against import libraries made from its list entry (mkimplib-x86.py), so
# the imports and exports are exactly what the entry says. Fails, never skips, when the toolchain is missing. With
# SHOJI_NATIVE set (the image, CI) it runs in place; otherwise it starts the toolchain image on OUTDIR.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${SHOJI_NATIVE:-}" ]; then
  w=$out/work
  mkdir -p "$w"
  CTR_MOUNTS="-v $out:$out" "$here/ctr" "$w" sh /src/tools/toolchain/build-drivers-x86.sh "$out"
  exit
fi
for t in cargo lld-link llvm-dlltool llvm-objdump; do
  command -v $t >/dev/null || { echo "drivers-x86: $t is missing" >&2; exit 1; }
done
repo=$(cd "$here/../.." && pwd)
while read -r pkg kind name imports exports; do
  case $pkg in '' | '#'*) continue ;; esac
  case $kind in sys | dll) ;; *) echo "drivers-x86: $name: kind must be sys or dll" >&2; exit 1 ;; esac
  echo "-- $name.$kind"
  w=$out/$name.work
  rm -rf "$w"; mkdir -p "$w"
  oldifs=$IFS; IFS=';'; set -- $imports; IFS=$oldifs
  python3 -I "$here/mkimplib-x86.py" "$w/lib" "$@" >/dev/null
  (cd "$repo/$pkg" && CARGO_TARGET_DIR=$w/target cargo build --release --locked --target "$here/i586-nt-driver.json" \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -Zjson-target-spec)
  set -- "$w"/target/i586-nt-driver/release/*.lib
  [ $# -eq 1 ] || { echo "drivers-x86: $name: want one staticlib, got $*" >&2; exit 1; }
  crate=$1
  # relocations stay (no /fixed): the loader rebases; /release writes the checksum
  common="/nologo /machine:x86 /nodefaultlib /release /brepro /debug:none /dynamicbase:no /nxcompat:no /tsaware:no /safeseh:no /osversion:4.00"
  exp=
  if [ "$exports" != - ]; then
    for e in $(echo "$exports" | tr , ' '); do exp="$exp /export:${e%@*}=_$e"; done
  fi
  if [ "$kind" = sys ]; then
    kindargs="/driver /subsystem:native,4.00 /entry:DriverEntry@8 /base:0x10000 /align:0x1000"
  else
    kindargs="/dll /subsystem:windows,4.00 /entry:DllEntryPoint@12"
  fi
  # shellcheck disable=SC2086
  lld-link $common $kindargs $exp /out:"$out/$name.$kind" "$crate" "$w"/lib/*.lib
  chk="--$kind"
  for spec in $(echo "$imports" | tr ';' ' '); do
    dll=${spec%%:*}; names=$(echo "${spec#*:}" | sed 's/@[0-9]*\(,\|$\)/\1/g; s/^@//; s/,@/,/g')
    chk="$chk --allow $dll:$names --require $names"
  done
  [ "$exports" = - ] || chk="$chk --export $(echo "$exports" | sed 's/@[0-9]*\(,\|$\)/\1/g')"
  # shellcheck disable=SC2086
  python3 -I "$here/check-image-x86.py" "$out/$name.$kind" $chk
  ls -l "$out/$name.$kind"
done < "$here/drivers-x86.list"
