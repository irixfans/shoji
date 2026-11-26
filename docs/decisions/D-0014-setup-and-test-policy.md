# D-0014: Setup and test policy: unattended Setup in tests, Jazz disks retire, fixture NICs stay until real ones exist

- Date: 2026-11-23
- Decided by: owner (replan rulings 16, 17, 18 and 19)
- Status: in force; ruling 16 deferred

## Context

No SGI target had run NT Setup. Every installed disk came from QEMU's Jazz machine.

## Decision

Setup media redistribution is deferred (16). Tests run Setup unattended (17). Jazz-made disks retire once Setup works on a machine (18). `pcnet` and `tulip` stay as test fixtures until the IOC3 and MACE Ethernet drivers exist (19).

## Alternatives rejected

Testing the interactive route; keeping Jazz disks permanently.

## Consequences

Setup runs unattended on the Origin 200 only (2026-11-25). We publish only our HALs, drivers and answer files, never Microsoft's files. The interactive OEM-disk route cannot work without a floppy stand-in.

## Links

- [replan sections 5 and 10.1](../plans/replan.md)
- [setup-media-and-disks](../designs/setup-media-and-disks.md)
- [setup-unattended-probe](../research/setup-unattended-probe.md)
