#!/bin/bash
# usage: build-all.sh [-w WORK_DIR] [-j JOBS] [STEP...]   Runs every suite and builds and checks every image,
# in the toolchain image, and exits non-zero if any step fails (the rest still run).
#   check    host tests, firmware, devarc, loader-x86 and drivers-x86 builds and checks: needs no kits (hals-x86 runs when the
#            x86 kits and media are there, else prints "skipped: kits missing" and passes; drivers-x86 skips only its
#            check of import names against the ddk40x libraries)
#   images   HAL, driver and spike images with their image checks: needs the NT kits
#   all      both (the default)
# or single steps: tooling host-tests firmware recomp devarc ip27prom io6prom ip30prom ip35prom ip35baseio ip24prom ip32prom hals-x86 loader-x86 drivers-x86 hals drivers spike. Three more commands build the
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
# On the host with the cache on, each step (and each HAL and driver image of `hals` and `drivers`) is a job in a container and work directory of its
# own, up to -j N at a time (SHOJI_JOBS, default a quarter of the CPUs, at most 8). A job's log is WORK_DIR/logs/JOB.log, printed when it ends, and its
# out/ is merged into WORK_DIR/out when all have. The summary gives each job's wall time. Without the cache the steps run one after the other in WORK_DIR.
# `ip27prom-sgi`, in no group, builds the IP27 CPU PROM at SGI's addresses (build.sh --layout sgi) for reference; the free layout is the main build.
# IP27PROM_PAYLOAD, the path of promkit's unpacked ip27prom.bin, lets the ip27prom step also run the differential scenarios;
# IP27PROM_MUTATION=skip or a comma list of offsets scopes its mutation test for a package build
# (tools/promdiff) against the ELF it builds. IP35PROM_PAYLOAD, promkit's ip35prom.bin, does the same
# for the ip35prom step, IP24PROM_PAYLOAD, the Indy's 512 KiB ip24prom-5.3revB10.bin, for the ip24prom step (IP22PROM_PAYLOAD, the Indigo2's
# ip22prom-5.3revE.bin, makes the same step build the Rev E rebuild, check that it gives the image back outside its Rust functions and run the Rev E scenarios), IP30PROM_PAYLOAD
# (promkit's image.bin of IP30prom.bin) for the ip30prom step, IP32PROM_PAYLOAD, promkit's unpack directory of the O2's 4.18 image,
# for the ip32prom step and IO6PROM_PAYLOAD, the base I/O monitor's ELF that the ip27prom.bin payload
# carries (`tools/pack/baseio.py extract PAYLOAD OUT.elf`), for the io6prom step. The ip35baseio step needs no payload of its
# own: it takes the IP35 monitor out of IP35PROM_PAYLOAD and checks that the rebuild laid over it gives back every byte.
# On the host each of them that is not set defaults to its image on the run tool's test bench (the directory SHOJI_BENCH names, which every
# bench env file sets: ip27/ip27prom.payload.bin, ip27/io6prom.elf, ip30/ip30prom.payload.bin, ip35/ip35prom.payload.bin,
# ip24/ip24prom-5.3revB10.bin, ip22/ip22prom-5.3revE.bin, ip32/prom-unpack) when the file is there, so a landing runs every PROM's scenarios. A variable that is set wins, and set to
# nothing it skips that PROM's scenarios, which print that they skipped. With SHOJI_BENCH unset nothing is defaulted and they skip.
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
CHECK="tooling host-tests firmware recomp devarc ip27prom io6prom ip30prom ip35prom ip35baseio ip24prom ip32prom hals-x86 loader-x86 drivers-x86"
IMAGES="hals drivers spike"
REFERENCE="ip27prom-sgi"
IA64="ia64-efi ia64-tables ia64-abi ia64-probe ia64-sintwo ia64-drv"
KITS="ddk40x vc40x win32sdk35 ddk40b2 msvcnt nt4"
# the visws HAL checks: import libraries, and the stock HAL and kernels to check against
KITS_X86="wdk71 ddk03 xpsp3 w2ksp4 xp64sp2"

usage() { sed -n '2,/^set -u/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit "${1:-0}"; }

work=
jobs_max=${SHOJI_JOBS:-}
steps=()
while [ $# -gt 0 ]; do
  case $1 in
  -w) work=$2; shift 2 ;;
  -j) jobs_max=$2; shift 2 ;;
  -h | --help) usage ;;
  check) steps+=($CHECK); shift ;;
  images) steps+=($IMAGES); shift ;;
  all) steps+=($CHECK $IMAGES); shift ;;
  *) steps+=("$1"); shift ;;
  esac
done
[ ${#steps[@]} -gt 0 ] || steps=($CHECK $IMAGES)
for s in "${steps[@]}"; do
  case " $CHECK $IMAGES $REFERENCE $IA64 image kits-image ia64-image " in *" ${s%%:*} "*) ;; *) echo "build-all: unknown step $s" >&2; usage 2 >&2 ;; esac
done

needs_kits() { case " $IMAGES " in *" $1 "*) return 0 ;; esac; return 1; }
# the image steps link under Wine, the others need no prefix
needs_wine() { case " $IMAGES $IA64 " in *" $1 "*) return 0 ;; esac; return 1; }

# ---- steps, run inside the toolchain image with the checkout at /src and the work directory at /w

NM=mips-linux-gnu-nm
OBJDUMP=mips-linux-gnu-objdump
P=/src/ip32/prom
TC=/src/ip32/toolchain
BC=/src/tools/buildcache/buildcache

