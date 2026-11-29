# D-0038: Audio crate and driver names, and sound counts toward a machine being done

- Date: 2026-11-27
- Decided by: owner (naming always goes to the owner)
- Status: in force, amended 2026-11-28 (one user-mode DLL per chip; `wave-mixer` becomes `sgiaudio`); the amendment is written, not yet proven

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

What is written (2026-11-28):

- The crate is `crates/sgiaudio` and holds wave out, wave in, aux and the mixer; `wave-mixer` and the mixer-only wrapper `drivers/sgimix` are gone.
- `drivers/audioglue` is the Win32 half, and `maceaud-dll`, `hal2-dll` and `rad1-dll` build `maceaud.dll`, `hal2.dll` and `rad1.dll` from it.
  Each DLL carries wave out, wave in, aux and the mixer.
- Each `oemsetup.inf` has one entry, the chip's DLL with the types `wave,aux,mixer`, and its section lists the `.sys`. The DLL's `DRV_INSTALL` creates its own
  chip's service and no other. The one-DLL layout and that install are the shape of the stock `sndblst.dll`; the owner named the DDK's Sound Blaster sample as the model, and no
  sample source was opened here.
- `ice1724.dll` waits for the ice1724 driver, which is not written.

What has not run: the three DLLs have not been built into a disk image, installed through the Add button or booted, and the host tests of the new wave and aux code
are not recorded as passing. The check results the audio design records (the install, the volume, wave in) are for the earlier pair, the stock `mmdrv.dll` with `sgimix.dll`, and
they do not carry over. The decision stands as written above; what remains is to prove it with `octane-audio-install`, `o2-audio` and, if iris's Indy runs NT, `indy-audio`.
