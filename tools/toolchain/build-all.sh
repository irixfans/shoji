#!/bin/bash
# usage: build-all.sh [-w WORK_DIR] [STEP...]   Runs every suite and builds and checks every image,
# in the toolchain image, and exits non-zero if any step fails (the rest still run).
#   check    host tests, firmware, devarc, loader-x86 and drivers-x86 builds and checks: needs no kits (hals-x86 runs when the
#            x86 kits and media are there, else prints "skipped: kits missing" and passes; drivers-x86 skips only its
#            check of import names against the ddk40x libraries)
#   images   HAL, driver and spike images with their image checks: needs the NT kits
#   all      both (the default)
# or single steps: tooling host-tests firmware devarc ip27prom io6prom ip30prom ip35prom ip24prom hals-x86 loader-x86 drivers-x86 hals drivers spike. Three more commands build the
# images: `image` (the toolchain), `kits-image` (layers the kits on it, mounting the mirror at
# NT_KITS for that one build) and `ia64-image` (layers the IA-64 GCC, and rustc patched for ia64 with its GCC
# backend, on it; about 1.5 hours and 10 GB in WORK_DIR). The IA-64 spike steps run in that image, built
# on first use, and are in no group:
# `ia64-efi` builds the Rust hello EFI application and its disk, `ia64-tables` the firmware table dump, `ia64-abi` the C calling convention test, `ia64-probe` the loader's translation setup replayed step by step, `ia64-sintwo` the shim that readies SGI's EFI for a Windows loader, `ia64-drv` the Rust kernel driver (needs
# the wdk71ia64 kit from NT_KITS, else it skips). Kit steps take the kits from the NT_KITS mirror, or else from the
# kits image (SHOJI_KITS_IMAGE, default localhost/shoji-kits). WORK_DIR keeps outputs; by default a new directory
# under TMPDIR. What does not depend on the task (cargo home, kits, the Wine prefix, the shared cargo targets of /w/target*) is kept
# in a shared cache that tools/buildcache/buildcache describes: SHOJI_CACHE names it, "off" turns it off.
# With SHOJI_NATIVE set (the images, CI) the steps run in place.
# `ip27prom-sgi`, in no group, builds the IP27 CPU PROM at SGI's addresses (build.sh --layout sgi) for reference; the free layout is the main build.
# IP27PROM_PAYLOAD, the path of promkit's unpacked ip27prom.bin, lets the ip27prom step also run the differential scenarios;
# IP27PROM_MUTATION=skip or a comma list of offsets scopes its mutation test for a package build
# (tools/ip27prom-diff) against the ELF it builds; without it they skip. IP35PROM_PAYLOAD, promkit's ip35prom.bin, does the same
# for the ip35prom step, IP24PROM_PAYLOAD, the Indy's 512 KiB ip24prom-5.3revB10.bin, for the ip24prom step, IP30PROM_PAYLOAD
# (promkit's image.bin of IP30prom.bin) for the ip30prom step and IO6PROM_PAYLOAD, the base I/O monitor's ELF that
# `tools/pack/baseio.py extract` writes, for the io6prom step.
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
CHECK="tooling host-tests firmware devarc ip27prom io6prom ip30prom ip35prom ip24prom hals-x86 loader-x86 drivers-x86"
IMAGES="hals drivers spike"
REFERENCE="ip27prom-sgi"
IA64="ia64-efi ia64-tables ia64-abi ia64-probe ia64-sintwo ia64-drv"
KITS="ddk40x vc40x win32sdk35 ddk40b2 msvcnt nt4"
# the visws HAL checks: import libraries, and the stock HAL and kernels to check against
KITS_X86="wdk71 ddk03 xpsp3 w2ksp4 xp64sp2"

usage() { sed -n '2,/^set -u/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit "${1:-0}"; }

work=
steps=()
while [ $# -gt 0 ]; do
  case $1 in
  -w) work=$2; shift 2 ;;
  -h | --help) usage ;;
  check) steps+=($CHECK); shift ;;
  images) steps+=($IMAGES); shift ;;
  all) steps+=($CHECK $IMAGES); shift ;;
  *) steps+=("$1"); shift ;;
  esac
done
[ ${#steps[@]} -gt 0 ] || steps=($CHECK $IMAGES)
for s in "${steps[@]}"; do
  case " $CHECK $IMAGES $REFERENCE $IA64 image kits-image ia64-image " in *" $s "*) ;; *) echo "build-all: unknown step $s" >&2; usage 2 >&2 ;; esac
