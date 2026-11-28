# devarc

The bring-up and diagnostics tool: a development-only ARC loader that is kept, not retired
([D-0031](../docs/decisions/D-0031-two-firmwares-alpha-style.md), amended 2026-11-27). It let the windo2 (O2) and OrigiNT (Origin
200/2000) HALs and drivers come up before any PROM work, and it is still the loader of several desktop checks and the QEMU launcher of all of them.
It is not product firmware and is never shipped as a route; the product firmware is the rebuilt SGI PROM built little-endian with the ARC library.
The stage that reads its disk itself is [`ntarc`](../ntarc/README.md), planned to fold into this tool
([authentic-firmware section 4](../docs/designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool)).

It presents the 32-bit little-endian ARC interface NT 4.0 for MIPS's osloader
uses, boots from a RAM disk and starts `\os\winnt40\osloader.exe` from it.
The contract is `docs/research/windows-nt-mips/arcs-vs-nt-arc.md` in Launcher.

One crate: the ARC core in `src/arc`, plus a thin board layer each for the O2
(`src/board/o2.rs`, MACE UART), the Origin 200 (`src/board/ip27.rs`, IOC3
UART behind the Bridge) and the Indy (`src/board/ip22.rs`, Z85C30 channel B). RAM disk and environment live in RAM; nothing
persists, no cache is initialised, and device access is emulator-only.

## Build and run

```sh
CONTAINER_ENGINE=podman ./build.sh o2 OUT       # or ip27; FEATURES=,selftest adds a self-test
./mkdisk.sh OUT NTWKS40A.iso [INSTALLED.raw]    # the RAM disk; Microsoft files stay out of git
./run-qemu.py o2 qemu-system-mips64 OUT/flash-o2.bin OUT/ramdisk.img OUT/o2.log 20
```

`build.sh` builds in the toolchain container, writes `flash-BOARD.bin` and scans
it for instructions an R5000 lacks. `mkdisk.sh` takes osloader, the kernel and a
stock HAL from the NT 4.0 CD; the SYSTEM hive, boot drivers and NLS tables come
from a raw image of an installed NT 4.0 MIPS disk, without which osloader stops
at the missing hive.

QEMU needs the O2 little-endian spike branch for `o2`. The IP27 boards run on
`sgi-origami`: `run-qemu.py` starts the machine stopped and sets `x-cpu-byte-order little`
(QEMU's `ip27.rst`, "Changing the processors' byte order"), so the flash image runs little-endian
from the reset vector; `x-restart-entry` stays 0. With `DEVARC_SMP=2` a second processor reads PI_CPU_NUM in
the reset stub, parks on its ARC restart block and starts when the HAL sets ProcessorStart there: it takes `a0` and
the entry address from the first two words of the block's save area.
The RAM disk goes at physical 0x4000000 through QEMU's `-device loader`.

## Indy

SGI's PROM stays in the chain, so the Indy layer is not a flash image. Build it
with `./build.sh ip22 OUT`: `layer-ip22.bin` (MIPS III, little-endian, linked at
physical 0x20000), `stub.elf` (the big-endian program the PROM loads) and
`prom-patch.txt` (the reset-path jump and the hook, as image offset and word,
headed by the blake3 of the IP24 5.3 Rev B10 PROM it is for; no PROM bytes).
`../chainload/ip22/test_hook.py` runs the hook under Unicorn (`tools/build check` runs it). Build the RAM disk with `mkdisk.sh` as above, then put `stub`,
`layer` and `ramdisk` into one volume-header disk with iris's `mkvh`.

`run-iris.py` starts iris, types `boot -f dksc(0,1,8)stub` at the PROM's
Command Monitor and saves the console. The stub reads `layer` and `ramdisk`
through the PROM, byte-swaps them into a bank the PROM mapped above 0x10000000,
writes MEMCFG so that bank sits at physical 0 and calls the PROM's flip routine.
The restart finds the hook at the patched reset path, which enters the layer if
the hand-off block is in RAM and otherwise runs the PROM's own flip. Four banks (128, 128, 128, 64 MiB) are assumed, and the flip
routine's address is the IP24 5.3 PROM's; a one-bank machine is not handled.

It needs iris branch `spike/indy-prom-hook` (little-endian CPU mode, the lane
mirror, and the `prom_patch` option, which refuses a PROM whose hash is not the
patch's). [The hand-off note](../docs/designs/indy-firmware-handoff.md) says what
a product ARC stage must provide in place of this layer.
