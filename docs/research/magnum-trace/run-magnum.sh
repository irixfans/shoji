#!/bin/sh
# Start a magnum guest detached in the project build container.
# usage: run-magnum.sh NAME DISK.qcow2 [extra qemu args...]
# env: RUN_TOOL_TREE (worktree), SRC (qemu worktree), WORK (scratch dir),
#      PROM (default stock NTPROM.RAW), CDROM (iso path, optional)
set -eu
name=$1; disk=$2; shift 2
: "${RUN_TOOL_TREE:?}" "${SRC:?}" "${WORK:?}"
prom=${PROM:-$WORK/NTPROM.RAW}
cd "$RUN_TOOL_TREE"
img=${IMG:-$(<run-tool> build qemu --src "$SRC" --image-only)}
cd_args=
[ -n "${CDROM:-}" ] && cd_args="-cdrom /cd.iso"
rm -f "$WORK/$name.qmp" "$WORK/$name.gdb"
exec tools/container-engine run -d --rm --name "$name" --memory 8g \
  -v "$SRC":/src:ro -v "$WORK":/work:rw ${CDROM:+-v "$CDROM":/cd.iso:ro} \
  "$img" sh -c "exec /src/build-el/qemu-system-mips64el -M magnum -m 128 \
    -bios /work/$(basename "$prom") -rtc base=1995-07-08T11:12:13,clock=vm \
    -global ds1225y.filename=/work/$name.nvram \
    -hda /work/$disk $cd_args \
    -nic user,model=dp83932 -display none \
    -qmp unix:/work/$name.qmp,server,nowait \
    -gdb unix:/work/$name.gdb,server,nowait $*"