in_tooling() {
  export PYTHONDONTWRITEBYTECODE=1
  (cd /src/tools/pack && python3 -m unittest test_pack test_overlay test_funcmap test_asmgen test_ip27pack test_layerslot test_dualpack test_o2flash test_baseio test_lzmatune test_datamap test_freelink test_startblock test_ip27dual test_modmap test_ip22reloc test_ip22early test_ip22dual test_ip27le test_ip35le test_leasm)
  (cd /src/tools/pack/elite && python3 -m unittest test_mipsplit)
  (cd /src/tools/pack/elite && python3 -m unittest test_cm)
  (cd /src/tools/pack/elite && python3 -m unittest test_elite)
  (cd /src/ip27/prom/tools && python3 -m unittest test_ovf_layout test_build_rs test_build_sh test_names)
  (cd /src/ip27/prom/tools && python3 -m unittest test_hw test_boot_flash_window test_cache_self_test_tables test_vector_read_cells test_frame_tables test_i2c_counts)
  (cd /src/ip35/prom/tools && python3 -m unittest test_hw)
  (cd /src/ip35/baseio/tools && python3 -m unittest test_genpk)
  (cd /src/ip27/prom/tools && python3 -m unittest test_ostype)
  (cd /src/tools/compare && python3 -m unittest test_promtrace test_scenario)
  (cd /src/tools/vhdisk && python3 -m unittest test_vhdisk)
  (cd /src/tools/release && python3 -m unittest test_release test_build_iris test_disks)
  (cd /src/tools/gapsummary && python3 -m unittest test_gapsummary)
  (cd /src/tools/recomp-devtrace && python3 -m unittest test_check)
  (cd /src/tools/recomp-image && python3 -m unittest test_build_image)
  (cd /src/tools/statuspages && python3 -m unittest test_statuspages && ./statuspages --check)
  (cd /src/tools/ntsetup && python3 -m unittest test_devrefresh test_oemtree test_clonename test_probecheck test_checkinstall test_sifedit test_mktxtsetup test_mkoem test_setupcache test_update test_irixfw test_ip35_family test_audio_unattend test_ip22_family)
  (cd /src/tools/ntsetup/probes && python3 -m unittest test_oemprobe)
  (cd /src/tools/sgimkiso && CARGO_TARGET_DIR=/w/target-sgimkiso cargo test --locked)
  (cd /src/tools/shoji-pack && CARGO_TARGET_DIR=/w/target-shoji-pack cargo test --locked && CARGO_TARGET_DIR=/w/target-shoji-pack cargo clippy --locked --all-targets -- -D warnings && CARGO_TARGET_DIR=/w/target-shoji-pack cargo build --locked --release)
  sh /src/tools/pack/build-prom-unpack-harness.sh /w/prom-unpack-bins
  (cd /src/tools/pack && PROM_UNPACK_DIR=/w/prom-unpack-bins SHOJI_PACK_BIN=/w/target-shoji-pack/release/shoji-pack python3 -m unittest -v test_prom_unpack)
  (cd /src/drivers/bochsvga && python3 -m unittest test_oemsetup)
  (cd /src/ip27/setup-vga && python3 -m unittest test_setup)
  (cd /src/ip27 && python3 -m unittest test_setup_dirs)
  (cd /src/ip27/setup-onyx2 && python3 -m unittest)
  (cd /src/ip27/setup && python3 -m unittest)
  (cd /src/tools/bootcheck && python3 -m unittest test_bootcheck test_o2play test_videorec test_stage_build test_memwatch test_serialtest test_reflashimage test_audiochain test_runchecks test_checkrow test_boot_cases test_ntfsread)
  (cd /src/tools/bootcheck/envtest && CARGO_TARGET_DIR=/w/target-envtest cargo test --offline)
  (cd /src/tools/os-type-nt && CARGO_TARGET_DIR=/w/target-os-type cargo test --offline)
  (cd /src/ip22/prom/tools && python3 -m unittest test_ostype test_handover test_mkflash test_mcinit test_newport test_env test_functions_reve test_genrebuild test_lecensus test_revemap test_reveport test_checkreve)
  (cd /src/ip30/prom/tools && python3 -m unittest test_handover test_mkflash test_nvram)
  python3 -I /src/chainload/ip27/test_clear_spb.py
  (cd /src/ip30/setup && python3 -m unittest)
  (cd /src/ip32/setup && python3 -m unittest)
  (cd /src/ip32/smoke && python3 -m unittest)
  (cd /src/devarc && python3 -m unittest test_o2_cache_keys test_o2_serial_nodes test_o2_net_node test_o2prom_clock test_o2_byte_order test_o2_cold_reset test_o2_scsi test_flash_lane test_flash_conf test_isp_wait test_ip27_park test_ip30_park test_ip35_park test_prelude test_console_log test_stop_dump test_launch_capture test_no_thp test_run_iris)
  for d in crime kona odsy; do (cd /src/drivers/$d && python3 -m unittest test_oemsetup); done
  (cd /src/drivers/crime && python3 -m unittest test_ship)
  (cd /src/drivers/mgras && python3 -m unittest test_display_inf)
  python3 -I /src/tools/bootcheck/bootcheck lint
  (cd /src/tools/leakcheck && python3 -m unittest test_leakcheck)
  (cd /src && python3 -I tools/leakcheck/leakcheck)
  # the commits a landing adds, when the checkout knows origin/main (a CI push is checked by the workflow, with its own range)
  (cd /src && if git rev-parse -q --verify origin/main >/dev/null 2>&1; then python3 -I tools/leakcheck/leakcheck --range origin/main..HEAD; fi)
  (cd /src/devarc && python3 -m unittest test_ip22_serial_nodes test_ip22_scsi_nodes test_ip22_impact_node test_ip22_cpu test_ip35_park test_ip35_nodes test_ip35_cpu test_ip35_serial_nodes test_ip35_vpro test_ip30_command test_ip30_park test_ip30_pciassign test_ip30_serial_nodes test_ip30_tree test_ip30_vpro test_ip30_xio test_system_id)
  (cd /src/ip30/setup && python3 -m unittest test_setup)
  (cd /src/tools/bootslot && python3 -m unittest test_bootslot test_jobstate test_round)
  (cd /src/tools/recomp && python3 -m unittest test_recomp test_correctness)
  (cd /src/tools/prommerge && python3 -m unittest test_prommerge)
  (cd /src/tools/promfast && python3 -m unittest test_promfast)
  (cd /src/tools/defs-pin && python3 -m unittest test_defs_pin)
  python3 -I /src/tools/defs-pin/defs-pin check
  (cd /src/tools/buildcache && python3 -m unittest test_buildcache)
  python3 -I /src/tools/toolchain/test_workspaces.py
  python3 -I /src/tools/toolchain/test_test_host.py
  python3 -I /src/tools/toolchain/test_shared_target.py
  python3 -I /src/tools/toolchain/test_cargo_units.py
  python3 -I /src/tools/toolchain/test_ship_features.py
  python3 -I /src/tools/toolchain/test_hal_debug_strings.py
  python3 -I /src/tools/toolchain/test_linkpad.py
  python3 -I /src/tools/toolchain/test_bench_payloads.py
  python3 -I /src/ip32/prom/tools/run/test_run_env.py
  python3 -I /src/ip32/prom/tools/run/test_o2dialog.py
  python3 -I /src/tools/bench/test_check.py
  python3 -I /src/tools/toolchain/test_engine.py
  python3 -I /src/tools/toolchain/test_wine_session.py
  python3 -I /src/tools/toolchain/test_ctr_run.py
  (cd /src/tools/landing-steps && python3 -m unittest test_landing_steps)
  (cd /src/tools/lint-mmio && python3 -m unittest test_lint_mmio)
  python3 -I /src/tools/lint-mmio/lint-mmio
  (cd $P/tools && python3 -m unittest test_post1_harness)
  (cd $P/tools && python3 -m unittest test_alt_copy_qemu test_run_r5)
  (cd /src/tools/promdiff && python3 -m unittest test_harness test_discover test_o2 test_ip22 test_generated)
  (cd /src/tools/scengen && python3 -m unittest test_scengen)
  python3 $P/tools/check_modules.py $P/firmware-modules.json
}

