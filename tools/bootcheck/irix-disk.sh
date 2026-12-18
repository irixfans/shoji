# shellcheck shell=bash
# Sourced by tools/bootcheck/boot. The IRIX disks the return and switch checks land in. They are the images the IRIX image pipeline already
# published (irix-images/INDEX.md in the Launcher repository); none is built here. IRIX_DISKS is a directory holding them under their
# published names, NAME.chd, which QEMU reads directly. Used as published: `tools/launcher disk prepare` edits ioconfig.conf in place without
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
