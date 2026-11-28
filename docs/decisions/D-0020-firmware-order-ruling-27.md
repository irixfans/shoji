# D-0020: Firmware order (ruling 27): chain loader first, rebuilt PROMs second, and every route uses a real hardware mechanism

- Date: 2026-11-26
- Decided by: owner (replan ruling 27)
- Status: in force; the design is [chain-load](../designs/chain-load.md). The end state of the route is amended by [D-0031](D-0031-two-firmwares-alpha-style.md): the shim becomes the installer of a two-firmware flash, and the reset-vector ARC stage is kept as a bring-up tool, not retired

## Context

The product route had been the reset-vector stage of ntarc with emulator properties (`x-cpu-byte-order`, `x-restart-entry`, `big-endian=off`), and every rebuilt PROM was the target. Those properties have no hardware counterpart, and the rebuilds take the longest.

## Decision

The stock SGI PROM does its own set-up and menu. On the Origin 200, 2000, 300 and 350 a small big-endian shim, booted from a disk's volume header as the PROM boots `sash`, writes a dual-order boot block and our little-endian entry into free PROM flash, clears bit 15 of the mode word at `+0x64` and cold-resets, as SGI's flash tools do. Our entry runs ntarc's front-end and then the layer, and setting bit 15 and resetting returns to IRIX. The Indy runs the stock PROM on a modified chip with the 25-word hook, a stub and the real EEROM write. The O2 and Octane use a little-endian module and our little-endian PROM rebuild with the layer inside. `ntarc` at the reset vector is bootstrap and a proving tool and retires per machine. Rebuilt Origin and Indy PROMs follow the chain loader. No byte-order flip is an emulator approximation. The chain loader is the top-priority workstream (replan stream L).

## Alternatives rejected

Continuing with the emulator-only restart as the shipped route; making the rebuilt PROMs the first route on every machine; a Rust rebuild before anything boots.

## Consequences

Rulings 12 and 13 are amended (D-0011, D-0012). That the Origin hardware replays the mode word is inferred, and QEMU models it (D-0025). The Fuel is refused by `setmodebits`, so the chain loader may not reach it. The `*-prom-desktop` checks that start from a stock PROM are landing and only `o2-prom-desktop` exists; each reset-vector check retires once its machine's check is green.

## Links

- [chain-load design](../designs/chain-load.md)
- [replan section 4 and ruling 27](../plans/replan.md)
- [authentic-firmware section 1.2](../designs/authentic-firmware.md)
