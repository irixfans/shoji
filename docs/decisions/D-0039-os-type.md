# D-0039: The byte-order mode is a one-byte PROM variable named os_type, checked early by both firmware halves

- Date: 2026-12-03
- Decided by: owner
- Status: in force; nothing built. Supersedes [D-0022](D-0022-os-choice-is-the-latch.md). Amends [D-0031](D-0031-two-firmwares-alpha-style.md) and [D-0001](D-0001-shoji-repository-and-port-names.md) where they name `osmode`, the `boot ... nt` switch or the Return to IRIX item

## Context

D-0022 made the OS choice a "live view" of the byte-order latch, set through a `setenv` hook, and D-0031 gave the reflashable machines a `boot ... nt` switch and a Return to IRIX item instead. A UX pass (the boot UX draft (`docs/designs/boot-ux-draft.md` on branch `boot-ux`)) found that an unmodified `setenv` cannot persist a name the PROM's table does not know: on the Origin 300 model `setenv -p` of an unknown name was lost at reset, and IRIX's `nvram` cannot define new names. DEC's Alpha solved the same choice with one SRM variable, `os_type`, that either console can set.

## Decision

- The variable is `os_type`. You type `irix` or `nt`; it is stored as one byte, `0` for irix and `1` for nt.
- It is a static variable of our ship-build PROMs: a new row in each machine's own variable table, read and written by the PROM's normal `setenv`, `printenv` and `resetenv`. `resetenv` means irix. No `-p`, no special `setenv` path, no dynamic-names area.
- Every rebuilt PROM has a stock build identical to SGI's, proven in CI, and a ship build with declared features behind build switches. `os_type` is the first such feature, so the big-endian half may carry it.
- Both halves check `os_type` early in each start. If it differs from the running byte order, the firmware flips the latch and restarts, once per power-on; a second disagreement stops at the menu with a message.
- A one-time override command in each half boots the other side once without changing `os_type`. Menu shortcuts on both sides set it. The firmware confirms before the flash erase at the menu shortcut, and does not ask again after NT's tool has asked.
- Named per-OS entries in big-endian mode, as the Visual Workstation PROM had, only where the store has room (not the Indy or the Indigo2).
- Each OS switches by writing NVRAM directly: NT through our HAL, Linux and OpenBSD through a small driver or tool of ours, IRIX through `nvram` if its kernel allows, else a small IRIX tool, which would be the project's first IRIX-side code.
- Per machine: IP27 and IP35 a row at one shared offset inside the checksummed Timekeeper table, revision byte unchanged; the O2 a flash `env` row that only records the choice; the Indy a row in its battery RAM table; the Indigo2 one byte if its EEPROM has one free; the Octane refuses.
- The Origins are first.

## Alternatives rejected

- A live view of the latch with a `setenv` hook (D-0022): customises `setenv`.
- `osmode` as an unknown name set with `setenv -p`: lost at reset on a stock table.
- A disk-based chooser started by SGI's stock PROM: lost with the NVRAM battery, and it adds a program per word size.
- Request files in the volume header for OSes that cannot write NVRAM.

## Consequences

- [os-type](../designs/os-type.md) is the binding design. The `osmode` passages of the boot-ux draft, setup-media-and-disks 5.1 and authentic-firmware 11.6 and 12.4 are history.
- The interim `nt` volume-header program stays only while a machine's big-endian slot holds SGI's binary.
- Today's Origin 300 HAL, which keeps `OSMODE` in a RAM page and runs the flash erase itself, changes to write the row and leave the erase to the firmware.
- On the Origins every one-time NT visit costs the flash erase on the way back.
- The IP35 HAL needs a Timekeeper store with byte accesses at offset XOR 3.

## What settles the unknowns

On the model: whether a node-board serial change, `resetenv` or the PROM's NVRAM erase touches the chosen bytes; whether IRIX uses them; the real part sizes; NVRAM data bytes through the little-endian lanes; whether IRIX's `nvram` reaches the row. Listed in [os-type section 10](../designs/os-type.md#10-open-and-checkable-on-the-model).

## Links

- [os-type](../designs/os-type.md)
- the boot UX draft (`docs/designs/boot-ux-draft.md` on branch `boot-ux`) and its walkthrough on `boot-ux-walk`
- [D-0022](D-0022-os-choice-is-the-latch.md), [D-0031](D-0031-two-firmwares-alpha-style.md), [D-0001](D-0001-shoji-repository-and-port-names.md), [D-0032](D-0032-flash-erase-safety.md)
