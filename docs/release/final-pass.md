# Final check pass

The checks that are run once, on the release commit, before the preview is published. [The plan](plan.md#steps-to-the-preview) says where this falls.

## How to run it

- Build the release commit. Use the QEMU release [the guide](README.md#emulators) names and the tagged iris build.
- Check names are files in [`tools/bootcheck/checks`](../../tools/bootcheck/checks). [The bootcheck README](../../tools/bootcheck/README.md) says how to run one and what inputs it needs.
- Run the Origin 200 and 2000 audio checks with `AUDIO_CD=1`, so the driver under test is the family CD's. Run `indy-audio` with `INSTALL_DISK` set to the disk `indy-audio-install` kept.
- The route column says what starts the machine: `devarc` (bring-up firmware), SGI's PROM with our chain loader, or our own PROM.
- A check that makes a disk comes before the checks that boot it.
- On the Origin families the bring-up firmware is for installs, and its install rows end at the desktop. The installed system is started by the other two routes.

Every row in the first three tables must pass. A failure holds the preview until it is fixed or the claim it proves is withdrawn from
[claims.toml](claims.toml) and [the feature table](features.md) and written up in [the known issues](known-issues.md).
The audio rows require playback and volume. Recording is not claimed: if it fails, it goes into the known issues.
The Origin 300 has no audio row: no SGI manual we hold lists an audio option for it
([audio design](../designs/audio.md)). Its guides point to a web list of PCI cards that we do not hold.

Crash dump, profile, STOP screen, clock, USB, NT Server and switching back to IRIX are not required beyond the rows below.
The feature table keeps what it already records about them.

## Indy

| Check | Family | Route | Feature it proves |
|---|---|---|---|
| `indy-blank-iso-setup` | Indy | our PROM | blank-disk install from the SGI CD |
| `indy-iso-setup` | Indy | our PROM | unattended install from the CD built with `--disk` |
| `indy-setup` | Indy | our PROM | unattended Setup; makes the disk the checks below boot |
| `indy-blank-iso-setup` | Indy | bring-up firmware | blank-disk install from `devarc`'s flash (run as `indy-rom-blank-iso-setup`) |
| `indy-le-prom-desktop` | Indy | bring-up firmware | desktop from `devarc`'s flash (run as `indy-rom-desktop`) |
| `indy-le-prom-desktop` | Indy | our PROM | desktop from cold power-on |
| `indy-restart` | Indy | our PROM | Start, Shut Down, Restart |
| `indy-dump` | Indy | our PROM | crash dump |
| `indy-net` | Indy | our PROM | network: ping |
| `indy-serial` | Indy | our PROM | serial: a file both ways over COM1 |
| `indy-audio-install` | Indy | our PROM | audio: driver installed from its driver disk |
| `indy-audio` | Indy | our PROM | audio: playback and volume, on `indy-audio-install`'s disk |
| `indy-gdi-scene` | Indy | our PROM | graphics: accelerated Newport drawing |
| `indy-gl-scene` | Indy | our PROM | graphics: the OpenGL test scene |

## Origin 200 and 2000 (IP27)

| Check | Family | Route | Feature it proves |
|---|---|---|---|
| `origin200-blank-iso-setup` | IP27 | bring-up firmware | Origin 200 blank-disk install, VGA card |
| `rad4-blank-iso-setup` | IP27 | bring-up firmware | Origin 200 blank-disk install with the RAD4 as the only display |
| `origin2000-impact-blank-iso-setup` | IP27 | bring-up firmware | Origin 2000 blank-disk install with IMPACT as the only display |
| `onyx2-blank-iso-setup` | IP27 | bring-up firmware | Onyx2 blank-disk install with InfiniteReality as the only display |
| `origin200-iso-setup` | IP27 | bring-up firmware | Origin 200 install from the `--disk` CD, one processor |
| `origin200-mp-iso-setup` | IP27 | bring-up firmware | Origin 200 install from the `--disk` CD, two processors |
| `origin2000-iso-setup` | IP27 | bring-up firmware | Origin 2000 install from the `--disk` CD, one node |
| `origin2000-mp2-iso-setup` | IP27 | bring-up firmware | Origin 2000 install from the `--disk` CD, two nodes |
| `origin200-setup` | IP27 | bring-up firmware | Origin 200 unattended Setup; disk for network and serial |
| `rad4-setup` | IP27 | bring-up firmware | Origin 200 unattended Setup on the RAD4; disk for the desktop and drawing |
| `origin2000-setup` | IP27 | bring-up firmware | Origin 2000 unattended Setup; disk for network and serial |
| `origin2000-rad4km-setup` | IP27 | bring-up firmware | Origin 2000 unattended Setup on the RAD4-KM; disk for the desktop and drawing |
| `origin200-prom-setup` | IP27 | SGI PROM + chain loader | Origin 200 unattended Setup through SGI's PROM |
| `origin200-prom-setup-desktop` | IP27 | SGI PROM + chain loader | Origin 200 desktop on that Setup's disk |
| `origin200-prom-desktop` | IP27 | SGI PROM + chain loader | Origin 200 desktop, keyboard and mouse |
| `origin2000-prom-desktop` | IP27 | SGI PROM + chain loader | Origin 2000 desktop, keyboard and mouse |
| `origin200-le-prom-desktop` | IP27 | our PROM | Origin 200 desktop from our PROM |
| `origin200-net` | IP27 | bring-up firmware | Origin 200 network: ping |
| `origin2000-net` | IP27 | bring-up firmware | Origin 2000 network: ping |
| `origin200-serial` | IP27 | bring-up firmware | Origin 200 serial: a file both ways |
| `origin2000-serial` | IP27 | bring-up firmware | Origin 2000 serial: a file both ways |
| `origin200-audio` | IP27 | SGI PROM + chain loader | Origin 200 audio: playback and volume, PCI audio board |
| `origin2000-audio` | IP27 | SGI PROM + chain loader | Origin 2000 audio: playback and volume, RAD1 |
| `origin200-gdi-scene` | IP27 | bring-up firmware | graphics: drawing on the RAD4 |
| `origin2000-rad4-gdi-scene` | IP27 | bring-up firmware | graphics: drawing on the RAD4-KM |

Our PROM on the Origin 2000 is not claimed. It ships only if `origin2000-le-prom-desktop` passes.

## Origin 300 family (IP35)

| Check | Family | Route | Feature it proves |
|---|---|---|---|
| `origin300-blank-iso-setup` | IP35 | bring-up firmware | Origin 300 blank-disk install, USB input |
| `fuel-vpro-blank-iso-setup` | IP35 | bring-up firmware | Fuel blank-disk install with VPro as the only display |
| `origin300-iso-setup` | IP35 | bring-up firmware | Origin 300 install from the `--disk` CD |
| `fuel-iso-setup` | IP35 | bring-up firmware | Fuel install from the `--disk` CD |
| `origin350-iso-setup` | IP35 | bring-up firmware | Origin 350 install from the `--disk` CD |
| `tezro-iso-setup` | IP35 | bring-up firmware | Tezro install from the `--disk` CD |
| `onyx350-iso-setup` | IP35 | bring-up firmware | Onyx 350 install from the `--disk` CD |
| `tezro-vpro-iso-setup` | IP35 | bring-up firmware | graphics: Tezro installs with its VPro as the display |
| `onyx350-vpro-iso-setup` | IP35 | bring-up firmware | graphics: Onyx 350 installs with VPro as the display |
| `onyx350-kona-iso-setup` | IP35 | bring-up firmware | graphics: Onyx 350 installs with the InfiniteReality pipe |
| `origin300-usb-setup` | IP35 | bring-up firmware | Origin 300 unattended Setup; disk for desktop, network and serial |
| `fuel-setup` | IP35 | bring-up firmware | Fuel unattended Setup; disk for desktop, network and serial |
| `origin350-up-setup` | IP35 | bring-up firmware | Origin 350 unattended Setup, uniprocessor; disk for desktop, network and serial |
| `origin350-setup` | IP35 | bring-up firmware | Origin 350 unattended Setup, multiprocessor |
| `tezro-up-setup` | IP35 | bring-up firmware | Tezro unattended Setup, uniprocessor; disk for desktop, network and serial |
| `onyx350-up-setup` | IP35 | bring-up firmware | Onyx 350 unattended Setup, uniprocessor; disk for desktop, network and serial |
| `fuel-audio-setup` | IP35 | bring-up firmware | audio: Setup installs the Fuel's DM8 driver |
| `tezro-audio-up-setup` | IP35 | bring-up firmware | audio: Setup installs the Tezro's audio driver |
| `origin350-audio-up-setup` | IP35 | bring-up firmware | audio: Setup installs the Origin 350's DM8 driver |
| `origin300-prom-setup` | IP35 | SGI PROM + chain loader | Origin 300 unattended Setup through SGI's PROM |
| `origin300-prom-setup-desktop` | IP35 | SGI PROM + chain loader | Origin 300 desktop on that Setup's disk |
| `origin300-prom-desktop` | IP35 | SGI PROM + chain loader | Origin 300 (two processors) desktop |
| `fuel-prom-desktop` | IP35 | SGI PROM + chain loader | Fuel desktop |
| `origin350-prom-desktop` | IP35 | SGI PROM + chain loader | Origin 350 desktop |
| `tezro-prom-desktop` | IP35 | SGI PROM + chain loader | Tezro desktop |
| `onyx350-prom-desktop` | IP35 | SGI PROM + chain loader | Onyx 350 desktop |
| `origin350-mp-prom-desktop` | IP35 | SGI PROM + chain loader | Origin 350 desktop, multiprocessor |
| `origin300-le-prom-desktop` | IP35 | our PROM | Origin 300 desktop from our PROM |
| `fuel-le-prom-desktop` | IP35 | our PROM | Fuel desktop from our PROM |
| `origin350-le-prom-desktop` | IP35 | our PROM | Origin 350 desktop from our PROM |
| `tezro-le-prom-desktop` | IP35 | our PROM | Tezro desktop from our PROM |
| `onyx350-le-prom-desktop` | IP35 | our PROM | Onyx 350 desktop from our PROM |
| `origin300-store` | IP35 | bring-up firmware | a boot variable NT sets survives a power cycle |
| `origin300-net` | IP35 | SGI PROM + chain loader | Origin 300 network: ping |
| `fuel-net` | IP35 | SGI PROM + chain loader | Fuel network: ping |
| `origin350-net` | IP35 | SGI PROM + chain loader | Origin 350 network: ping |
| `tezro-net` | IP35 | SGI PROM + chain loader | Tezro network: ping |
| `onyx350-net` | IP35 | SGI PROM + chain loader | Onyx 350 network: ping |
| `origin300-serial` | IP35 | SGI PROM + chain loader | Origin 300 serial: a file both ways |
| `fuel-serial` | IP35 | SGI PROM + chain loader | Fuel serial: a file both ways |
| `origin350-serial` | IP35 | SGI PROM + chain loader | Origin 350 serial: a file both ways |
| `tezro-serial` | IP35 | SGI PROM + chain loader | Tezro serial: a file both ways |
| `onyx350-serial` | IP35 | SGI PROM + chain loader | Onyx 350 serial: a file both ways |
| `fuel-audio` | IP35 | SGI PROM + chain loader | Fuel audio: playback and volume |
| `tezro-audio` | IP35 | SGI PROM + chain loader | Tezro audio: playback and volume |
| `origin350-audio` | IP35 | SGI PROM + chain loader | Origin 350 audio: playback and volume, DM8 |

## O2: ships if it passes, not fixed for this preview

A route whose rows pass ships, labelled with its limits. A failing row does not hold the preview: it goes into the known issues.

| Check | Family | Route | Feature it proves |
|---|---|---|---|
| `o2-blank-iso-setup` | O2 | bring-up firmware | blank-disk install from the SGI CD |
| `o2-iso-setup` | O2 | our PROM | install from the `--disk` CD |
| `o2-setup` | O2 | our PROM | unattended Setup, 8 bits |
| `o2-16-setup` | O2 | our PROM | unattended Setup, 16 bits |
| `o2-32-setup` | O2 | our PROM | unattended Setup, 32 bits |
| `o2-prom-desktop` | O2 | our PROM | desktop, R5000 |
| `o2-r10000-prom-desktop` | O2 | our PROM | desktop, R10000 |
| `o2-poweroff` | O2 | our PROM | shut down and power off |
| `o2-dump` | O2 | our PROM | crash dump |
| `o2-net-node` | O2 | our PROM | network: the adapter starts from the machine's own address |
| `o2-net` | O2 | our PROM | network: ping both ways |
| `o2-serial` | O2 | our PROM | serial: a file both ways |
| `o2-audio-install` | O2 | our PROM | audio: driver installed from its driver disk |
| `o2-audio` | O2 | our PROM | audio: playback, on `o2-audio-install`'s disk |
| `o2-gdi-scene-8` | O2 | our PROM | graphics: accelerated drawing, 8 bits |
| `o2-gdi-scene-16` | O2 | our PROM | graphics: accelerated drawing, 16 bits |
| `o2-gdi-scene-32` | O2 | our PROM | graphics: accelerated drawing, 32 bits |
| `o2-gl-scene` | O2 | our PROM | graphics: the OpenGL test scene |
| `o2-gl-tri` | O2 | our PROM | graphics: OpenGL triangles |
