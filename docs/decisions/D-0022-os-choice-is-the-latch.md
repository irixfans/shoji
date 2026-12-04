# D-0022: The OS choice is sticky, set with setenv, and is a live view of the byte-order latch

- Date: 2026-11-25 (sticky, setenv), 2026-11-26 (live view)
- Decided by: owner
- Status: in force; the variable is now named `osmode` with the values `irix` and `nt` ([D-0001](D-0001-shoji-repository-and-port-names.md), amended 2026-11-27). On the reflashable machines the control is the `boot ... nt` switch and the Return to IRIX item ([D-0031](D-0031-two-firmwares-alpha-style.md)); the latch stays the only state
- Superseded on 2026-12-03 by [D-0039](D-0039-os-type.md): the choice is the one-byte PROM variable `os_type`, checked early by both halves

## Context

The first call was a small module in the big-endian half that read a stored variable at start-up, wrote the latch and reset. A stored copy can disagree with the latch after a lost write or a reflash, and the Indy's NVRAM has no field for a new name.

## Decision

The latch keeps the last-chosen OS across power cycles and is set with the PROM's own `setenv`, or the equivalent in the ARC layer's menu. One variable is a view of the platform's latch, not a stored copy: reading it shows what the latch holds, setting it writes the latch (the Indy EEROM bit, the Origin flash mode word) and resets, and `resetenv` returns it to `irix`. The Start Windows NT menu item stays as a convenience that sets the variable.

## Alternatives rejected

A stored variable read at start-up (the maintainer's earlier call).

## Consequences

On the O2 the latch is outside the machine, so `setenv` starts a switch through the mode-PROM emulator (D-0024) and phase 1 only tells the user what to do. Setup restarts twice and needs the stickiness. Today NT's HAL writes the Origin 200's shared NVRAM fields, which would overwrite IRIX's `OSLoader`; that must end before dual-boot.

## Links

- [authentic-firmware 11.6](../designs/authentic-firmware.md)
- [setup-media-and-disks 5.1](../designs/setup-media-and-disks.md)
