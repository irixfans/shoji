#!/bin/sh
# usage: NT_CD=NTWKS40A.iso mkiso.sh OUT.iso STAGE_DIR
# Copies the user's NT 4.0 CD into OUT and overlays STAGE_DIR, laid out as the CD root.
# Level-1 names with extensions on directories, and no ";1" suffixes, keep the original names.
set -eu
exec xorriso -indev "$NT_CD" -outdev "$1" \
  -compliance omit_version:no_force_dots:full_ascii:allow_dir_id_ext:iso_9660_level=1 \
  -map "$2" / -commit
