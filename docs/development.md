# Developing shoji

The layout of the repository and how to build and check it. [The top-level README](../README.md) says what shoji is and what the preview release holds.

SGI machines boot big-endian through SGI's ARCS PROM. NT for MIPS needs a
little-endian CPU, Microsoft's ARC firmware interface, and a HAL for the
machine. shoji provides those pieces. The firmware is a clean-room
little-endian rebuild of SGI's PROM behaviour that presents the ARC interface
NT's loaders use.

Work starts on emulated machines: QEMU's SGI models and the iris emulator.

The plan, designs, research and engineering notebook are in [docs/README.md](README.md). [NOW.md](NOW.md) is the
current state and what to do next. To build and boot a machine that reaches the NT desktop, see [running.md](running.md).

## Layout

Each machine port lives in its own directory:

| Port | Machine |
|---|---|
| `ip32` | O2 (IP32), the windo2 port; [the PROM rebuild](../ip32/prom/README.md) is under way |
| `ip22` | Indy and Indigo2 (IP24, IP22), the windy port |
| `ip27` | Origin 200 and 2000 (IP27 software platform), the origint port |
| `ip35` | Origin 300 (IP35 software platform) |
| `ip30` | Octane and Octane2 (IP30 software platform) |
| `windigo` | Indigo (IP20); planned, not present |
| `visws` | Visual Workstation 320 and 540 (x86; NT 4.0, Windows 2000, then XP and XP x64); the [OS loader](../visws/loader/README.md) and the HAL build's export tables so far |

