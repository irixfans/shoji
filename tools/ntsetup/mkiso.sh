#!/bin/sh
# usage: NT_CD=NTWKS40A.iso mkiso.sh OUT.iso STAGE_DIR [BUILT_MANIFEST [TOLERATED_PREFIX...]]
# Copies the user's NT 4.0 CD into OUT and overlays STAGE_DIR, laid out as the CD root.
# Level-1 names with extensions on directories, and no ";1" suffixes, keep the original names.
# With the built manifest, TXTSETUP.SIF gets the manifest's drivers (mktxtsetup) and mkoem verify checks the CD against Microsoft's; a CD that fails is removed.
# A new file under a TOLERATED_PREFIX (a probe's own $OEM$ tree) is not held to the manifest.
set -eu
out=$1 stage=$2
shift 2
manifest=${1:-}
[ $# -eq 0 ] || shift
here=$(cd "$(dirname "$0")" && pwd)
# beside OUT, not in a shared temp directory
work=$(mktemp -d "$(dirname "$out")/.mkiso.XXXXXX")
trap 'rm -rf "$work"' EXIT
sif=
if [ -n "$manifest" ] && grep -q '^\[\[driver\]\]' "$manifest"; then
  xorriso -osirrox on -indev "$NT_CD" -extract /MIPS/TXTSETUP.SIF "$work/txtsetup.cd" >"$work/xorriso.log" 2>&1 || { cat "$work/xorriso.log" >&2; exit 1; }
  python3 -I "$here/mktxtsetup" "$work/txtsetup.cd" "$manifest" "$work/txtsetup.sif"
  sif=$work/txtsetup.sif
fi
xorriso -indev "$NT_CD" -outdev "$out" \
  -compliance omit_version:no_force_dots:full_ascii:allow_dir_id_ext:iso_9660_level=1 \
  -map "$stage" / ${sif:+-map "$sif" /MIPS/TXTSETUP.SIF} -commit >"$work/xorriso.log" 2>&1 || { cat "$work/xorriso.log" >&2; exit 1; }
[ -z "$manifest" ] && exit 0
tol=
for p in "$@"; do tol="$tol --tolerate $p"; done
# shellcheck disable=SC2086
python3 -I "$here/mkoem" verify "$manifest" --cd "$NT_CD" --overlay "$out" $tol || { rm -f "$out"; exit 1; }
