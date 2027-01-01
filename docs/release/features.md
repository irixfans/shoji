# What works, per machine

**Everything here is emulation only. Nothing has ever been run on real SGI hardware.** An emulator is a model written from
manuals, public drivers and captures. A pass here means NT behaved on the model. It does not mean a real machine would.

This preview claims what one row of [the final check pass](final-pass.md) per feature proves, and nothing else: no NT Server,
profile interrupt, STOP screen, clock, USB beyond what an install uses, multiprocessor behaviour or switching back to IRIX.
[The status pages](../status/features.md) keep the wider record.

| State | Meaning |
|---|---|
| works | The row passed in the final check pass |
| not yet proven | The final pass has not run the row to a result. The cell says what the last earlier run did |
| missing | The row failed |

A check is an automated boot test in [`tools/bootcheck`](../../tools/bootcheck/README.md). Dates are in December 2026.

## Indy

iris, built from our fork. One R4400SC. Newport at 1280 x 1024, 8 bits only. No sound recording, no USB. The R5000 does not start.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `indy-iso-setup` | passed 2026-12-26 |
| Desktop | works | `indy-chd` | passed 2026-12-26 |
| Restart | works | `indy-restart` | passed 2026-12-26 |
| Network | works | `indy-net` | passed 2026-12-26 |
| Serial | works | `indy-serial` | passed 2026-12-26 |
| Audio | works | `indy-audio` | passed 2026-12-26 |
| Graphics | works | `indy-gdi-scene` | passed 2026-12-26 |
| Crash dump | works | `indy-dump` | passed 2026-12-26 |

## Origin 200

One processor. Drawing is the PsiTech RAD4 as a plain framebuffer, with NT's software OpenGL. Sound is the PCI Digital Audio Board, without recording. Network, serial and drawing checks start from the bring-up firmware.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `rad4-iso-setup` | passed 2026-12-31 |
| Desktop | works | `origin200-chd` | passed 2026-12-31 |
| Network | works | `origin200-net` | passed 2026-12-25 |
| Serial | works | `origin200-serial` | passed 2026-12-25 |
| Audio | works | `origin200-audio` | passed 2026-12-25 |
| Graphics | works | `origin200-gdi-scene` | passed 2026-12-25 |

## Origin 2000

One node. Drawing is the RAD4-KM as a plain framebuffer, with NT's software OpenGL. Sound is the RAD1, without recording. Network, serial and drawing checks start from the bring-up firmware.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin2000-rad4km-iso-setup` | passed 2026-12-31 |
| Desktop | works | `origin2000-chd` | passed 2026-12-31 |
| Network | works | `origin2000-net` | passed 2026-12-25 |
| Serial | works | `origin2000-serial` | passed 2026-12-25 |
| Audio | works | `origin2000-audio` | passed 2026-12-25 |
| Graphics | works | `origin2000-rad4-gdi-scene` | passed 2026-12-25 |

## Onyx2

A blank-disk install with InfiniteReality as the only display. Nothing else is claimed.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `onyx2-blank-iso-setup` | passed 2026-12-25 |

## Origin 300

Two processors. The display is a VGA card. No sound.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin300-iso-setup` | passed 2026-12-25 |
| Desktop | works | `origin300-chd` | passed 2026-12-25 |
| Network | works | `origin300-net` | passed 2026-12-26 |
| Serial | works | `origin300-serial` | passed 2026-12-26 |
| Boot variable kept | works | `origin300-store` | passed 2026-12-25 |

## Fuel

VPro has no drawing or OpenGL check; install, desktop and graphics use VPro as the only display, as does the rebuilt PROM's desktop check; the other checks a VGA card. Sound needs a DM8.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `fuel-vpro-iso-setup` | passed 2026-12-31 |
| Desktop | works | `fuel-chd` | passed 2026-12-31 |
| Network | works | `fuel-net` | passed 2026-12-25 |
| Serial | works | `fuel-serial` | passed 2026-12-25 |
| Audio | works | `fuel-audio` | passed 2026-12-25 |
| Graphics | works | `fuel-vpro-blank-iso-setup` | passed 2026-12-25 |

## Origin 350

The display is a VGA card. Sound needs a DM8.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin350-iso-setup` | passed 2026-12-25 |
| Desktop | works | `origin350-chd` | passed 2026-12-25 |
| Network | works | `origin350-net` | passed 2026-12-25 |
| Serial | works | `origin350-serial` | passed 2026-12-25 |
| Audio | works | `origin350-audio` | passed 2026-12-25 |

## Tezro

Install, desktop, graphics and the rebuilt PROM's desktop check use VPro as the only display. The other checks use a VGA card.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `tezro-vpro-iso-setup` | passed 2026-12-31 |
| Desktop | works | `tezro-chd` | passed 2026-12-31 |
| Network | works | `tezro-net` | passed 2026-12-25 |
| Serial | works | `tezro-serial` | passed 2026-12-26 |
| Audio | works | `tezro-audio` | passed 2026-12-27 on QEMU 11.1.90-21; recording is not claimed |
| Graphics | works | `tezro-vpro-iso-setup` | passed 2026-12-26 |

## Onyx 350

Install, desktop, graphics and the rebuilt PROM's desktop check use InfiniteReality4 as the only display; drawing and OpenGL on it are untested. The other checks use a VGA card.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `onyx350-kona-iso-setup` | passed 2026-12-31 |
| Desktop | works | `onyx350-chd` | passed 2026-12-31 |
| Network | works | `onyx350-net` | passed 2026-12-26 |
| Serial | works | `onyx350-serial` | passed 2026-12-26 |
| Graphics | works | `onyx350-kona-iso-setup` | passed 2026-12-25 |

## O2

QEMU. One processor, an R5000 module. CRIME drawing is checked at 32 bits. No USB.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `o2-iso-setup` | passed 2026-12-25 |
| Desktop | works | `o2-chd` | passed 2026-12-25 |
| Network | works | `o2-net` | passed 2026-12-25 |
| Serial | works | `o2-serial` | passed 2026-12-25 |
| Audio | works | `o2-audio` | passed 2026-12-25 |
| Graphics | works | `o2-gdi-scene-32` | passed 2026-12-25 |
| Crash dump | works | `o2-dump` | passed 2026-12-25 |
| Shut down | works | `o2-poweroff` | passed 2026-12-25 |