done

needs_kits() { case " $IMAGES " in *" $1 "*) return 0 ;; esac; return 1; }

# ---- steps, run inside the toolchain image with the checkout at /src and the work directory at /w

NM=mips-linux-gnu-nm
OBJDUMP=mips-linux-gnu-objdump
P=/src/ip32/prom
TC=/src/ip32/toolchain
BC=/src/tools/buildcache/buildcache

in_tooling() {
  export PYTHONDONTWRITEBYTECODE=1
  (cd /src/tools/pack && python3 -m unittest test_pack test_overlay test_funcmap test_asmgen test_ip27pack test_dualpack test_baseio test_lzmatune test_datamap test_freelink)
  (cd /src/tools/pack/elite && python3 -m unittest test_mipsplit)
  (cd /src/tools/pack/elite && python3 -m unittest test_cm)
  (cd /src/tools/pack/elite && python3 -m unittest test_elite)
  (cd /src/ip27/prom/tools && python3 -m unittest test_ovf_layout test_build_rs test_build_sh test_names)
  (cd /src/ip27/prom/tools && python3 -m unittest test_hw)
  (cd /src/ip35/prom/tools && python3 -m unittest test_hw)
  (cd /src/ip27/prom/tools && python3 -m unittest test_ostype)
  (cd /src/tools/compare && python3 -m unittest test_promtrace test_scenario)
  (cd /src/tools/ntdisk && python3 -m unittest test_ntdisk)
  (cd /src/tools/vhdisk && python3 -m unittest test_vhdisk)
  (cd /src/tools/ntsetup && python3 -m unittest test_devrefresh test_hivelib test_oemtree test_clonename test_probecheck test_checkinstall test_sifedit test_mktxtsetup test_mkoem test_setupcache test_update)
  (cd /src/tools/ntsetup/probes && python3 -m unittest test_oemprobe)
  (cd /src/tools/bootcheck && python3 -m unittest test_bootcheck test_o2play test_videorec test_stage_build)
  python3 -I /src/tools/bootcheck/bootcheck lint
  (cd /src/tools/bootslot && python3 -m unittest test_bootslot)
  (cd /src/tools/prommerge && python3 -m unittest test_prommerge)
  (cd /src/tools/promfast && python3 -m unittest test_promfast)
  (cd /src/tools/defs-pin && python3 -m unittest test_defs_pin)
  python3 -I /src/tools/defs-pin/defs-pin check
  (cd /src/tools/buildcache && python3 -m unittest test_buildcache)
  python3 -I /src/tools/toolchain/test_test_host.py
  python3 -I /src/tools/toolchain/test_shared_target.py
  python3 -I /src/tools/toolchain/test_build_all.py
  (cd /src/tools/landing-steps && python3 -m unittest test_landing_steps)
  (cd /src/tools/lint-mmio && python3 -m unittest test_lint_mmio)
  python3 -I /src/tools/lint-mmio/lint-mmio
  (cd /src/ip27/guest && python3 -m unittest test_hivepatch)
  (cd $P/tools && python3 -m unittest test_post1_harness)
  (cd $P/tools && python3 -m unittest test_alt_copy_qemu)
  (cd /src/tools/ip27prom-diff && python3 -m unittest test_harness test_discover)
  python3 $P/tools/check_modules.py $P/firmware-modules.json
}

