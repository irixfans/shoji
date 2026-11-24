# shoji

Windows NT 4.0 for MIPS on Silicon Graphics machines: the firmware, HALs and
drivers NT needs to boot on hardware it never shipped for.

SGI machines boot big-endian through SGI's ARCS PROM. NT for MIPS needs a
little-endian CPU, Microsoft's ARC firmware interface, and a HAL for the
machine. shoji provides those pieces. The firmware is a clean-room
little-endian rebuild of SGI's PROM behaviour that presents the ARC interface
NT's loaders use.

Work starts on emulated machines: QEMU's SGI models and the iris emulator.

The plan, designs, research and engineering notebook are in [docs/](docs/README.md).

## Layout

Each machine port lives in its own directory as its code lands:

| Port | Machine |
|---|---|
| `windo2` | O2 (IP32); [the PROM rebuild](windo2/prom/README.md) is under way |
| `windy` | Indy and Indigo2 (IP24, IP22) |
| `windigo` | Indigo (IP20) |

| Path | Holds |
|---|---|
| `crates/nt-bindings` | NT 4.0 DDK bindings generated at build time from the kit headers ([README](crates/nt-bindings/README.md)) |
| `crates/ip22hw` | Indy and Indigo2 register access and host-testable device logic (caches, HPC3 SCSI and Ethernet DMA, WD33C93A, Seeq 8003, Newport REX3, VC2, XMAP9 and colour map), and the recorder the chip tests below run over |
| `crates/mc`, `crates/ioc2`, `crates/ds1386` | the Indy and Indigo2's memory controller, IOC2 with INT3, and real-time clock |
| `crates/mmio`, `hub`, `bridge`, `xbow`, `ioc3`, `m48t35` | register access (`Io`, and the Origin's `Backend` with a recording backend for host tests), then each chip's map and byte-order rule; the IOC3 includes its UART and the M48T35 its clock |
| `crates/mace` | the O2's MACE PS/2 ports (the rest of MACE is still in `o2hw`) |
| `crates/ps2`, `crates/nt-mem` | the PS/2 scan-code table and the memory routines NT driver images need; drivers link them as archive members |
| `crates/gbe` | the O2 display's firmware data and the shadow-to-tile refresher, host-tested |
| `crates/ntarc`, `ntarc` | the NT ARC stage: its logic (the loaders' ARC calls, MBR, FAT and ISO 9660, the configuration tree, the environment stores), host-tested, and a front-end per machine that starts from a disk it reads itself ([README](ntarc/README.md)); `devarc` stays the bootstrap |
| `crates/hal-common` | what every HAL shares: export list, IRQL tables, clock arithmetic |
| `windy/hal` | the Indy and Indigo2 HAL, `halwindy.dll` ([README](windy/README.md)) |
| `drivers` | the NT drivers, one directory per `.sys`, named for the chip: `wd33c93` (the Indy's ScsiPort miniport), `seeq8003` (NDIS), `newport` and `gbe` (VideoPort), `ioc3kbd` and `macekbd` (keyboard and mouse port drivers over the shared core `ps2port`), and later `ioc3ser` and `ioc3net` ([README](drivers/README.md)) |

## Build and check

`tools/build` runs every suite and builds and checks every image in the
toolchain container, and exits non-zero if anything fails:

```sh
tools/build check                      # host tests, firmware and devarc builds and checks
NT_KITS=/path/to/mirror tools/build images   # HAL, driver and spike images, with their image checks
tools/build all                        # both; `tools/build --help` lists the single steps
```

The kits are not in this repository. `images` unpacks them from the `NT_KITS`
mirror, or runs in a private kits image (`NT_KITS=... tools/build kits-image`)
that has them baked in. forge runs `check` on every push
(`.forge/workflows/checks.yml`); the kit steps wait for that image in a
private registry (`.forge/workflows/kits.yml`).

`tools/pack` puts PROM segments back into a flash image and `tools/compare` captures and compares what a
PROM does to QEMU's O2. `tools/toolchain` builds MIPS PE images on x86. No x86-hosted Microsoft MIPS
compiler exists, so a compiler writes a mipsel object, and the NT 3.5 SDK's
`LINK32.EXE` links it under Wine. rustc (LLVM 23) writes Microsoft MIPS COFF
itself; clang 19 writes ELF, which `elf2coff.py` rewrites as COFF. The kits are
not in this repository. `extract.sh` lists the kit paths it expects under the
`NT_KITS` mirror. `tools/build spike` makes a C driver (`cdrv.sys`) and a
`no_std` Rust driver (`rustdrv.sys`, in `tools/toolchain/rust-driver`). Both load and run on NT 4.0 for MIPS under
QEMU's `magnum` machine.

## Licence

BSD 3-Clause. See [LICENSE](LICENSE).
