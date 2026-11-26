# D-0025: QEMU models the Origin's flash-word replay at cold reset, rated inferred, with a strap setting beside it

- Date: 2026-11-25 (maintainer), settled 2026-11-26 by ruling 27
- Decided by: maintainer's call, open to the owner's change; the chain loader of ruling 27 depends on it
- Status: in force; QEMU an earlier change is open

## Context

The first lean was not to model a replayed flash word before the reverse engineering answered (authentic-firmware section 9, item 2). The R10000 loads its mode word at every cold reset, the stock IP27 and IP35 PROMs read the flash word at `+0x64` on every cold start, and no register holds a mode word software could write. A reverse-engineering review reads this as replay. The chain loader needs the replay to exist in the model.

## Decision

QEMU's R10000 asks its node's flash for the word at every cold reset and takes bit 15 as its byte order, with no new register. A `strap` setting beside it makes both outcomes testable. Soft reset and NMI keep the order. A flash without the `ip27conf` signature gives no word. The rating is inferred: replay is not established and a strap is disfavoured, not excluded.

## Alternatives rejected

Waiting for the answers to RE-6 and RE-7 (the old lean, now settled). Giving the reading to the Hub or Bedrock (no source names the chip).

## Consequences

Authentic-firmware section 9 item 2 now says settled. IP35 still writes the topology's mode word over the loaded flash at start until a node EEPROM record is modelled. The Fuel and Octane get no replay model ahead of RE-7 and RE-9.

## Links

- [QEMU an earlier change](https://forge.example/owner/qemu/pulls/2445)
- [authentic-firmware 1.2 and 11.6 item 6](../designs/authentic-firmware.md)
