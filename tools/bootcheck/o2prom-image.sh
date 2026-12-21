# shellcheck shell=bash
# Sourced by tools/bootcheck/boot, ip32/prom/tools/run/run-dual-g.sh and run-dual-d.sh.
# o2prom_image: builds the O2 PROM with the NT ARC layer into $out/prom.bin.
# Needs repo, out and a `ctr` function (devarc's loader is built in the toolchain image). No SGI image is an input: the layout
# and the data under ip32/prom supply what is not built (ip32/prom/README.md, "Data from SGI's image").
#   PROM_DUAL=1  the dual-order image: both orders' loaders and firmware in one flash (tools/pack/dualpack.py)
#   PROM_VARIANT (default ship, with the boot art) or proof (no art, what the stock comparisons run) for every firmware build in the image
#   PROM_CONSOLE (default d), PROM_AUTOLOAD (default Yes) and PROM_MONITOR (default l, 1024 x 768) are the boot variables seeded into the image
#   PROM_OS_TYPE (default nt, the image boots NT) seeds os_type, which only the ship build knows
#   PROM_BOOT_ENV (default nt) irix seeds the boot variables of an IRIX disk on the onboard bus (the volume header's sash, /unix on partition 0)
#   PROM_FEATURES extra devarc Cargo features for the layer, with a leading comma (,trace logs every ARC call on the console)
o2prom_image() {
  case ${PROM_VARIANT:-ship} in ship | proof) ;; *) echo "o2prom_image: PROM_VARIANT must be ship or proof" >&2; exit 2 ;; esac
  mkdir -p "$out/prom"
  fwbuild() { env -u TMPDIR SHOJI_VARIANT=${PROM_VARIANT:-ship} "$@"; }
  layout=$repo/ip32/prom/layout.json
  shift_le=""; [ -z "${PROM_DUAL:-}" ] || shift_le=$(python3 "$repo/tools/pack/dualpack.py" shift)
  for crate in sloader post1 firmware; do
    SHOJI_FLASH_SHIFT=$shift_le fwbuild sh "$repo/ip32/toolchain/build.sh" $crate mipsel-r5000-none "$out/prom/$crate" \
      $([ $crate = firmware ] && echo arcfw) >"$out/prom-build-$crate.log" 2>&1 || { tail -20 "$out/prom-build-$crate.log"; exit 1; }
  done
  ctr env SHOJI_NATIVE=1 FEATURES="${PROM_FEATURES:-}" sh /src/devarc/build.sh o2prom /o/devarc >"$out/devarc-build.log" 2>&1 \
    || { tail -20 "$out/devarc-build.log"; exit 1; }
  # NT's boot variables are seeded, so the first start does not rewrite the flash env segment; the console is the serial line
  nt_env=(--env console=${PROM_CONSOLE:-d} --env AutoLoad=${PROM_AUTOLOAD:-Yes} --env monitor=${PROM_MONITOR:-l})
  case ${PROM_BOOT_ENV:-nt} in
    nt) nt_env+=(--env 'SystemPartition=scsi(0)disk(1)rdisk(0)partition(1)'
      --env 'OSLoader=scsi(0)disk(1)rdisk(0)partition(1)\os\winnt40\osloader.exe' --env 'OSLoadPartition=scsi(0)disk(1)rdisk(0)partition(2)'
      --env 'OSLoadFilename=\WINNT' --env OSLoadOptions=) ;;
    irix) nt_env+=(--env 'SystemPartition=dksc(0,1,8)' --env OSLoader=sash --env 'OSLoadPartition=dksc(0,1,0)' --env OSLoadFilename=/unix --env OSLoadOptions=) ;;
    *) echo "o2prom_image: PROM_BOOT_ENV must be nt or irix" >&2; exit 2 ;;
  esac
  [ "${PROM_VARIANT:-ship}" != ship ] || nt_env+=(--env os_type="${PROM_OS_TYPE:-nt}")
  if [ -n "${PROM_DUAL:-}" ]; then
    for crate in sloader post1; do
      fwbuild sh "$repo/ip32/toolchain/build.sh" $crate mips-r5000-none "$out/prom/$crate-be" >"$out/prom-build-$crate-be.log" 2>&1 || { tail -20 "$out/prom-build-$crate-be.log"; exit 1; }
    done
    SHOJI_FW_OPT=z fwbuild sh "$repo/ip32/toolchain/build.sh" firmware mips-r5000-none "$out/prom/firmware-be" >"$out/prom-build-firmware-be.log" 2>&1 || { tail -20 "$out/prom-build-firmware-be.log"; exit 1; }
    for t in mips mipsel; do
      fwbuild sh "$repo/ip32/toolchain/build.sh" unpack $t-r5000-none "$out/prom/unpack-$t" >"$out/prom-build-unpack-$t.log" 2>&1 || { tail -20 "$out/prom-build-unpack-$t.log"; exit 1; }
    done
    python3 "$repo/tools/pack/dualpack.py" image "$layout" "$out/prom.bin" \
      --be-fw "$out/prom/firmware-be/firmware.bin" --le-fw "$out/prom/firmware/firmware.bin" \
      --be-sloader "$out/prom/sloader-be/sloader.bin" --be-post1 "$out/prom/post1-be/post1.bin" \
      --le-sloader "$out/prom/sloader/sloader.bin" --le-post1 "$out/prom/post1/post1.bin" \
      --be-unpack "$out/prom/unpack-mips/unpack.bin" --le-unpack "$out/prom/unpack-mipsel/unpack.bin" \
      --append arcfw="$out/devarc/flash-o2prom.bin" --pack-arcfw "${nt_env[@]}" >"$out/pack.log" 2>&1 || { tail -5 "$out/pack.log"; exit 1; }
    # the host-side image check: fits the part, and both halves unpack to the builds they were packed from
    python3 "$repo/tools/pack/dualpack.py" check "$out/prom.bin" --be-fw "$out/prom/firmware-be/firmware.bin" --le-fw "$out/prom/firmware/firmware.bin" \
      --arcfw "$out/devarc/flash-o2prom.bin" --le-sloader "$out/prom/sloader/sloader.bin" --le-post1 "$out/prom/post1/post1.bin" >"$out/image-check.log" 2>&1 \
      || { cat "$out/image-check.log"; exit 1; }
    # and the image can go into a real part: size, segment sums, which install routes apply (docs/designs/o2-flash-install.md)
    python3 "$repo/tools/pack/o2flash.py" check "$out/prom.bin" >"$out/flash-check.log" 2>&1 || { cat "$out/flash-check.log"; exit 1; }
  else
    python3 "$repo/tools/pack/pack.py" "$layout" "$out/prom.bin" \
      --replace sloader="$out/prom/sloader/sloader.bin" --replace post1="$out/prom/post1/post1.bin" --replace firmware="$out/prom/firmware/firmware.bin" \
      --append arcfw="$out/devarc/flash-o2prom.bin" "${nt_env[@]}" >"$out/pack.log" 2>&1 || { tail -5 "$out/pack.log"; exit 1; }
  fi
}
