# Final check pass

The checks that are run once, on the release commit, before the preview is published. [The plan](plan.md#steps-to-the-preview) says where this falls.

## How to run it

- Build the release commit. Use the QEMU release [Install](install.md#download) names and the tagged iris build.
- Check names are files in [`tools/bootcheck/checks`](../../tools/bootcheck/checks). [The bootcheck README](../../tools/bootcheck/README.md) says how to run one and what inputs it needs.
- Run the Origin 200 and 2000 audio checks with `AUDIO_CD=1`, so the driver under test is the family CD's. Run `indy-audio` with `INSTALL_DISK` set to the disk `indy-audio-install` kept, and `o2-audio` with `o2-audio-install`'s.
- A check that boots an installed disk makes it first with the matching unattended Setup check. Those are inputs, not rows.
- The `-chd` rows are the desktop checks. Run them after `tools/release disk` has made each disk ([tools/release](../../tools/release/README.md)). Each, a file in [`tools/release/checks`](../../tools/release/checks), boots a copy of the CHD with the command its
  install guide gives (`tools/release check-disk`), so it needs the release's firmware and QEMU, and iris for the Indy. A disk whose check fails is not posted.
- [final-pass.toml](final-pass.toml) lists the rows and the disks they need for a check-list runner (`checkrun`), which runs them on Slurm.
- The route column says what starts the machine: `devarc` (bring-up firmware), SGI's PROM with our chain loader, or our own PROM.

Every row outside the O2 table must pass. A failure holds the preview until it is fixed or the claim it proves is withdrawn from
[claims.toml](claims.toml) and [the feature table](features.md) and written up in [the known issues](known-issues.md).
The audio rows require playback and volume. Recording is not claimed: if it fails, it goes into the known issues.
The Origin 300 has no audio row: no SGI manual we hold lists an audio option for it
([audio design](../designs/audio.md)). Its guides point to a web list of PCI cards that we do not hold.
Nothing without a row here is claimed for this preview.

## Results so far

The pass is not complete. Rows marked "not run" have no result from it. The rows ran
on shoji `8e2ca1a1`, `51ec062c` or `395f7e71`, with QEMU sgi-origami-11.1.90-19 (Linux x86_64 archive SHA-256
`43ae06cad248eb0b60398383c5900ff2bb367be9915d1d23c6e33b13ce2f3a6b`) or iris `shoji-preview-20261224a`. Every row's log, its scheduler id, and the
files of the failed runs, are in the evidence store under `shoji-final-pass/`.

- `tezro-vpro-iso-setup` stopped with STOP 0x0000000A at `0x801096CC`, NT 4.0's own [image-mapping race](../decisions/D-0040-stop-a-image-mapping-race.md). Not rerun.
- `onyx350-vpro-iso-setup` (no row) logged on and wrote its facts, and the VPro's screen stayed black. The cause is not found.
- `indy-dump` timed out waiting for another job's Setup disk. It needs a rerun with a longer limit.

## Indy

| Machine | Feature | Check | Route | 2026-12-25 |
|---|---|---|---|---|
| Indy | install | `indy-iso-setup` | our PROM | pass |
| Indy | desktop | `indy-chd` | bring-up firmware | not run |
| Indy | restart | `indy-restart` | our PROM | not run |
| Indy | network | `indy-net` | our PROM | not run |
| Indy | serial | `indy-serial` | our PROM | not run |
| Indy | audio | `indy-audio` | our PROM | not run |
| Indy | graphics | `indy-gdi-scene` | our PROM | not run |
| Indy | crash dump | `indy-dump` | our PROM | inconclusive (timeout) |

## Origin 200, Origin 2000 and Onyx2 (IP27)

| Machine | Feature | Check | Route | 2026-12-25 |
|---|---|---|---|---|
| Origin 200 | install | `origin200-iso-setup` | bring-up firmware | pass |
| Origin 200 | desktop | `origin200-chd` | bring-up firmware | not run |
| Origin 200 | network | `origin200-net` | bring-up firmware | pass |
| Origin 200 | serial | `origin200-serial` | bring-up firmware | pass |
| Origin 200 | audio | `origin200-audio` | SGI PROM + chain loader | pass |
| Origin 200 | graphics | `origin200-gdi-scene` | bring-up firmware | pass |
| Origin 2000 | install | `origin2000-iso-setup` | bring-up firmware | pass |
| Origin 2000 | desktop | `origin2000-chd` | bring-up firmware | not run |
| Origin 2000 | network | `origin2000-net` | bring-up firmware | pass |
| Origin 2000 | serial | `origin2000-serial` | bring-up firmware | pass |
| Origin 2000 | audio | `origin2000-audio` | SGI PROM + chain loader | pass |
| Origin 2000 | graphics | `origin2000-rad4-gdi-scene` | bring-up firmware | pass |
| Onyx2 | install | `onyx2-blank-iso-setup` | bring-up firmware | pass |

## Origin 300 family (IP35)

| Machine | Feature | Check | Route | 2026-12-25 |
|---|---|---|---|---|
| Origin 300 | install | `origin300-iso-setup` | bring-up firmware | pass |
| Origin 300 | desktop | `origin300-chd` | bring-up firmware | not run |
| Origin 300 | network | `origin300-net` | SGI PROM + chain loader | not run |
| Origin 300 | serial | `origin300-serial` | SGI PROM + chain loader | not run |
| Origin 300 | boot variable kept | `origin300-store` | bring-up firmware | pass |
| Fuel | install | `fuel-iso-setup` | bring-up firmware | pass |
| Fuel | desktop | `fuel-chd` | bring-up firmware | not run |
| Fuel | network | `fuel-net` | SGI PROM + chain loader | not run |
| Fuel | serial | `fuel-serial` | SGI PROM + chain loader | not run |
| Fuel | audio | `fuel-audio` | SGI PROM + chain loader | pass |
| Fuel | graphics | `fuel-vpro-blank-iso-setup` | bring-up firmware | pass |
| Origin 350 | install | `origin350-iso-setup` | bring-up firmware | pass |
| Origin 350 | desktop | `origin350-chd` | bring-up firmware | not run |
| Origin 350 | network | `origin350-net` | SGI PROM + chain loader | not run |
| Origin 350 | serial | `origin350-serial` | SGI PROM + chain loader | not run |
| Origin 350 | audio | `origin350-audio` | SGI PROM + chain loader | not run |
| Tezro | install | `tezro-iso-setup` | bring-up firmware | pass |
| Tezro | desktop | `tezro-chd` | bring-up firmware | not run |
| Tezro | network | `tezro-net` | SGI PROM + chain loader | not run |
| Tezro | serial | `tezro-serial` | SGI PROM + chain loader | not run |
| Tezro | audio | `tezro-audio` | SGI PROM + chain loader | not run |
| Tezro | graphics | `tezro-vpro-iso-setup` | bring-up firmware | **fail** |
| Onyx 350 | install | `onyx350-iso-setup` | bring-up firmware | pass |
| Onyx 350 | desktop | `onyx350-chd` | bring-up firmware | not run |
| Onyx 350 | network | `onyx350-net` | SGI PROM + chain loader | not run |
| Onyx 350 | serial | `onyx350-serial` | SGI PROM + chain loader | not run |
| Onyx 350 | graphics | `onyx350-kona-iso-setup` | bring-up firmware | pass |

## O2: ships if it passes, not fixed for this preview

A route whose rows pass ships, labelled with its limits. A failing row does not hold the preview: it goes into the known issues.

| Machine | Feature | Check | Route | 2026-12-25 |
|---|---|---|---|---|
| O2 | install | `o2-iso-setup` | our PROM | pass |
| O2 | desktop | `o2-chd` | our PROM | not run |
| O2 | network | `o2-net` | our PROM | not run |
| O2 | serial | `o2-serial` | our PROM | not run |
| O2 | audio | `o2-audio` | our PROM | not run |
| O2 | graphics | `o2-gdi-scene-32` | our PROM | pass |
| O2 | crash dump | `o2-dump` | our PROM | pass |
| O2 | shut down | `o2-poweroff` | our PROM | not run |
