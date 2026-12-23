# shellcheck shell=bash
# Sourced by tools/bootcheck/boot. The IRIX disks the return and switch checks land in. They are the images the IRIX image pipeline already
# published (the image pipeline keeps an index); none is built here. IRIX_DISKS is a directory holding them under their
# published names, NAME.chd, which QEMU reads directly. Used as published: the pipeline's disk prepare step edits ioconfig.conf in place without
# replaying the XFS log first, and the IP35 image then panics at mount ("Fatal error on root filesystem").
#   family  image                           machines
#   indy    indy-uber-f83b5c1e              Indy
#   indigo2 indigo2-ip22-uber-9d853599      Indigo2
#   o2      o2-uber-1ee192e6                O2
#   ip30    ip30-uber-961102a8              Octane, Octane2
#   ip27    ip27-uber-b5fa25dc              Origin 200, Origin 2000, Onyx2
#   ip35    ip35-uber-48e7ad79              Origin 300, Fuel, Origin 350, Tezro, Onyx 350

irix_family() {
  case $1 in
  indy|indigo2|o2|ip30|ip27|ip35) echo "$1" ;;
  octane|octane2) echo ip30 ;;
  origin200|origin2000|onyx2) echo ip27 ;;
  origin300|origin350|onyx350|tezro|fuel) echo ip35 ;;
  *) echo "irix-disk: $1 is not a machine with an IRIX image" >&2; return 2 ;;
  esac
}

irix_image_name() {
  case $1 in
  indy) echo indy-uber-f83b5c1e ;;
  indigo2) echo indigo2-ip22-uber-9d853599 ;;
  o2) echo o2-uber-1ee192e6 ;;
  ip30) echo ip30-uber-961102a8 ;;
  ip27) echo ip27-uber-b5fa25dc ;;
  ip35) echo ip35-uber-48e7ad79 ;;
  *) echo "irix-disk: $1 is not an IRIX image family" >&2; return 2 ;;
  esac
}

# `irix_image FAMILY` prints the image's path, or says what is missing and fails with 2.
irix_image() {
  local name
  name=$(irix_image_name "$1") || return 2
  [ -n "${IRIX_DISKS:-}" ] || { echo "irix-disk: IRIX_DISKS is not set: it names the directory holding $name.chd" >&2; return 2; }
  [ -f "$IRIX_DISKS/$name.chd" ] || { echo "irix-disk: $IRIX_DISKS has no $name.chd" >&2; return 2; }
  echo "$IRIX_DISKS/$name.chd"
}

# `irix_drive FAMILY DRIVE_ID SCSI_BUS SCSI_ID` prints the QEMU arguments that attach the image behind a snapshot overlay: QEMU opens the
# image read-only and the guest's writes go to a file it deletes at exit. Not `readonly=on`: IRIX writes its root filesystem at mount.
irix_drive() {
  local img
  img=$(irix_image "$1") || return 2
  echo "-drive if=none,id=$2,file=$img,format=chd,snapshot=on -device scsi-hd,bus=$3,scsi-id=$4,drive=$2"
}

# `irix_image_published FAMILY` prints the image's release and SHA-256 as the distribution site lists them.
irix_image_published() {
  case $1 in
  indy) echo 6.5.22 f83b5c1e794c9aedbc68fdb1855367eedd3793796fa81fc71cdd16cf81b74dfd ;;
  indigo2) echo 6.5.22 9d85359907d26406641db3785f3e1f921fe8da10cd40a694ff02ce8866d56113 ;;
  o2) echo 6.5.30 1ee192e6fb32801f88a153cac7d6915ae9c3197b7b32a4aee12ffefd79ada804 ;;
  ip30) echo 6.5.30 961102a88165a1ed9c23d416605084cefebf799c75ad2a044bfff34484e07a8a ;;
  ip27) echo 6.5.30 b5fa25dc2026d826001150cce0b506992ced0ae1da44674cf3431d5317dca0fc ;;
  ip35) echo 6.5.30 48e7ad79241c226b8c629773863d4c7184947e9a60040cd9588aa746fec7ca28 ;;
  *) echo "irix-disk: $1 is not an IRIX image family" >&2; return 2 ;;
  esac
}

# `irix_fetch DIR FAMILY` puts the published image in DIR as NAME.chd, read-only, unless DIR already has one with the published hash.
# A download whose hash differs is deleted, never kept under the image's name.
irix_fetch() {
  local dir=$1 name rel sha got
  name=$(irix_image_name "$2") || return 2
  read -r rel sha <<<"$(irix_image_published "$2")" || return 2
  got=$(sha256sum "$dir/$name.chd" 2>/dev/null) || got=""
  [ "${got%% *}" != "$sha" ] || return 0
  mkdir -p "$dir"
  curl -sS --fail -o "$dir/$name.chd.part" "${IRIX_DIST_URL:?set IRIX_DIST_URL to the base URL of the published images}/$rel/$name.chd" || { rm -f "$dir/$name.chd.part"; return 1; }
  got=$(sha256sum "$dir/$name.chd.part"); got=${got%% *}
  [ "$got" = "$sha" ] || { rm -f "$dir/$name.chd.part"; echo "irix-disk: $name.chd from the distribution site has sha256 $got, expected $sha" >&2; return 1; }
  chmod 444 "$dir/$name.chd.part"
  mv -f "$dir/$name.chd.part" "$dir/$name.chd"
}
