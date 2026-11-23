# Integration branch

One branch holding every current NT-on-SGI branch, in dependency order, with
each commit as its author wrote it. Committer dates equal author dates.

## Sources

| Order | Branch | Head | What it adds |
|---|---|---|---|
| 1 | `main` | 62d1b20 | base |
| 2 | `windo2-hal-m1` | 5b0173b | toolchain Rust image, windo2 HAL |
| 3 | `originit-hal-m1` | 62e4077 | shared HAL crates, originit HAL (on 2) |
| 4 | `windy-hal-m1` | 3bc7f67 | windy HAL, ip22hw, SCSI miniport (on 3) |
| 5 | `windy-net` | 961bd24 | NDIS subset, Seeq 8003, `seeqhpc3.sys`: its 5 commits above `windy-scsi` |
| 6 | `windy-video` | 06051bf | VideoPort subset, Newport, `newport.sys`: its 4 commits above `windy-net` |
| 7 | `devarc` | 3be4018 | development ARC loader, O2 and Origin 200 |
| 8 | `devarc-indy` | af4b9d3 | Indy board layer and PROM stub: its 2 commits above `devarc`'s first five |
| 9 | `m1-sloader` | caa3881 | PROM tools and the first-stage loader in Rust |
| 10 | `windo2-hal-m3` | 59d9e1e | windo2 HAL: clock and device interrupts, PCI configuration through MACE, bus-master DMA, NT's SCSI driver on the o2 model |
| 11 | `devarc-o2-pci` | 1e189d6 | names the o2 bus node PCI so scsiport scans it |
| 12 | `promtrace-iris` | da962a5 | `tools/compare` reads iris bus traces |
| 13 | `windy-hal-m2` | 74a1bfb | windy HAL: cache geometry from the CPU, page colouring, EEPROM board-cache fallback, an Indy boot script; the ip22 secondary cache in `devarc` |
| 14 | `devarc-ip27-pci` | 2a4b7cb | ip27 PCI bus for NT, occupied slots for the HAL, QEMU's little-endian Bridge |
| 15 | `originit-hal-m3` | 84a6bc9 | originit HAL: interrupts, clock, error vectors, PCI configuration, bus-master DMA; disk and guest run scripts |

`windy-scsi` (2fae13b) is not applied: `windy-hal-m1` carries its commits under
new hashes. `m2-post1` (e7eff63) is not applied yet because it conflicts with
`promtrace-iris` in `tools/compare/promtrace.py`.

## What differs from the sources

- Committer dates of the `originit-hal-m1` and `windy-hal-m1` commits were reset
  to the author date, so their hashes differ from those branches.
- Conflicts were resolved by keeping both sides in the nt-bindings features and
  README, the `ip22hw` module list and description, the root and windy READMEs,
  `.gitignore`, `devarc/src/board/ip27.rs` (the model's Count rate from `devarc`
  with the board hooks from `devarc-indy`) and the windo2 and windy workspace
  files and lock files.
- The windy miniports build from the `windy/` workspace, so `net` and `video`
  moved there (members, lock file, `build.sh` working directory).
- windo2 is one workspace for the HAL and the firmware. The firmware needs
  size-optimised LTO and the HAL needs `opt-level = 2`, so the firmware settings
  moved to a `firmware` profile that `windo2/toolchain/build.sh` selects.
  The loader and hello images are byte-identical to `m1-sloader`'s.
- `windo2/toolchain/build.sh` and `test.sh` mount the repository root, because
  the HAL crates depend on `crates/hal-common` (last commit before this file).

## Verification

All in the project containers, kits copied from the `ddk40x`, `vc40x`,
`win32sdk35`, `ddk40b2` and `msvcnt` unpacks. Host test suites:

| Suite | Result |
|---|---|
| windo2 (`windo2/test.sh`) | 94 passed (hal 82, o2hw 4, ps2 8) |
| originit (`originit/test.sh`) | 98 passed (hal 96, ip27hw 2); ip27hw also passes 2 with `--features spike-model` |
| windy hal (`windy/test.sh`) | 66 passed |
| ip22hw (`test-host.sh .`) | 118 passed |
| hal-common | 7 passed |
| nt-bindings, all five subsets | not rerun at this tip; no tests (the windy image builds use three subsets) |
| windy scsi, net, video | no host tests; covered by ip22hw and the image builds |
| windo2/prom sloader (`windo2/toolchain/test.sh sloader`) | 11 passed |
| sloader assembly against recorded runs (`test_asm`, with unicorn) | not rerun: the toolchain image has no unicorn |
| tools/pack `test_pack` | 11 ran, 3 skipped (need a PROM image); run at 5fb94da |
| tools/compare `test_promtrace` | 18 passed; run at 5fb94da |

Images, each built from this tip:

| Image | Check | Result |
|---|---|---|
| windo2 `hal.dll` | `check-hal.py` | all checks ok |
| originit `hal.dll` | `check-hal.py` | all checks ok |
| windy `hal.dll` (installed as `halwindy.dll`) | `check-hal.py` | all checks ok |
| `smoke.sys` (windo2) | built | ok |
| `wdhpc3.sys` | `windy/scsi/check-image.py` | image shape ok |
| `seeqhpc3.sys` | `windy/net/check-image.py` | image shape ok |
| `newport.sys` | `windy/video/check-image.py` | image shape ok |
| devarc o2, ip27, ip22, o2 and ip22 with selftest | `build.sh` with its ISA scan | built, scan ok |
| sloader, big-endian | `check_build.py` (size, contract, ISA, raw addresses, denylist) | not rerun: the toolchain image lacks GNU MIPS binutils; sloader inputs unchanged since ea73eca |
| sloader and hello, both byte orders | built (at 5fb94da; inputs unchanged since) | ok |

Comparisons against the source branches were made at ea73eca and not rerun since.
Code sections of the three HAL images
and of `wdhpc3.sys`, `seeqhpc3.sys` and `newport.sys` equal those built from
`originit-hal-m1` (windo2, originit), `windy-hal-m1` (windy HAL, SCSI),
`windy-net` and `windy-video`. The windo2 HAL differs from `windo2-hal-m1`'s
because `originit-hal-m1` moved its shared code into `hal-common`. PE headers
carry a timestamp, so whole-file hashes change between builds.

Not run: anything that needs the PROM image or the NT install media
(`tools/pack` image checks, `mkdisk.sh`, `run-qemu.py`, `run-iris.py`), guest
boots, and `test_asm` (needs unicorn).