in_host_tests() {
  for t in /src/*/test.sh; do sh "$t"; done
  # the Origin 200 spike branch's lane model, in the crates that carry it
  sh /src/tools/toolchain/test-host.sh . -p bridge -p ioc3 --features bridge/spike-model,ioc3/spike-model
  sh /src/tools/toolchain/test-host.sh .
  # the chip crates that run in a driver must also build no_std for the NT target
  (cd /w/t && . /src/tools/toolchain/shared-target.sh && shared_target /w/target-nt-chip /src/Cargo.lock release mipsel-nt-coff && cargo build -p gr2 -p kona -p odsy -p mgras --release --target /src/tools/toolchain/mipsel-nt-coff.json -Zbuild-std=core -Zjson-target-spec)
}

in_firmware() {
  export PYTHONDONTWRITEBYTECODE=1
  o=/w/out/fw
  for rev in 4.18 4.8; do
    if [ $rev = 4.8 ]; then d=sloader48 f=prom-4-8; else d=sloader f=; fi
    sh $TC/test.sh sloader ${f:+--features $f}
    sh $TC/build.sh sloader mips-r5000-none $o/$d $f
    python3 $P/tools/check_build.py --rev $rev $o/$d/sloader.elf $o/$d/sloader.bin $P/sloader/src $OBJDUMP $NM
    (cd $P/sloader/tests && SHOJI_SLOADER_BUILD=$o/$d NM=$NM python3 -m unittest test_asm)
  done
  sh $TC/test.sh post1
  sh $TC/build.sh post1 mips-r5000-none $o/post1
  python3 $P/tools/check_post1.py $o/post1/post1.elf $o/post1/post1.bin $P/post1/src $OBJDUMP $NM
  sh $TC/test.sh firmware
  sh $TC/test.sh firmware --features os-type
  sh $TC/build.sh firmware mips-r5000-none $o/firmware
  python3 $P/tools/check_firmware.py $o/firmware/firmware.elf $o/firmware/firmware.bin $P/firmware/src $OBJDUMP $NM
  # the same sources, little-endian
  for c in sloader post1 firmware; do sh $TC/build.sh $c mipsel-r5000-none $o/$c-le; done
  # with the NT ARC layer's hand-over (the layer itself is the devarc step's o2prom build)
  SHOJI_VARIANT=ship sh $TC/build.sh firmware mipsel-r5000-none $o/firmware-le-arc arcfw
  # the dual-order image's parts (tools/pack/dualpack.py): the little-endian loaders and firmware at the flash shift, the
  # big-endian firmware at -Oz, and stage two in both orders, which the packer's tests run in Unicorn
  shift=$(python3 /src/tools/pack/dualpack.py shift)
  for c in sloader post1; do SHOJI_FLASH_SHIFT=$shift sh $TC/build.sh $c mipsel-r5000-none $o/$c-le-dual; done
  SHOJI_VARIANT=ship SHOJI_FLASH_SHIFT=$shift sh $TC/build.sh firmware mipsel-r5000-none $o/firmware-le-dual arcfw
  SHOJI_FW_OPT=z sh $TC/build.sh firmware mips-r5000-none $o/firmware-be-oz
  # the big-endian ship build (cube and glint) has its own -Oz size limits, which only a link checks
  SHOJI_VARIANT=ship sh $TC/build.sh firmware mips-r5000-none $o/firmware-be-ship
  for t in mips mipsel; do sh $TC/build.sh unpack $t-r5000-none $o/unpack-$t; done
  (cd /src/tools/pack && O2UNPACK_BE=$o/unpack-mips/unpack.bin O2UNPACK_LE=$o/unpack-mipsel/unpack.bin python3 -m unittest -v test_dualpack)
}

# The free link of a CPU PROM (build.sh --layout free): image, address map and the checks over them, then the differential
# scenarios whose names match each argument (an empty one is the whole set).
free_link_check() {
  port=$1 payload=$2 elf=$3
  shift 3
  d=$(dirname "$elf")
  up=$(echo "$port" | tr a-z A-Z)
  python3 -I /src/tools/pack/freelink.py image "$port" "$payload" "$elf" "$d/$port.free.img" "$d/$port.free.map"
  python3 -I /src/tools/pack/freelink.py check "$port" "$payload" "$d/$port.free.img" "$d/$port.free.map" "$elf"
  (cd /src/tools/pack && env "${up}PROM_PAYLOAD=$payload" "${up}PROM_FREE_ELF=$elf" python3 -m unittest -v "test_freelink.Committed.test_$port")
  for only in "$@"; do
    python3 -W ignore -I /src/tools/ip27prom-diff/run.py --machine "$port" --free --only "$only" "$payload" "$elf" | tail -1
    [ "${PIPESTATUS[0]}" = 0 ] || return 1
  done
}

# The little-endian free link of a CPU PROM: the ELF only, since its image waits on the flash reading. Run last in a step,
# so a broken build cannot hide the big-endian checks. Arguments: port, output directory, the ELF's name in it.
le_free_link() {
  sh /src/$1/prom/build.sh --order le --layout free "$2"
  python3 -I /src/tools/pack/freelink.py elf "$1" "$2/$3"
}

# the IP27 CPU PROM rebuild, in the free layout (build.sh's default): builds, and the packed image's unpacker builds and rebuilds
# the free-linked hybrid's copy in Unicorn
in_ip27prom() {
  export PYTHONDONTWRITEBYTECODE=1
  elf=/w/out/ip27prom/ip27prom.elf
  sh /src/ip27/prom/build.sh /w/out/ip27prom
  sh /src/ip27/prom/unpack/build.sh /w/out/ip27unpack
  (cd /src/tools/pack && IP27PROM_FREE_ELF=$elf IP27UNPACK_ELF=/w/out/ip27unpack/ip27unpack.elf python3 -m unittest -v test_ip27pack)
  (cd /src/tools/ip27prom-diff && IP27PROM_ELF=$elf python3 -m unittest -v test_harness.PayloadTests)
  [ -z "${IP27PROM_PAYLOAD:-}" ] || python3 -I /src/tools/pack/datamap.py check "$IP27PROM_PAYLOAD" /src/ip27/prom/data.txt $elf
  [ -z "${IP27PROM_PAYLOAD:-}" ] || free_link_check ip27 "$IP27PROM_PAYLOAD" $elf ""
  le_free_link ip27 /w/out/ip27prom-le ip27prom-le.elf
}

# the IP27 CPU PROM at SGI's addresses, kept for reference (build.sh --layout sgi): the build, its data map and the scenarios on the
# hybrid overlay.py writes. Not in the default set: the free layout is the main build.
in_ip27prom_sgi() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip27/prom/build.sh --layout sgi /w/out/ip27prom-sgi
  (cd /src/tools/ip27prom-diff && IP27PROM_LAYOUT=sgi IP27PROM_ELF=/w/out/ip27prom-sgi/ip27prom-sgi.elf python3 -m unittest -v test_harness.PayloadTests)
  [ -z "${IP27PROM_PAYLOAD:-}" ] || python3 -I /src/tools/pack/datamap.py check "$IP27PROM_PAYLOAD" /src/ip27/prom/data.txt /w/out/ip27prom-sgi/ip27prom-sgi.elf
}

# the IP27 base I/O PROM monitor rebuild: builds, and the differential scenarios run against SGI's monitor image when the user supplies it
in_io6prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip27/baseio/build.sh /w/out/io6prom
  if [ -n "${IO6PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/ip27prom-diff/run.py --machine io6 "$IO6PROM_PAYLOAD" /w/out/io6prom/io6prom.elf
  else
    echo "io6prom: IO6PROM_PAYLOAD not set, the differential scenarios skip"
  fi
}

# the IP30 (Octane) PROM rebuild: builds, and the differential scenarios run against SGI's image when the user supplies it
in_ip30prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip30/prom/build.sh /w/out/ip30prom
  if [ -n "${IP30PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/ip27prom-diff/run.py --machine ip30 "$IP30PROM_PAYLOAD" /w/out/ip30prom/ip30prom.elf
  else
    echo "ip30prom: IP30PROM_PAYLOAD not set, the differential scenarios skip"
  fi
}

# the IP35 CPU PROM rebuild: builds, and the differential scenarios run against SGI's payload when the user supplies it
in_ip35prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip35/prom/build.sh /w/out/ip35prom
  if [ -n "${IP35PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/datamap.py check "$IP35PROM_PAYLOAD" /src/ip35/prom/data.txt /w/out/ip35prom/ip35prom.elf
    python3 -W ignore /src/tools/ip27prom-diff/run.py --machine ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom/ip35prom.elf
  else
    echo "ip35prom: IP35PROM_PAYLOAD not set, the differential scenarios skip"
  fi
  sh /src/ip35/prom/build.sh --layout free /w/out/ip35prom-free
  [ -z "${IP35PROM_PAYLOAD:-}" ] || free_link_check ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom-free/ip35prom-free.elf ""
  le_free_link ip35 /w/out/ip35prom-le-free ip35prom-le-free.elf
}

# the Indy and Indigo2 PROM rebuild: builds, and the differential scenarios run against SGI's image when the user supplies it
in_ip24prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip22/prom/build.sh /w/out/ip24prom
  if [ -n "${IP24PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/ip27prom-diff/run.py --machine ip24 "$IP24PROM_PAYLOAD" /w/out/ip24prom/ip24prom.elf
  else
    echo "ip24prom: IP24PROM_PAYLOAD not set, the differential scenarios skip"
  fi
}

in_devarc() {
  sh /src/devarc/build.sh ip27 /w/out/devarc-ip27
  FEATURES=,origin2000 sh /src/devarc/build.sh ip27 /w/out/devarc-ip27-o2k
  FEATURES=,ramdisk sh /src/devarc/build.sh ip27 /w/out/devarc-ip27-ram
  sh /src/devarc/build.sh ip35 /w/out/devarc-ip35
  sh /src/devarc/build.sh ip30 /w/out/devarc-ip30
  sh /src/devarc/build.sh ip27chain /w/out/devarc-ip27chain
  sh /src/chainload/ip27/build.sh /w/out/chainload-ip27
  sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain
  FEATURES=,pic sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-pic
  sh /src/chainload/ip35/build.sh /w/out/chainload-ip35
  FEATURES=,newport sh /src/devarc/build.sh ip22 /w/out/devarc-ip22
  python3 -I /src/chainload/ip22/test_hook.py /w/out/devarc-ip22/prom-patch.txt /w/out/devarc-ip22/prom-patch-indigo2.txt
  FEATURES=,newport,indigo2 sh /src/devarc/build.sh ip22 /w/out/devarc-ip22-indigo2
  FEATURES=,newport,ramdisk sh /src/devarc/build.sh ip22 /w/out/devarc-ip22-ram
  sh /src/devarc/build.sh o2 /w/out/devarc-o2
  FEATURES=,ramdisk sh /src/devarc/build.sh o2 /w/out/devarc-o2-ram
  sh /src/devarc/build.sh o2prom /w/out/devarc-o2prom
}

# unpack kits into /w/kits (nt4 into /w/nt4): once per cache when there is one
extract() {
  if [ -n "${SHOJI_CACHE:-}" ]; then python3 -I $BC kits "$@"; else KITS="$*" sh /src/tools/toolchain/extract.sh; fi
}

# the kits: from the kits image, or unpacked once from the mirror
kits_ready() {
  if [ -d /opt/nt/kits ]; then
    ln -sfn /opt/nt/kits /w/kits
    ln -sfn /opt/nt/nt4 /w/nt4
  elif [ ! -e /w/.kits-done ]; then
    [ -d /mirror ] || { echo "no kits: set NT_KITS to the mirror, or use the kits image" >&2; return 1; }
    extract $KITS && touch /w/.kits-done
  fi
}

# the visws do-nothing HALs (XP SP3, Windows 2000 SP4, XP x64 SP2) against their stock export surfaces
in_hals_x86() {
  if [ ! -d /mirror ]; then
    for k in $KITS_X86; do [ -d /opt/nt/kits/$k ] || { echo "skipped: kits missing ($k)"; return 0; }; done
    [ -e /w/kits ] || ln -sfn /opt/nt/kits /w/kits
  else
    for k in $KITS_X86; do
      [ -d /w/kits/$k ] || extract $k
    done
  fi
  ran=0
  for t in xp-sp3:wdk71,xpsp3 w2k-sp4:ddk03,w2ksp4 xp64-sp2:wdk71,xp64sp2; do
    need=${t#*:}
    if [ -d /w/kits/${need%,*} ] && [ -d /w/kits/${need#*,} ]; then
      echo "-- ${t%:*}"; sh /src/tools/toolchain/build-hal-x86.sh "${t%:*}"; ran=$((ran + 1))
    else
      echo "skipped: ${t%:*}: kits missing (${need/,/ })"
    fi
  done
  [ $ran -gt 0 ] || echo "skipped: kits missing"
}

# the visws loader: a Rust x86 PE for the Visual Workstation's PROM. No kits; it fails when the toolchain is missing
in_loader_x86() {
  # the hive reader is the one loader module that builds on the host
  rustc --edition 2024 --test /src/visws/loader/src/hive.rs -o /w/hive-test && /w/hive-test
  sh /src/visws/loader/build.sh /w/out/loader-x86
}

# the NT 4.0 x86 driver and DLL build and image check, proved on fixtures: the checker against good and broken images,
# then the Rust fixtures through the full build. The ddk40x import-name check runs when the kit is there.
in_drivers_x86() {
  python3 -I /src/tools/toolchain/test_check_image_x86.py
  if [ -d /mirror ] && [ ! -d /opt/nt/kits/ddk40x ]; then
    [ -d /w/kits/ddk40x ] || extract ddk40x
  fi
  sh /src/tools/toolchain/build-drivers-x86.sh /w/out/drivers-x86
}

in_hals() {
  kits_ready
  for pre in /src/*/prebuild.sh; do
    port=$(basename "$(dirname "$pre")")
    sh /src/$port/build.sh hal
    python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
  done
  sh /src/ip32/build.sh smoke
}

