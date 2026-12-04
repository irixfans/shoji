#!/bin/sh
# usage: NT_CD=NTWKS40A.iso mklocalsrc.sh DISK.raw WORKDIR [TEXTMODE_DIR [OEM_DIR]]
# Stages on D: what winnt.exe would leave for an unattended text-mode Setup: the CD's \MIPS files in
# \$WIN_NT$.~LS\MIPS, KBDUS.DLL in \$WIN_NT$.~LS itself, and TEXTMODE_DIR's files (the OEM set) in
# \$WIN_NT$.~LS\$OEM$\TEXTMODE, and OEM_DIR's tree (CMDLINES.TXT, $$, drive-letter folders) in \$WIN_NT$.~LS\$OEM$.
# WORKDIR is empty scratch space (about 80 MB). Needs xorriso and mtools.
set -eu
disk=$1; work=$2; tm=${3:-}; oem=${4:-}
d="$disk@@$((12320*512))"
xorriso -osirrox on -indev "$NT_CD" -extract /MIPS "$work/MIPS" >/dev/null 2>&1
chmod -R u+w "$work/MIPS"   # the ISO's read-only modes would block cleaning WORKDIR
mmd -i "$d" '::$WIN_NT$.~LS' '::$WIN_NT$.~LS/MIPS'
mcopy -s -i "$d" "$work"/MIPS/* '::$WIN_NT$.~LS/MIPS/'
mcopy -i "$d" "$work/MIPS/KBDUS.DLL" '::$WIN_NT$.~LS/'
[ -z "$tm" ] || { mmd -i "$d" '::$WIN_NT$.~LS/$OEM$' '::$WIN_NT$.~LS/$OEM$/TEXTMODE'
                  mcopy -i "$d" "$tm"/* '::$WIN_NT$.~LS/$OEM$/TEXTMODE/'; }
[ -z "$oem" ] || { mmd -i "$d" '::$WIN_NT$.~LS/$OEM$' 2>/dev/null || :
                   mcopy -s -i "$d" "$oem"/* '::$WIN_NT$.~LS/$OEM$/'; }
