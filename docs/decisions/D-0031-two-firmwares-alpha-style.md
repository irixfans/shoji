# D-0031: Two firmwares, Alpha-style, on every machine whose PROM can be reflashed in place

- Date: 2026-11-26
- Decided by: owner
- Status: in force; nothing built beyond what the chain loader already does on QEMU

## Context

The chain loader of D-0020 boots a big-endian shim from a volume header. The shim writes a dual-order boot block, clears bit 15 of the mode word and resets. Setting bit 15 again for the way back to IRIX needs an erase of the sector with the reset code, and the first design left it as a separate step. D-0021 meant one image holding a big-endian build and a little-endian build of SGI's PROM. That image has no room on the Origin 200 and 2000, and it needs a little-endian rebuild of the whole PROM that NT does not need: NT needs only the ARC layer and the machine's set-up code that `ntarc` already carries.

DEC's Alpha machines solved the same problem with two firmwares: SRM for the Unix side and AlphaBIOS for NT, one chosen by a stored setting, and each can start the other.

## Decision

On every machine whose PROM is reflashed in place, which is the Origin and Onyx families on the IP27 and IP35 boards (Origin 200, 2000, 300, 350, the Fuel and Tezro), the target is two firmwares in one flash:

- A small start-up block runs in either byte order. It is the dual-order boot block and stub of the chain loader.
- SGI's big-endian PROM runs when the CPU comes up big-endian. This is SGI's own binary until our rebuild replaces it.
- Our little-endian NT console (`ntarc`'s front-end and layer) runs when the CPU comes up little-endian.
- The stored byte-order setting, the mode word at `+0x64`, bit 15, picks which one runs after a cold reset.
- The shim is the installer, run once from disk, like Alpha's firmware-update floppy. The first install rewrites the start-up sector and, on the IP35 family, programs the console and a copy of the stock sector into the free tail. The Origin 200 and 2000 first need the rebuilt, compressed PROM ([ip27-compressed-prom](../designs/ip27-compressed-prom.md)).
- SGI's prompt gets a `boot ... nt` switch and the NT console gets a Return to IRIX menu item. Each flips the setting and resets once.
- Ordinary boots never write flash. A switch costs one reset. IRIX to NT clears bit 15 and is program-only. NT to IRIX sets it and erases one sector (D-0032).

The Indy and the O2 are unchanged: their route is a socketed chip and a CPU module, and D-0021 and D-0022 stand for them.

## Replaces

- D-0021, for the reflashable machines: no little-endian build of SGI's PROM, no two builds in one compressed image. The monitor-in-the-big-endian-half rule goes with it, because the big-endian PROM is simply the whole of SGI's PROM. The compression rule stays, because the Origin 200 and 2000 still need it for room.
- D-0022, in part: the setting is still the latch itself and never a stored copy, but on these machines the user's control is the `boot ... nt` switch and the menu item, not a `setenv` variable. The variable stays the surface on the O2 and the Indy.
- The shim's separate `commit` boot of chain-load: install and switch are one program run from either side, and the install is no longer two boots.
- The RAM-staging route on the Origin 200 and 2000 stays only as the proving route until the compressed PROM exists. It is not the target.

## Alternatives rejected

- One image with both builds of the PROM (D-0021): needs a little-endian rebuild NT does not use, and has no room on the IP27 with the rest.
- A stored OS variable the start-up code reads: it can disagree with the latch (D-0022).
- Clearing bit 15 on every NT boot and setting it on every IRIX boot: writes flash on ordinary boots.

## Consequences

- The Origin 300 family fits today: 620,888 bytes are free in the code area and the console is 72,932 (chain-load section 3.3).
- The Origin 200 and 2000 have 8,752 bytes free. The target waits on the rebuilt, compressed IP27 PROM, whose first install is a full reflash of the code area, not one sector. D-0032 says what that does to the risk.
- Every switch from NT to IRIX is a sector erase, not only the install.
- The `boot ... nt` form is open: a stock PROM has no such switch, so on a stock PROM it can only be a volume-header program named `nt`, and on our rebuilt PROM it can be native. The owner picks.
- SGI's `setmodebits` refuses the Fuel's board class. That does not stop our own routine, but whether the Fuel's reset order allows the model is unread, and its chain stops at NT's kernel banner on QEMU for an unrelated reason (ip35-family section 10).

## What settles the unknowns

- That the node replays the mode word at a cold reset (inferred): a hardware run, or the Hub and Bedrock specification. QEMU models it (D-0025).
- Whether the lane reading lets one block run in both orders: the QEMU change in chain-load section 3.2, then hardware.
- Whether IRIX and the IO6 monitor ever enter the vector slots the block replaces: an IRIX boot under the installed block (not run).
- The Origin 200 and 2000 size budget: the first proof in [ip27-compressed-prom](../designs/ip27-compressed-prom.md#7-the-smallest-first-proof).

## Links

- [chain-load](../designs/chain-load.md)
- [authentic-firmware section 11](../designs/authentic-firmware.md#11-two-firmwares-in-one-flash)
- [ip27-compressed-prom](../designs/ip27-compressed-prom.md)
- [D-0020](D-0020-firmware-order-ruling-27.md), [D-0021](D-0021-one-image-dual-boot.md), [D-0022](D-0022-os-choice-is-the-latch.md), [D-0032](D-0032-flash-erase-safety.md)