in_drivers() {
  kits_ready
  for b in /src/drivers/*/build.sh /src/ip27/video/build.sh /src/tools/bootcheck/envtest/build.sh; do sh "$b"; done
}

# the first drivers, C and Rust, and the spike HAL
in_spike() {
  kits_ready
  T=/src/tools/toolchain
  mkdir -p /w/spike
  cp -r $T/build.sh $T/build-c.sh $T/build-rust.sh $T/mkinc.sh $T/elf2coff.py $T/peinfo.py $T/check-image.py \
    $T/verify.sh $T/extract.sh $T/src /w/spike/
  cp -r $T/rust-driver /w/
  sh /w/spike/build.sh
  sh /w/spike/verify.sh
  sh /w/spike/build-c.sh
  sh /w/spike/build-rust.sh
}

# the IA-64 Rust spike: an EFI application, and a kernel driver linked by the WDK's IA-64 LINK
in_ia64_efi() {
  sh /src/tools/toolchain/ia64/build.sh efi /w/out/ia64-efi
}

in_ia64_tables() {
  sh /src/tools/toolchain/ia64/build.sh tables /w/out/ia64-tables
}

in_ia64_abi() {
  sh /src/tools/toolchain/ia64/build.sh abi /w/out/ia64-abi
}

in_ia64_probe() {
  sh /src/tools/toolchain/ia64/build.sh probe /w/out/ia64-probe
}

in_ia64_sintwo() {
  sh /src/tools/toolchain/ia64/build.sh sintwo /w/out/ia64-sintwo
}

in_ia64_drv() {
  if [ -d /mirror ]; then
    [ -d /w/kits/wdk71ia64 ] || extract wdk71ia64
  elif [ -d /opt/nt/kits/wdk71ia64 ]; then
    mkdir -p /w/kits && ln -sfn /opt/nt/kits/wdk71ia64 /w/kits/wdk71ia64
  fi
  [ -d /w/kits/wdk71ia64 ] || { echo "skipped: kits missing (wdk71ia64)"; return 0; }
  KITS=/w/kits sh /src/tools/toolchain/ia64/build.sh drv /w/out/ia64-drv
}

failed=()
run_steps() {
  for s in "$@"; do
    echo "== $s"
    ( set -e; "in_${s//-/_}" )
    rc=$?
    [ $rc -ne 0 ] || [ -z "${SHOJI_CACHE:-}" ] || python3 -I $BC prefix publish /w/prefix
    if [ $rc -eq 0 ]; then echo "-- $s ok"; else echo "-- $s FAILED ($rc)"; failed+=("$s"); fi
  done
  if [ ${#failed[@]} -gt 0 ]; then echo "FAILED: ${failed[*]}"; exit 1; fi
}

if [ -n "${SHOJI_NATIVE:-}" ]; then
  [ -n "$work" ] || { echo "build-all: -w WORK_DIR is required inside the image" >&2; exit 2; }
  mkdir -p "$work"
  [ -e /src ] || ln -s "$repo" /src
  [ -e /w ] || ln -s "$(cd "$work" && pwd)" /w
  mkdir -p -m 700 /tmp/xdg
  mkdir -p /w/home /w/prefix
  export WINEPREFIX=/w/prefix HOME=/w/home XDG_RUNTIME_DIR=/tmp/xdg CARGO_HOME=/w/cargo-home
  if [ -n "${SHOJI_CACHE:-}" ]; then
    # a cache that cannot be used leaves the cargo home in the work directory
    if home=$(python3 -I $BC cargo-home 2>/dev/null) && [ -n "$home" ]; then
      export CARGO_HOME=$home
      exec 8>"$home/../users.lock"  # shared while this build runs, so a trim elsewhere leaves the cargo home alone
      flock -s 8
    fi
    python3 -I $BC prefix seed /w/prefix
  fi
  ( run_steps "${steps[@]}" )
  rc=$?
  exec 8>&-
  [ -z "${SHOJI_CACHE:-}" ] || python3 -I $BC cargo-trim >&2 || true
  exit $rc
fi

# ---- on the host: build what is asked, then run each step in the container

engine=${CONTAINER_ENGINE:-podman}
toolchain=${TOOLCHAIN_IMAGE:-localhost/shoji-toolchain}
kits_image=${SHOJI_KITS_IMAGE:-localhost/shoji-kits}
ia64_image=${SHOJI_IA64_IMAGE:-localhost/shoji-ia64}
build_toolchain() { "$engine" build --memory 8g -t "$toolchain" -f "$here/Containerfile" "$here"; }
build_ia64() {
  "$engine" image exists "$toolchain" || build_toolchain || return 1
  mkdir -p "$work/rustc-build"
  "$engine" build --memory 48g -v "$work/rustc-build":/rustc-build --build-arg TOOLCHAIN="$toolchain" \
    -t "$ia64_image" -f "$here/Containerfile.ia64" "$here"
}
die() { echo "build-all: $*" >&2; exit 1; }

# Without -w, use Launcher's throwaway root, not the small shared /tmp tmpfs that unflagged builds filled.
if [ -z "$work" ]; then
  root=$(cat "${XDG_CONFIG_HOME:-$HOME/.config}/origami/throwaway-root" 2>/dev/null || true)
  if [ -n "$root" ] && [ -d "$root/tmp" ]; then work=$(mktemp -d "$root/tmp/shoji-build.XXXXXX")
  else work=$(mktemp -d "${TMPDIR:-/tmp}/shoji-build.XXXXXX"); fi
fi
mkdir -p "$work"
work=$(cd "$work" && pwd)
echo "work directory $work"

python3 -I "$here/../buildcache/buildcache" trim >&2 || true
todo=()
for s in "${steps[@]}"; do
  case $s in
  image) build_toolchain || die "image build failed" ;;
  kits-image)
    [ -n "${NT_KITS:-}" ] || die "kits-image needs NT_KITS, the mirror root"
    build_toolchain || die "image build failed"
    "$engine" build --memory 8g -v "$NT_KITS":/mirror:ro --build-arg TOOLCHAIN="$toolchain" \
      -t "$kits_image" -f "$here/Containerfile.kits" "$here" || die "kits image build failed" ;;
  ia64-image) build_ia64 || die "ia64 image build failed" ;;
  *) todo+=("$s") ;;
  esac
done
[ ${#todo[@]} -gt 0 ] || exit 0
"$engine" image exists "$toolchain" || build_toolchain || die "image build failed"

for s in "${todo[@]}"; do
  if [ "${s#ia64-}" != "$s" ]; then
    "$engine" image exists "$ia64_image" || build_ia64 || { echo "-- $s FAILED: no ia64 image"; failed+=("$s"); continue; }
    img=$ia64_image
  elif ! needs_kits "$s"; then img=$toolchain
  elif [ -n "${NT_KITS:-}" ]; then img=$toolchain
  else
    "$engine" image exists "$kits_image" || { echo "-- $s FAILED: no kits (set NT_KITS or build the kits image)"; failed+=("$s"); continue; }
    img=$kits_image
  fi
  mounts=${CTR_MOUNTS:-}
  [ -z "${IP27PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP27PROM_PAYLOAD:/ip27prom.bin:ro -e IP27PROM_PAYLOAD=/ip27prom.bin"
  [ -z "${IP27PROM_MUTATION:-}" ] || mounts="$mounts -e IP27PROM_MUTATION=$IP27PROM_MUTATION"
  [ -z "${IO6PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IO6PROM_PAYLOAD:/io6prom.elf:ro -e IO6PROM_PAYLOAD=/io6prom.elf"
  [ -z "${IP30PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP30PROM_PAYLOAD:/ip30prom.bin:ro -e IP30PROM_PAYLOAD=/ip30prom.bin"
  [ -z "${IP35PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP35PROM_PAYLOAD:/ip35prom.bin:ro -e IP35PROM_PAYLOAD=/ip35prom.bin"
  [ -z "${IP24PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP24PROM_PAYLOAD:/ip24prom.bin:ro -e IP24PROM_PAYLOAD=/ip24prom.bin"
  CTR_MOUNTS=$mounts TOOLCHAIN_IMAGE=$img "$here/ctr" "$work" bash /src/tools/toolchain/build-all.sh -w /w "$s" || failed+=("$s")
done
[ ${#failed[@]} -eq 0 ] || { echo "FAILED: ${failed[*]}"; exit 1; }
echo "all steps ok"