in_host_tests() {
  for t in /src/*/test.sh; do sh "$t"; done
  # the Origin 200 spike branch's lane model, in the crates that carry it
  sh /src/tools/toolchain/test-host.sh . -p bridge -p ioc3 --features bridge/spike-model,ioc3/spike-model
  sh /src/tools/toolchain/test-host.sh .
  sh /src/tools/odsy-modes/test.sh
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
    python3 -W ignore -I /src/tools/promdiff/run.py --machine "$port" --free --only "$only" "$payload" "$elf" | tail -1
    [ "${PIPESTATUS[0]}" = 0 ] || return 1
  done
}

# The little-endian free link of a CPU PROM: the ELF's placement, and with the user's payload (a fifth argument) the PROM's RAM image
# laid over it. Run last in a step, so a broken build cannot hide the big-endian checks. Arguments: port, output directory, the ELF's
# name in it, the features to build with (may be empty), the payload.
le_free_link() {
  sh /src/$1/prom/build.sh --order le --layout free ${4:+--features "$4"} "$2"
  python3 -I /src/tools/pack/freelink.py elf "$1" "$2/$3"
  [ -z "${5:-}" ] || {
    python3 -I /src/tools/pack/freelink.py image "$1" "$5" "$2/$3" "$2/$1.le.img" "$2/$1.le.map"
    python3 -I /src/tools/pack/freelink.py check "$1" "$5" "$2/$1.le.img" "$2/$1.le.map" "$2/$3"
    pu=$(echo "$1" | tr a-z A-Z)
    (cd /src/tools/pack && env "${pu}PROM_PAYLOAD=$5" "${pu}PROM_LE_FREE_ELF=$2/$3" python3 -m unittest -v test_freelink.Committed)
  }
}

# The IP35's little-endian code-area image (tools/pack/ip35le.py) around the image le_free_link laid over the payload, with a stand-in layer: the
# slot, the mode word and both byte sums, not the layer itself.
le_flash_check() {
  d=$1
  head -c 20000 /dev/zero | tr '\0' 'x' >"$d/layer.bin"
  python3 -I /src/tools/pack/ip35le.py image "$d/ip35.le.img" "$d/layer.bin" "$d/ip35prom-le-free.elf" "$d/flash.bin"
  python3 -I /src/tools/pack/ip35le.py check "$d/flash.bin" "$d/ip35.le.img" "$d/layer.bin" "$d/ip35prom-le-free.elf"
}

# the IP27 CPU PROM rebuild, in the free layout (build.sh's default): builds, and the packed image's unpacker builds and rebuilds
# the free-linked hybrid's copy in Unicorn
in_ip27prom() {
  export PYTHONDONTWRITEBYTECODE=1
  elf=/w/out/ip27prom/ip27prom.elf
  sh /src/ip27/prom/build.sh /w/out/ip27prom
  sh /src/ip27/prom/unpack/build.sh /w/out/ip27unpack
  (cd /src/tools/pack && IP27PROM_FREE_ELF=$elf IP27UNPACK_ELF=/w/out/ip27unpack/ip27unpack.elf python3 -m unittest -v test_ip27pack test_ip27dual)
  # the unpacker's deflate against gzip -6, and against SGI's own monitor stream when the payload is there
  io6=
  [ -z "${IP27PROM_PAYLOAD:-}" ] || { python3 -I /src/tools/pack/baseio.py extract "$IP27PROM_PAYLOAD" /w/out/io6prom.elf && io6=/w/out/io6prom.elf; }
  IO6PROM_ELF=$io6 sh /src/tools/toolchain/test-host.sh ip27/prom/unpack --release
  (cd /src/tools/promdiff && IP27PROM_ELF=$elf python3 -m unittest -v test_harness.PayloadTests)
  [ -z "${IP27PROM_PAYLOAD:-}" ] || python3 -I /src/tools/pack/datamap.py check "$IP27PROM_PAYLOAD" /src/ip27/prom/data.txt $elf
  # the scenarios on this ELF's free image already ran in PayloadTests above, under the same rule
  [ -z "${IP27PROM_PAYLOAD:-}" ] || free_link_check ip27 "$IP27PROM_PAYLOAD" $elf
  # the ship build (os-type, nt-handover) runs the same checks: its hand-over code must not move what the scenarios pin
  sh /src/ip27/prom/build.sh --features os-type,nt-handover /w/out/ip27prom-nt
  [ -z "${IP27PROM_PAYLOAD:-}" ] || free_link_check ip27 "$IP27PROM_PAYLOAD" /w/out/ip27prom-nt/ip27prom.elf ""
  le_free_link ip27 /w/out/ip27prom-le-nt ip27prom-le.elf os-type,nt-handover "${IP27PROM_PAYLOAD:-}"
  le_free_link ip27 /w/out/ip27prom-le ip27prom-le.elf "" "${IP27PROM_PAYLOAD:-}"
}

# the IP27 CPU PROM at SGI's addresses, kept for reference (build.sh --layout sgi): the build, its data map and the scenarios on the
# hybrid overlay.py writes. Not in the default set: the free layout is the main build.
in_ip27prom_sgi() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip27/prom/build.sh --layout sgi /w/out/ip27prom-sgi
  (cd /src/tools/promdiff && IP27PROM_LAYOUT=sgi IP27PROM_ELF=/w/out/ip27prom-sgi/ip27prom-sgi.elf python3 -m unittest -v test_harness.PayloadTests)
  [ -z "${IP27PROM_PAYLOAD:-}" ] || python3 -I /src/tools/pack/datamap.py check "$IP27PROM_PAYLOAD" /src/ip27/prom/data.txt /w/out/ip27prom-sgi/ip27prom-sgi.elf
}

# the IP27 base I/O PROM monitor rebuild: builds, and the differential scenarios run against SGI's monitor image when the user supplies it
in_io6prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip27/baseio/build.sh /w/out/io6prom
  if [ -n "${IO6PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/promdiff/run.py --machine io6 "$IO6PROM_PAYLOAD" /w/out/io6prom/io6prom.elf
  else
    echo "io6prom: IO6PROM_PAYLOAD not set, the differential scenarios skip"
  fi
}

# the IP30 (Octane) PROM rebuild: builds, and the differential scenarios run against SGI's image when the user supplies it
in_ip30prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip30/prom/build.sh /w/out/ip30prom
  if [ -n "${IP30PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/promdiff/run.py --machine ip30 "$IP30PROM_PAYLOAD" /w/out/ip30prom/ip30prom.elf
  else
    echo "ip30prom: IP30PROM_PAYLOAD not set, the differential scenarios skip"
  fi
  # the little-endian image: the reset path and the hand-over to the ARC layer (it holds none of SGI's functions)
  sh /src/ip30/prom/build.sh --order le /w/out/ip30prom-le
  (cd /src/ip30/prom/tools && IP30PROM_LE_ELF=/w/out/ip30prom-le/ip30prom-le.elf python3 -m unittest test_le_smoke)
  # the Octane2's: the same image with the V12's console install
  sh /src/ip30/prom/build.sh --order le --features vpro /w/out/ip30prom-le-vpro
  (cd /src/ip30/prom/tools && IP30PROM_LE_ELF=/w/out/ip30prom-le/ip30prom-le.elf IP30PROM_LE_VPRO_ELF=/w/out/ip30prom-le-vpro/ip30prom-le.elf python3 -m unittest test_le_vpro)
}

# the IP35 base I/O monitor rebuild (the nested monitor of the CPU PROM payload): builds, and the rebuilt functions laid over SGI's
# monitor must give back SGI's image byte for byte
in_ip35baseio() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip35/baseio/build.sh /w/out/ip35baseio
  if [ -n "${IP35PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/baseio.py extract "$IP35PROM_PAYLOAD" /w/ip35monitor.elf
    python3 -I /src/tools/pack/overlay.py --profile ip35baseio /w/ip35monitor.elf /w/out/ip35baseio/ip35baseio.elf /src/ip35/baseio/functions.txt /w/ip35hybrid.elf
    cmp /w/ip35monitor.elf /w/ip35hybrid.elf
    # and the CPU PROM payload takes the rebuilt monitor back unchanged
    python3 -I /src/tools/pack/baseio.py embed "$IP35PROM_PAYLOAD" /w/ip35hybrid.elf /w/ip35payload.bin
    cmp "$IP35PROM_PAYLOAD" /w/ip35payload.bin
  else
    echo "ip35baseio: IP35PROM_PAYLOAD not set, the byte comparison skips"
  fi
}

# the IP35 CPU PROM rebuild: builds, and the differential scenarios run against SGI's payload when the user supplies it
in_ip35prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip35/prom/build.sh /w/out/ip35prom
  export IP35PROM_ELF=/w/out/ip35prom/ip35prom.elf     # the little-endian checks compare against SGI's layout
  if [ -n "${IP35PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/datamap.py check "$IP35PROM_PAYLOAD" /src/ip35/prom/data.txt /w/out/ip35prom/ip35prom.elf
    python3 -W ignore /src/tools/promdiff/run.py --machine ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom/ip35prom.elf
  else
    echo "ip35prom: IP35PROM_PAYLOAD not set, the differential scenarios skip"
  fi
  sh /src/ip35/prom/build.sh --layout free /w/out/ip35prom-free
  [ -z "${IP35PROM_PAYLOAD:-}" ] || free_link_check ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom-free/ip35prom-free.elf ""
  # the ship build (os-type, nt-handover): the same checks, at SGI's addresses and in the free layout
  sh /src/ip35/prom/build.sh --features os-type,nt-handover /w/out/ip35prom-nt
  sh /src/ip35/prom/build.sh --layout free --features os-type,nt-handover /w/out/ip35prom-free-nt
  if [ -n "${IP35PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/datamap.py check "$IP35PROM_PAYLOAD" /src/ip35/prom/data.txt /w/out/ip35prom-nt/ip35prom.elf
    python3 -W ignore /src/tools/promdiff/run.py --machine ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom-nt/ip35prom.elf
    free_link_check ip35 "$IP35PROM_PAYLOAD" /w/out/ip35prom-free-nt/ip35prom-free.elf ""
  fi
  le_free_link ip35 /w/out/ip35prom-le-free ip35prom-le-free.elf "" "${IP35PROM_PAYLOAD:-}"
  # the little-endian free build on a little-endian CPU: every scenario, with the ones that still diverge listed (known-le.txt) and the
  # global pointer table, which that build reads in the CPU's order
  [ -z "${IP35PROM_PAYLOAD:-}" ] || python3 -W ignore /src/tools/promdiff/run.py --machine ip35 --free --known /src/tools/promdiff/known-ip35-le.txt "$IP35PROM_PAYLOAD" /w/out/ip35prom-le-free/ip35prom-le-free.elf | tail -3
  [ "${PIPESTATUS[0]}" = 0 ] || return 1
  [ -z "${IP35PROM_PAYLOAD:-}" ] || (cd /src/tools/promdiff && IP35PROM_LE_ELF=/w/out/ip35prom-le-free/ip35prom-le-free.elf python3 -m unittest -v test_harness.Ip35GpTableLittleEndian)
  le_free_link ip35 /w/out/ip35prom-le-free-nt ip35prom-le-free.elf os-type,nt-handover "${IP35PROM_PAYLOAD:-}"
  [ -z "${IP35PROM_PAYLOAD:-}" ] || le_flash_check /w/out/ip35prom-le-free-nt
}

# the Indy and Indigo2 PROM rebuild: builds, and the differential scenarios run against SGI's image when the user supplies it
in_ip24prom() {
  export PYTHONDONTWRITEBYTECODE=1
  sh /src/ip22/prom/build.sh /w/out/ip24prom
  if [ -n "${IP24PROM_PAYLOAD:-}" ]; then
    python3 -W ignore /src/tools/promdiff/run.py --machine ip24 "$IP24PROM_PAYLOAD" /w/out/ip24prom/ip24prom.elf
  else
    echo "ip24prom: IP24PROM_PAYLOAD not set, the differential scenarios skip"
  fi
  if [ -n "${IP22PROM_PAYLOAD:-}" ]; then
    sh /src/ip22/prom/build.sh --image reve /w/out/ip22prom-reve
    python3 -I /src/tools/pack/overlay.py --profile ip24 "$IP22PROM_PAYLOAD" /w/out/ip22prom-reve/ip24prom-reve.elf /src/ip22/prom/functions-reve.txt /w/out/ip22prom-reve/hybrid.bin
    python3 -I /src/ip22/prom/tools/checkreve.py "$IP22PROM_PAYLOAD" /w/out/ip22prom-reve/hybrid.bin /src/ip22/prom/functions-reve.txt /src/ip22/prom/src || die "ip24prom: the Rev E rebuild laid over SGI's image does not give it back outside its Rust functions"
    python3 -W ignore /src/tools/promdiff/run.py --machine ip22 "$IP22PROM_PAYLOAD" /w/out/ip22prom-reve/ip24prom-reve.elf
    (cd /src/ip22/prom/tools && python3 -m unittest test_functions_reve test_genrebuild test_mkflash test_revemap test_reveport test_checkreve)
  else
    echo "ip24prom: IP22PROM_PAYLOAD not set, the Rev E rebuild skips"
  fi
  [ -z "${IP24PROM_PAYLOAD:-}" ] || (cd /src/ip22/prom/tools && python3 -m unittest test_lecensus)
  sh /src/ip22/prom/build.sh --order le /w/out/ip24prom-le
  (cd /src/ip22/prom/tools && IP24PROM_LE_ELF=/w/out/ip24prom-le/ip24prom-le.elf python3 -m unittest test_le_smoke)
}

# the O2 PROM rebuild (the first-stage loader, post1 and the firmware): builds, and the differential scenarios run against SGI's segments
# when the user supplies promkit's unpack of the 4.18 image
in_ip32prom() {
  export PYTHONDONTWRITEBYTECODE=1
  for c in sloader post1 firmware; do sh $TC/build.sh $c mips-r5000-none /w/out/ip32prom/$c; done
  if [ -n "${IP32PROM_PAYLOAD:-}" ]; then
    python3 -W ignore -I /src/tools/promdiff/run.py --machine ip32 "$IP32PROM_PAYLOAD" /w/out/ip32prom || return 1
    python3 -W ignore -I /src/tools/promdiff/run.py --machine ip32fw "$IP32PROM_PAYLOAD" /w/out/ip32prom
  else
    echo "ip32prom: IP32PROM_PAYLOAD not set, the differential scenarios skip"
  fi
}

# the PROM pipeline's runtime on every PROM target, its lint, and the lint over everything under recomp/
in_recomp() {
  export PYTHONDONTWRITEBYTECODE=1
  (cd /src/tools/recomp-lint && CARGO_TARGET_DIR=/w/target-recomp-lint cargo test --locked && CARGO_TARGET_DIR=/w/target-recomp-lint cargo clippy --locked --all-targets -- -D warnings && CARGO_TARGET_DIR=/w/target-recomp-lint cargo run --locked -- /src/recomp)
  (cd /src/tools/recomp-crate && CARGO_TARGET_DIR=/w/target-recomp-crate cargo test --locked && CARGO_TARGET_DIR=/w/target-recomp-crate cargo clippy --locked --all-targets -- -D warnings)
  sh /src/recomp/build.sh /w/target-recomp
}

in_devarc() {
  sh /src/devarc/build.sh ip27 /w/out/devarc-ip27
  FEATURES=,origin2000 sh /src/devarc/build.sh ip27 /w/out/devarc-ip27-o2k
  FEATURES=,ramdisk sh /src/devarc/build.sh ip27 /w/out/devarc-ip27-ram
  sh /src/devarc/build.sh ip35 /w/out/devarc-ip35
  sh /src/devarc/build.sh ip30 /w/out/devarc-ip30
  sh /src/devarc/build.sh ip27chain /w/out/devarc-ip27chain
  # the largest layer built for IP27: it must still fit a little-endian flash
  FEATURES=,origin2000,kona-display sh /src/devarc/build.sh ip27chain /w/out/devarc-ip27chain-kona
  python3 -I /src/tools/pack/ip27le.py fits /w/out/devarc-ip27chain-kona/layer-ip27.bin
  sh /src/chainload/ip27/build.sh /w/out/chainload-ip27
  sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain
  FEATURES=,pic sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-pic
  FEATURES=,pic,vpro sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-pic-vpro
  FEATURES=,pic,kona-display sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-pic-kona
  FEATURES=,fuel sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-fuel
  FEATURES=,fuel,vpro sh /src/devarc/build.sh ip35chain /w/out/devarc-ip35chain-fuel-vpro
  FEATURES=,vpro sh /src/devarc/build.sh ip30 /w/out/devarc-ip30-vpro
  FEATURES=,impact sh /src/devarc/build.sh ip30 /w/out/devarc-ip30-impact
  sh /src/devarc/build.sh ip30chain /w/out/devarc-ip30chain
  FEATURES=,vpro sh /src/devarc/build.sh ip30chain /w/out/devarc-ip30chain-vpro
  FEATURES=,impact sh /src/devarc/build.sh ip30chain /w/out/devarc-ip30chain-impact
  sh /src/chainload/ip35/build.sh /w/out/chainload-ip35
  FEATURES=,newport sh /src/devarc/build.sh ip22chain /w/out/devarc-ip22chain
  FEATURES=,newport,indigo2 sh /src/devarc/build.sh ip22chain /w/out/devarc-ip22chain-indigo2
  FEATURES=,newport sh /src/devarc/build.sh ip22rom /w/out/devarc-ip22rom
  FEATURES=,gr2,indigo2 sh /src/devarc/build.sh ip22chain /w/out/devarc-ip22chain-indigo2-gr2
  FEATURES=,impact-gio,indigo2 sh /src/devarc/build.sh ip22chain /w/out/devarc-ip22chain-indigo2-impact
  # the layer reads the saved record the Indy's little-endian PROM writes
  sh /src/ip22/prom/build.sh --order le /w/out/ip24prom-le
  (cd /src/ip22/prom/tools && IP24PROM_LE_ELF=/w/out/ip24prom-le/ip24prom-le.elf IP24PROM_LAYER=/w/out/devarc-ip22chain/layer-ip22.bin python3 -m unittest test_le_smoke.WithTheLayer)
  # the Indy's one-image flash: SGI's code compressed, the little-endian PROM linked for its half and the layer behind both
  env $(python3 -I /src/tools/pack/ip22dual.py le-env) FEATURES=dual-image sh /src/ip22/prom/build.sh --order le /w/out/ip24prom-le-dual
  UNPACK_AT=$(python3 -I /src/tools/pack/ip22dual.py unpack-at) sh /src/ip22/prom/unpack/build.sh /w/out/ip24unpack
  # the boot program OSLoader nt names (SGI's half loads it from the volume header); the Indigo2's links its own flip routine
  sh /src/chainload/ip22/build.sh /w/out/ip24nt
  FEATURES=indigo2 sh /src/chainload/ip22/build.sh /w/out/ip22nt
  if [ -n "${IP24PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/ip22dual.py image "$IP24PROM_PAYLOAD" /w/out/ip24prom-le-dual/ip24prom-le.elf /w/out/devarc-ip22chain/layer-ip22.bin /w/out/ip24unpack/ip24unpack.elf /w/out/ip24-dual.bin
    python3 -I /src/tools/pack/ip22dual.py check /w/out/ip24-dual.bin "$IP24PROM_PAYLOAD" /w/out/ip24prom-le-dual/ip24prom-le.elf /w/out/devarc-ip22chain/layer-ip22.bin /w/out/ip24unpack/ip24unpack.elf
  else
    echo "devarc: IP24PROM_PAYLOAD not set, the Indy's one-image flash skips"
  fi
  # the Indigo2's: the Rev E image's code compressed, the same build linked for its half (ip22dual.py --board indigo2)
  env $(python3 -I /src/tools/pack/ip22dual.py le-env --board indigo2) FEATURES=dual-image sh /src/ip22/prom/build.sh --order le /w/out/ip22prom-le-dual
  if [ -n "${IP22PROM_PAYLOAD:-}" ]; then
    python3 -I /src/tools/pack/ip22dual.py image --board indigo2 "$IP22PROM_PAYLOAD" /w/out/ip22prom-le-dual/ip24prom-le.elf /w/out/devarc-ip22chain/layer-ip22.bin /w/out/ip24unpack/ip24unpack.elf /w/out/ip22-dual.bin
    python3 -I /src/tools/pack/ip22dual.py check --board indigo2 /w/out/ip22-dual.bin "$IP22PROM_PAYLOAD" /w/out/ip22prom-le-dual/ip24prom-le.elf /w/out/devarc-ip22chain/layer-ip22.bin /w/out/ip24unpack/ip24unpack.elf
    (cd /src/ip22/prom/tools && IP22_DUAL_FLASH=/w/out/ip22-dual.bin python3 -m unittest test_le_smoke.OneImageIndigo2)
  else
    echo "devarc: IP22PROM_PAYLOAD not set, the Indigo2's one-image flash skips"
  fi
  (cd /src/tools/pack && IP24UNPACK_ELF=/w/out/ip24unpack/ip24unpack.elf python3 -m unittest test_ip22dual)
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

# hals and drivers take one image (a port, or a driver's directory name, or `smoke`) as an argument, and build every one without it
in_hals() {
  kits_ready
  for pre in /src/*/prebuild.sh; do
    port=$(basename "$(dirname "$pre")")
    [ -z "${1:-}" ] || [ "$1" = "$port" ] || continue
    sh /src/$port/build.sh hal
    python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS /src/$port/hal-debug-strings.txt $([ ! -f /src/$port/hal-extra.def ] || echo /src/$port/hal-extra.def)
  done
  if [ -z "${1:-}" ] || [ "$1" = smoke ]; then sh /src/ip32/build.sh smoke; fi
}