| Path | Holds |
|---|---|
| `crates/nt-bindings` | NT 4.0 DDK bindings generated at build time from the kit headers ([README](../crates/nt-bindings/README.md)) |
| `crates/ip22hw` | the Indy and Indigo2 platform: the `Hw` trait with its hardware and recording backends, the memory map, timer calibration and the adapters onto the chip crates, and the recorder the chips' tests run over |
| `crates/mips-cpu` | coprocessor 0, CACHE, the wired TLB loops and the R4000-class part decoding the HALs share |
| `crates/mc`, `crates/ioc2`, `crates/ds1386`, `crates/eeprom` | the Indy and Indigo2's memory controller, IOC2 with INT3, real-time clock and CPU-config EEPROM |
| `crates/hpc3`, `crates/wd33c93`, `crates/seeq8003`, `crates/newport` | the HPC3 (register layer, SCSI channels, DMA chains, Ethernet channels), the WD33C93A with its controller state machine, the Seeq 8003 with the NIC logic, and Newport (REX3, VC2, XMAP9, colour map) |
| `crates/mmio`, `hub`, `bridge`, `xbow`, `ioc3`, `m48t35` | register access (`Io`, and the Origin's `Backend` with a recording backend for host tests), then each chip's map and byte-order rule; the IOC3 includes its UART and the M48T35 its clock |
| `crates/crime`, `crates/mace` | the O2's CRIME, the CRIME and MACE byte-order rule, the O2's display driver head and the shadow-to-tile refresher, and MACE (PCI bridge, ISA interrupt block, byte-wide devices, PS/2 ports) |
| `crates/usb`, `crates/usbhid`, `crates/ohci` | the USB stack: core (descriptors, requests, bus walk, hubs), HID boot keyboard and mouse, and the OpenHCI host controller; host-tested over simulated devices ([design](designs/nt4-usb.md)) |
| `crates/ps2`, `crates/nt-mem` | the PS/2 scan-code table and the memory routines NT driver images need; drivers link them as archive members |
| `crates/gbe` | the O2 display's firmware data, boot text head and mode set, host-tested |
| `crates/arcfw` | the shared ARC library, crate `arcfw`: the loaders' ARC calls, MBR, FAT and ISO 9660, the configuration tree, the environment stores, host-tested, linked into each little-endian rebuilt PROM and into `devarc` ([README](../crates/arcfw/README.md)) |
| `crates/hal-common` | what every HAL shares: export list, IRQL tables, clock arithmetic |
| `crates/hal-display` | the HAL's blue boot text screen ([design](designs/hal-boot-display.md)): the console, the per-head `Head` trait, the generic linear frame buffer head, the loader block's display node and font; `newport`, `rad4` and `gbe` carry their heads |
| `ip22/hal` | the Indy and Indigo2 HAL, `halwindy.dll` ([README](../ip22/README.md)) |
| `drivers` | the NT drivers, one directory per `.sys`, named for the chip: `wd33c93` (the Indy's ScsiPort miniport), `seeq8003` (NDIS), `newport` and `gbe` (VideoPort), `ioc3kbd`, `ioc4kbd`, `macekbd` and `usbohci` (keyboard and mouse port drivers over the shared core `ps2port`), and later `ioc3ser`, `ioc3net`, `macenet`, `maceaud`, `hal2` and `rad1` (wave out) ([README](../drivers/README.md)) |
| `devarc` | the bring-up and diagnostics firmware: the library's front-ends for each machine that has no rebuilt PROM, with a RAM-disk mode, kept, never a route ([README](../devarc/README.md)) |
| `tools` | the build, check and boot scripts: `tools/build`, `tools/bootcheck`, `tools/ntsetup` and the rest |
| `docs` | the plan, designs, research, decisions and notebooks ([index](README.md)) |

## Build and check

`tools/build` runs every suite and builds and checks every image in the
toolchain container, and exits non-zero if anything fails:

```sh
tools/build check                      # host tests, firmware and devarc builds and checks, the Visual Workstation loader build and HAL checks when the x86 kits are there
NT_KITS=/path/to/mirror tools/build images   # HAL, driver and spike images, with their image checks
tools/build all                        # both; `tools/build --help` lists the single steps
```

[`tools/land/land`](../tools/land/README.md) rebases, gates and pushes a finished branch.

A landing runs `tools/build -w DIR $(tools/landing-steps/landing-steps
origin/main)`: the steps of `check`, with each PROM step (`ip27prom`,
`io6prom`, `ip30prom`, `ip35prom`, `ip24prom`) left out unless the change
since the merge base, the working tree included, touches a file that PROM's
build or differential reads, plus `images` when it touches a crate, a driver
or a port's HAL. Every step runs when the diff cannot be computed or the build
scripts changed. A PROM step that runs also runs its differential scenarios against
SGI's image: each `*PROM_PAYLOAD` variable that is not set defaults to the image in
the test bench, the directory `SHOJI_BENCH` names (every `bench/<machine>/*.env`
sets it; [the harness README](../tools/promdiff/README.md#payloads) lists the files; [the bench README](../tools/bench/README.md) documents every variable, and `tools/bench/check` verifies an env).
With `SHOJI_BENCH` unset nothing is defaulted and those scenarios skip. A variable that
is set wins; set to nothing it skips that PROM's scenarios.

The kits are not in this repository. `images` unpacks them from the `NT_KITS`
mirror, or runs in a private kits image (`NT_KITS=... tools/build kits-image`)
that has them baked in. The x86 kits (WDK 7.1, the Server 2003 SP1 DDK and the XP, Windows 2000 and XP x64 media) are
used only by `tools/build hals-x86` ([visws](../visws/README.md)). The CI workflow runs `check` on every push;
the kit steps wait for that image in a private registry.

Builds share a cache for what does not depend on the task: the cargo home, unpacked kits, a Wine prefix
and the cargo targets of the HAL, driver and host-test builds, which `/w/target*` links to (one per toolchain, lock
file, profile and triple; a build holds its target's lock, and a new one removes all but the 160 most recently used), and the
compiled standard library and build-script crates, which `tools/toolchain/shim/cargo` copies into each new target of a `-Zbuild-std` build. Set `SHOJI_CACHE=DIR` (on the same
filesystem as the work directories), or let it default to `$SHOJI_SCRATCH/cache/shoji` when `SHOJI_SCRATCH` names a directory with a
`cache` pool; `SHOJI_CACHE=off` turns it off. Entries unused for 7 days go, then the oldest beyond 20 GiB
([`tools/buildcache`](../tools/buildcache/buildcache)).

With the cache on, `tools/build` runs each step, and each HAL and driver image of `hals` and `drivers`, as a job in a container and work
directory of its own, `-j N` at a time (`SHOJI_JOBS`; by default a quarter of the CPUs, at most 8). Each job's log is `DIR/logs/JOB.log`,
and the summary at the end gives every job's wall time. The differential scenarios of the PROM steps run on `IP27PROM_JOBS` worker
processes (by default one per CPU, at most 16).

`tools/pack` puts PROM segments back into a flash image and `tools/compare` captures and compares what a
PROM does to QEMU's O2. `tools/toolchain` builds MIPS PE images on x86. No x86-hosted Microsoft MIPS
compiler exists, so a compiler writes a mipsel object, and the NT 3.5 SDK's
`LINK32.EXE` links it under Wine. rustc (LLVM 23) writes Microsoft MIPS COFF
itself; clang 19 writes ELF, which `elf2coff.py` rewrites as COFF. The kits are
not in this repository. `extract.sh` lists the kit paths it expects under the
`NT_KITS` mirror. `tools/build spike` makes a C driver (`cdrv.sys`) and a
`no_std` Rust driver (`rustdrv.sys`, in `tools/toolchain/rust-driver`). Both load and run on NT 4.0 for MIPS under
QEMU's `magnum` machine.

## What proves a change

shoji is done for a machine when NT installs and reaches the desktop from shoji's own PROM, HAL and drivers on
emulated SGI hardware, and other people can install it from a published release. Only work that moves a machine
toward that is gated:

- CI runs `tools/build check` on every push.
- A change to a PROM, HAL or driver lands after one guest boot on each machine it affects, and an independent review.
  Docs, tooling and status changes need neither.
- A release is one install and one boot to the desktop per machine, from the published build. Status pages and run
  records are regenerated then, not on every branch.

Each machine boots with the display, disk and network boards SGI sold for it. A generic PC card such as `cirrus-vga`
is for bring-up, or for a machine with no SGI board route; QEMU's emulator-only `-device VGA` is not used.

## Licence

BSD 3-Clause. See [LICENSE](../LICENSE).
