# D-0038: Audio crate and driver names, and sound counts toward a machine being done

- Date: 2026-11-27
- Decided by: owner (naming always goes to the owner)
- Status: in force, amended 2026-11-28 (one user-mode DLL per chip; `wave-mixer` becomes `sgiaudio`); nothing built

## Context

The [audio design](../designs/audio.md) names the chips but leaves crate and driver names to the owner. Its acceptance was the desktop checks alone, so a machine with a sound chip could be done without playing a sound.

## Decision

Crates: `mace-audio` (MACE and its AD1843), `hal2`, `rad1` and `ice1724`.

Drivers: `maceaud.sys`, `hal2.sys`, `rad1.sys` and `ice1724.sys`.

Sound counts toward a machine being done. Working audio is part of each machine's acceptance where the machine has audio.

## Alternatives rejected

None proposed.

## Consequences

The audio design uses these names. Each machine with audio gets a working-audio check as part of its acceptance; no such check is written yet.

## Links

- [audio design](../designs/audio.md)
- [program plan, W12](../plans/program.md#2-workstreams)
- [D-0028](D-0028-port-and-driver-names.md)

## Amendment 2026-11-28: one user-mode DLL per chip

Decided by: owner.

1. Each chip has one user-mode DLL, named like its driver: `maceaud.dll`, `hal2.dll` and `rad1.dll`, and `ice1724.dll` for the DM8's chip under the same rule.
2. Each DLL replaces, for its chip, the stock `mmdrv.dll` and our `sgimix.dll`. It is the wave client that `winmm` loads, and it carries the mixer.
3. The shared crate `wave-mixer` is renamed `sgiaudio`.

### Consequences

- Nothing is built. Until the rename and the per-chip DLLs land, the code still uses `wave-mixer` and `sgimix.dll`, and the audio design says so.
