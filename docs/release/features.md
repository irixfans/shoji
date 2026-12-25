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
| Install | works | `indy-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `indy-chd` | not run |
| Restart | not yet proven | `indy-restart` | passed 2026-12-19 |
| Network | not yet proven | `indy-net` | passed 2026-12-19 |
| Serial | not yet proven | `indy-serial` | passed 2026-12-21 on an earlier iris build |
| Audio | not yet proven | `indy-audio` | passed 2026-12-19 |
| Graphics | not yet proven | `indy-gdi-scene` | passed 2026-12-19 |
| Crash dump | not yet proven | `indy-dump` | passed 2026-12-19; timed out in the pass |

## Origin 200

One processor. Drawing is the PsiTech RAD4 as a plain framebuffer, with NT's software OpenGL. Sound is the PCI Digital Audio Board, without recording. Network, serial and drawing checks start from the bring-up firmware.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin200-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `origin200-chd` | not run |
| Network | works | `origin200-net` | passed 2026-12-25 |
| Serial | works | `origin200-serial` | passed 2026-12-25 |
| Audio | works | `origin200-audio` | passed 2026-12-25 |
| Graphics | works | `origin200-gdi-scene` | passed 2026-12-25 |

## Origin 2000

One node. Drawing is the RAD4-KM as a plain framebuffer, with NT's software OpenGL. Sound is the RAD1, without recording. Network, serial and drawing checks start from the bring-up firmware.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin2000-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `origin2000-chd` | not run |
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
| Desktop | not yet proven | `origin300-chd` | not run |
| Network | not yet proven | `origin300-net` | passed once and failed once, 2026-12-19 |
| Serial | not yet proven | `origin300-serial` | passed 2026-12-19 |
| Boot variable kept | works | `origin300-store` | passed 2026-12-25 |

## Fuel

VPro has no drawing or OpenGL check; the graphics row is an install with VPro as the only display. Sound needs a DM8.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `fuel-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `fuel-chd` | not run |
| Network | not yet proven | `fuel-net` | passed 2026-12-19, then failed once on a fault since fixed |
| Serial | not yet proven | `fuel-serial` | passed 2026-12-19 |
| Audio | works | `fuel-audio` | passed 2026-12-25 |
| Graphics | works | `fuel-vpro-blank-iso-setup` | passed 2026-12-25 |

## Origin 350

The display is a VGA card. Sound needs a DM8.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `origin350-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `origin350-chd` | not run |
| Network | not yet proven | `origin350-net` | passed 2026-12-19 |
| Serial | not yet proven | `origin350-serial` | passed 2026-12-19 |
| Audio | not yet proven | `origin350-audio` | passed 2026-12-19 |

## Tezro

VPro graphics is not shown: its row failed. The other checks use a VGA card.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `tezro-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `tezro-chd` | not run |
| Network | not yet proven | `tezro-net` | passed 2026-12-19 |
| Serial | not yet proven | `tezro-serial` | passed 2026-12-19 |
| Audio | not yet proven | `tezro-audio` | passed 2026-12-22 |
| Graphics | missing | `tezro-vpro-iso-setup` | failed 2026-12-25 |

## Onyx 350

The graphics row is an install with the InfiniteReality pipe. The other checks use a VGA card.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `onyx350-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `onyx350-chd` | not run |
| Network | not yet proven | `onyx350-net` | passed once and failed once |
| Serial | not yet proven | `onyx350-serial` | passed once and failed once |
| Graphics | works | `onyx350-kona-iso-setup` | passed 2026-12-25 |

## O2

QEMU. One processor, an R5000 module. CRIME drawing is checked at 32 bits. No USB.

| Feature | State | Check | Notes |
|---|---|---|---|
| Install | works | `o2-iso-setup` | passed 2026-12-25 |
| Desktop | not yet proven | `o2-chd` | not run |
| Network | not yet proven | `o2-net` | passed 2026-12-19 |
| Serial | not yet proven | `o2-serial` | passed 2026-12-19; failed once on 2026-12-18 receiving at 115200 |
| Audio | not yet proven | `o2-audio` | last passed 2026-12-11; the check has changed since |
| Graphics | works | `o2-gdi-scene-32` | passed 2026-12-25 |
| Crash dump | works | `o2-dump` | passed 2026-12-25 |
| Shut down | not yet proven | `o2-poweroff` | passed 2026-12-19 |