in_drivers() {
  kits_ready
  for b in /src/drivers/*/build.sh /src/tools/bootcheck/envtest/build.sh /src/tools/os-type-nt/build.sh; do
    [ -z "${1:-}" ] || [ "$1" = "$(basename "$(dirname "$b")")" ] || continue
    sh "$b"
  done
  [ -z "${1:-}" ] || [ "$1" = checks ] || return 0
  # the offsets the drivers hard-code, against the DDK headers under clang, and the kernel file-call layouts
  python3 -I /src/tools/toolchain/test_probe_nt_offsets.py
  sh /src/crates/nt-bindings/test.sh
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
# a step is `name`, or `name:image` for the one image of hals or drivers
run_steps() {
  for s in "$@"; do
    echo "== $s"
    start=$SECONDS name=${s%%:*} arg=
    case $s in *:*) arg=${s#*:} ;; esac
    ( set -e; "in_${name//-/_}" $arg )
    rc=$?
    if [ $rc -eq 0 ]; then echo "-- $s ok ($((SECONDS - start))s)"; else echo "-- $s FAILED ($rc, $((SECONDS - start))s)"; failed+=("$s"); fi
  done
  if [ ${#failed[@]} -gt 0 ]; then echo "FAILED: ${failed[*]}"; exit 1; fi
}

if [ -n "${SHOJI_NATIVE:-}" ]; then
  [ -n "$work" ] || { echo "build-all: -w WORK_DIR is required inside the image" >&2; exit 2; }
  mkdir -p "$work"
  # GitHub runs jobs unprivileged with sudo; the forge and the image run as root
  as_root=$(command -v sudo || true)
  [ -e /src ] || $as_root ln -s "$repo" /src
  [ -e /w ] || $as_root ln -s "$(cd "$work" && pwd)" /w
  mkdir -p -m 700 /tmp/xdg
  export PATH=$here/shim:$PATH  # cargo reuses the standard library compiled by earlier builds (tools/toolchain/shim/cargo)
  mkdir -p /w/home /w/prefix
  export WINEPREFIX=/w/prefix HOME=/w/home XDG_RUNTIME_DIR=/tmp/xdg CARGO_HOME=/w/cargo-home
  if [ -n "${SHOJI_CACHE:-}" ]; then
    # a cache that cannot be used leaves the cargo home in the work directory
    if home=$(python3 -I $BC cargo-home 2>/dev/null) && [ -n "$home" ]; then
      export CARGO_HOME=$home
      exec 8>"$home/../users.lock"  # shared while this build runs, so a trim elsewhere leaves the cargo home alone
      flock -s 8
    fi
    for s in "${steps[@]}"; do
      if needs_wine "${s%%:*}"; then python3 -I $BC prefix seed /w/prefix; break; fi
    done
  fi
  (
    for s in "${steps[@]}"; do
      if needs_wine "${s%%:*}"; then . "$here/wine-session.sh"; wine_session; break; fi
    done
    run_steps "${steps[@]}"
  )
  rc=$?
  # after the wineserver has exited, which is when the registry is whole
  [ $rc -ne 0 ] || [ -z "${SHOJI_CACHE:-}" ] || python3 -I $BC prefix publish /w/prefix
  exec 8>&-
  [ -z "${SHOJI_CACHE:-}" ] || python3 -I $BC cargo-trim >&2 || true
  exit $rc
fi

# ---- on the host: build what is asked, then run each step in the container

engine=${CONTAINER_ENGINE:-$here/engine}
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

# The user's PROM images on the test bench, when SHOJI_BENCH names one: a variable that is set, even to nothing, wins over the image of its name.
bench=${SHOJI_BENCH:-}
default_payload() { [ -n "${!1+x}" ] || [ ! -e "$2" ] || { export "$1=$2"; echo "$1 defaults to $2"; }; }
default_payloads() {
  [ -n "$bench" ] || { echo "SHOJI_BENCH is unset, so no PROM payload is defaulted and those scenarios skip"; return 0; }
  default_payload IP27PROM_PAYLOAD "$bench/ip27/ip27prom.payload.bin"
  default_payload IO6PROM_PAYLOAD "$bench/ip27/io6prom.elf"
  default_payload IP30PROM_PAYLOAD "$bench/ip30/ip30prom.payload.bin"
  default_payload IP35PROM_PAYLOAD "$bench/ip35/ip35prom.payload.bin"
  default_payload IP24PROM_PAYLOAD "$bench/ip24/ip24prom-5.3revB10.bin"
  default_payload IP22PROM_PAYLOAD "$bench/ip22/ip22prom-5.3revE.bin"
  default_payload IP32PROM_PAYLOAD "$bench/ip32/prom-unpack"
}

# Without -w, use SHOJI_SCRATCH's tmp directory when there is one, not a small shared /tmp tmpfs that unflagged builds filled.
if [ -z "$work" ]; then
  root=${SHOJI_SCRATCH:-}
  if [ -n "$root" ] && [ -d "$root/tmp" ]; then work=$(mktemp -d "$root/tmp/shoji-build.XXXXXX")
  else work=$(mktemp -d -t shoji-build.XXXXXX); fi
fi
mkdir -p "$work"
work=$(cd "$work" && pwd)
echo "work directory $work"
default_payloads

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

# The jobs: every step, and with the cache on every image of hals and drivers, each in a container and work directory of its own so that
# they can run together. Without the cache they share WORK_DIR, one after the other.
cache=$(python3 -I "$here/../buildcache/buildcache" path 2>/dev/null) || cache=
private=0
[ -z "$cache" ] || private=1
if [ -z "$jobs_max" ]; then
  jobs_max=$(( $(nproc) / 4 ))
  [ "$jobs_max" -le 8 ] || jobs_max=8
fi
[ "$jobs_max" -ge 1 ] 2>/dev/null || die "-j wants a number of jobs, not '$jobs_max'"
[ $private = 1 ] || jobs_max=1
joblist=()
for s in "${todo[@]}"; do
  case $s:$private in
  hals:1) for pre in "$repo"/*/prebuild.sh; do joblist+=("hals:$(basename "$(dirname "$pre")")"); done; joblist+=(hals:smoke) ;;
  drivers:1) for b in "$repo"/drivers/*/build.sh "$repo"/tools/bootcheck/envtest/build.sh "$repo"/tools/os-type-nt/build.sh; do joblist+=("drivers:$(basename "$(dirname "$b")")"); done; joblist+=(drivers:checks) ;;
  *) joblist+=("$s") ;;
  esac
done

# the IA-64 image once, before jobs that run together would each build it
for s in "${todo[@]}"; do
  case $s in ia64-*) "$engine" image exists "$ia64_image" || build_ia64 || true; break ;; esac
done

# the container image a job runs in; nothing when there is none to run it in
image_for() {
  local base=${1%%:*}
  if [ "${base#ia64-}" != "$base" ]; then
    "$engine" image exists "$ia64_image" || { echo "-- $1 FAILED: no ia64 image"; return 1; }
    img=$ia64_image
  elif ! needs_kits "$base"; then img=$toolchain
  elif [ -n "${NT_KITS:-}" ]; then img=$toolchain
  else
    "$engine" image exists "$kits_image" || { echo "-- $1 FAILED: no kits (set NT_KITS or build the kits image)"; return 1; }
    img=$kits_image
  fi
}

payload_mounts() {
  mounts=${CTR_MOUNTS:-}
  [ -z "${IP27PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP27PROM_PAYLOAD:/ip27prom.bin:ro -e IP27PROM_PAYLOAD=/ip27prom.bin"
  [ -z "${IP27PROM_MUTATION:-}" ] || mounts="$mounts -e IP27PROM_MUTATION=$IP27PROM_MUTATION"
  [ -z "${IO6PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IO6PROM_PAYLOAD:/io6prom.elf:ro -e IO6PROM_PAYLOAD=/io6prom.elf"
  [ -z "${IP30PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP30PROM_PAYLOAD:/ip30prom.bin:ro -e IP30PROM_PAYLOAD=/ip30prom.bin"
  [ -z "${IP35PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP35PROM_PAYLOAD:/ip35prom.bin:ro -e IP35PROM_PAYLOAD=/ip35prom.bin"
  [ -z "${IP24PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP24PROM_PAYLOAD:/ip24prom.bin:ro -e IP24PROM_PAYLOAD=/ip24prom.bin"
  [ -z "${IP22PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP22PROM_PAYLOAD:/ip22prom.bin:ro -e IP22PROM_PAYLOAD=/ip22prom.bin"
  [ -z "${IP32PROM_PAYLOAD:-}" ] || mounts="$mounts -v $IP32PROM_PAYLOAD:/ip32prom:ro -e IP32PROM_PAYLOAD=/ip32prom"
}

logs=$work/logs
mkdir -p "$logs"
rm -f "$logs"/*.done "$logs"/*.start  # a job is over only when this run says so
job_name() { echo "${1//[:\/]/_}"; }

# usage: run_job JOB STREAM   Runs JOB in its container: its log is $logs/NAME.log, and $logs/NAME.done holds the exit code and the end time
# when it is over. With STREAM the output also goes to the terminal as it comes. A job that passed keeps only its out/ (see below).
run_job() {
  local job=$1 stream=$2 name img mounts jobdir=$work rc
  name=$(job_name "$job")
  date +%s > "$logs/$name.start"
  if [ $private = 1 ]; then jobdir=$work/jobs/$name; rm -rf "$jobdir"; mkdir -p "$jobdir"; fi
  # CTR_WINE_SESSION=0: the build-all inside starts the wineserver itself, once the prefix is seeded
  if image_for "$job" > "$logs/$name.log"; then
    payload_mounts
    if [ -n "$stream" ]; then
      CTR_WINE_SESSION=0 CTR_MOUNTS=$mounts TOOLCHAIN_IMAGE=$img "$here/ctr" "$jobdir" bash /src/tools/toolchain/build-all.sh -w /w "$job" 2>&1 | tee -a "$logs/$name.log"
      rc=${PIPESTATUS[0]}
    else
      CTR_WINE_SESSION=0 CTR_MOUNTS=$mounts TOOLCHAIN_IMAGE=$img "$here/ctr" "$jobdir" bash /src/tools/toolchain/build-all.sh -w /w "$job" >> "$logs/$name.log" 2>&1
      rc=$?
    fi
  else
    rc=1
    [ -z "$stream" ] || cat "$logs/$name.log"
  fi
  # A job that passed keeps only its out/ until the merge: its Wine prefix clone alone is over 600 MB, so keeping every job's directory held about 35 GB.
  if [ $private = 1 ] && [ "$rc" = 0 ]; then find "$jobdir" -mindepth 1 -maxdepth 1 ! -name out -exec rm -rf {} +; fi
  echo "$rc $(date +%s)" > "$logs/$name.done"
}

# a job's log, once it is over
report_job() {
  local name rc end began; name=$(job_name "$1")
  read -r rc end < "$logs/$name.done"
  read -r began < "$logs/$name.start"
  results[$1]="$rc $((end - began))"
  if [ "$jobs_max" -gt 1 ]; then cat "$logs/$name.log"; fi
  echo "++ $1 $([ "$rc" = 0 ] && echo ok || echo FAILED) in $((end - began))s"
  [ "$rc" = 0 ] || failed+=("$1")
}

# Moves the finished jobs out of `running` and reports them. A job that died without saying so (killed) is failed.
reap_jobs() {
  local r still=()
  for r in "${running[@]}"; do
    if [ ! -e "$logs/$(job_name "$r").done" ] && ! kill -0 "${pids[$r]}" 2>/dev/null; then echo "137 $(date +%s)" > "$logs/$(job_name "$r").done"; fi
    if [ -e "$logs/$(job_name "$r").done" ]; then report_job "$r"; else still+=("$r"); fi
  done
  running=("${still[@]}")
}

# what is not worth waiting for last: the longest steps start first
HEAVY="ip35prom ip35baseio ip27prom devarc firmware host-tests tooling"
ordered=()
for h in $HEAVY; do for j in "${joblist[@]}"; do [ "$j" != "$h" ] || ordered+=("$j"); done; done
for j in "${joblist[@]}"; do case " $HEAVY " in *" $j "*) ;; *) ordered+=("$j") ;; esac; done

declare -A results
declare -A pids
# stop only the jobs this run started: each one's container client, then the subshell around it
trap 'for p in "${pids[@]}"; do pkill -TERM -P "$p"; kill "$p"; done 2>/dev/null; wait; exit 130' INT TERM
began_all=$SECONDS
echo "jobs: ${#joblist[@]}, at most $jobs_max at a time, logs in $logs"
if [ "$jobs_max" -eq 1 ]; then
  for j in "${ordered[@]}"; do run_job "$j" stream; report_job "$j"; done
else
  running=()
  for j in "${ordered[@]}"; do
    while [ ${#running[@]} -ge "$jobs_max" ]; do
      wait -n || true
      reap_jobs
    done
    echo "++ $j started"
    run_job "$j" "" &
    pids[$j]=$!
    running+=("$j")
  done
  while [ ${#running[@]} -gt 0 ]; do
    wait -n || true
    reap_jobs
  done
fi

# each job's out/ goes into WORK_DIR/out in the order given, so a later image's file of the same name wins as it did when they ran in turn
if [ $private = 1 ]; then
  merge_out() {
    local src=$1 dst=$2 e b
    mkdir -p "$dst"
    for e in "$src"/* "$src"/.[!.]*; do
      [ -e "$e" ] || [ -L "$e" ] || continue
      b=${e##*/}
      if [ -d "$e" ] && [ ! -L "$e" ] && [ -d "$dst/$b" ] && [ ! -L "$dst/$b" ]; then merge_out "$e" "$dst/$b"
      else rm -rf "$dst/$b"; mv "$e" "$dst/$b"; fi
    done
  }
  for j in "${joblist[@]}"; do
    name=$(job_name "$j")
    [ ! -d "$work/jobs/$name/out" ] || merge_out "$work/jobs/$name/out" "$work/out"
    [ "${results[$j]%% *}" != 0 ] || rm -rf "$work/jobs/$name"  # a failed job's directory stays for its log's paths
  done
  rmdir "$work/jobs" 2>/dev/null || true
fi

echo "== summary"
for j in "${joblist[@]}"; do
  read -r rc secs <<< "${results[$j]:-1 0}"
  printf '  %-28s %-7s %5ss\n' "$j" "$([ "$rc" = 0 ] && echo ok || echo FAILED)" "$secs"
done
echo "  wall time $((SECONDS - began_all))s, load $(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null)"
[ ${#failed[@]} -eq 0 ] || { echo "FAILED: ${failed[*]}"; exit 1; }
echo "all steps ok"
