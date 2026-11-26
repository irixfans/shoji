# D-0003: Crates take plain chip names

- Date: 2026-11-23
- Decided by: owner (replan ruling 1)
- Status: in force

## Context

The spike code was organised by port (`ip27hw`, `o2hw`, `originfb`). Chip logic was written twice and the Bridge code lived inside the IP27 HAL.

## Decision

Chip crates are named for the chip: `bridge`, `ioc3`, `hpc3`, `crime`, `mace` and so on. A machine is a list of chips plus glue.

## Alternatives rejected

A prefix (`sgi-bridge`) and a grouped directory (`chips/bridge`).

## Consequences

`ip22hw`, `ip27hw` and `o2hw` were split into chip crates. The IP35 design proposes `pic`, `qlisp` and `bcm5701` in the same style; those names are D-0028.

## Links

- [replan section 2.2 and 10.1](../plans/replan.md)
- [root README, layout](../../README.md)
