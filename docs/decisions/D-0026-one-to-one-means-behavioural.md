# D-0026: 1:1 means behavioural: a poll is compared by the values it read, not the number of passes

- Date: 2026-11-25
- Decided by: maintainer's call (implemented in tools/compare, commit 02db0b31)
- Status: in force, amended 2026-11-29 (see the amendment)

## Context

A poll loop runs as many passes as its build is early or late by, so a rebuild with fewer instructions than SGI's polls a different number of times and a pass-count check fails on code that is right.

## Decision

Identical means equal to the stock run in device requests, RAM stores and console, on the emulator named. A run of reads of one register is compared by its first and last value; a loop that reads the counter each pass is a sequence of passes with equal passes in a row folded. A wait on the counter alone keeps the elapsed-ticks rule. A poll that ends on another value, has fewer or more distinct values or starts on a later one still diverges.

## Alternatives rejected

Counting passes; special timed entries per register.

## Consequences

IP27 slice 6 compares identical to its last console line with eight leaf routines rebuilt. The IP35 stock capture is not identical to itself, so that hybrid is compared by register only.

## Amendment, 2026-11-29: the test is behavioural, not bytes

Every rebuilt PROM is Rust. A Rust rebuild is identical when it matches the stock run in requests, RAM stores and console, not in SGI's bytes. Stack-frame and return-address stores are a declared divergence class, in progress on branch `f1-frame-stores`.

## Links

- [tools/compare SPEC](../../tools/compare/SPEC.md)
- [prom notebook 2026-11-25](../notebooks/prom.md)
- [prom-rebuilds](../plans/prom-rebuilds.md)
