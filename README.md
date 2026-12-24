# shoji

Windows NT 4.0 for MIPS, running on Silicon Graphics machines it was never made for.

SGI's machines start big-endian through SGI's own PROM. NT for MIPS wants a little-endian processor, Microsoft's ARC firmware interface and
a hardware abstraction layer (HAL) for the machine. shoji supplies the missing parts: the HALs, the drivers, the firmware that presents the
ARC interface, and `sgimkiso`, a tool that turns your own Microsoft NT 4.0 MIPS CD into an install CD for an SGI machine family.

This is a tech preview. **Everything has run only in emulators**: QEMU for the O2, the Origin 200, Origin 2000 and the Origin 300 family, and
the iris emulator for the Indy. Nothing has been run on a real SGI machine, and no result here says how a real one behaves. Several machines
reach the desktop and still have gaps you will meet. Read [the known issues](docs/release/known-issues.md) before you start.

## What you need

- A Windows NT 4.0 Workstation for MIPS CD image. The supported build is the final one: version 4.0.1381, with Service Pack 1. Other builds
  get a warning. No Microsoft file is in this repository or in a release.
- An emulator. The O2, Origin 200 and 2000 and the Origin 300 family run on a release of QEMU's `sgi-origami` branch. The Indy runs on iris,
  and upstream iris lacks the little-endian Indy and the NT fixes we depend on, so the release carries an iris build made from our branches.
  The O2 needs a QEMU with the flash fix that the release names.
- For the routes that start from SGI's PROM, or that rebuild it, your own SGI PROM image. The release holds none.
- Linux on x86-64 to run `sgimkiso` and the tools in the release.

## What works

One archive of the release serves one family of machines. Each row names the automated check behind the claim, a boot test in
`tools/bootcheck/checks`. [claims.toml](docs/release/claims.toml) says which document records each run, and
[the feature table](docs/release/features.md) has the finer detail, machine by machine. "Route" is how the machine's firmware reaches NT's
loader; the install guides explain the three routes.

### Indy

<!-- claims:ip22 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Indy | Installs NT from the SGI CD onto a blank disk, answered by hand, from devarc's flash, which holds nothing of SGI's | devarc flash | `indy-blank-iso-setup` | passed on 2026-12-23 as `indy-rom-blank-iso-setup`; 39 of 39 install assertions; the video lights an emulator only |
| Indy | Starts the installed system to the desktop from devarc's flash | devarc flash | `indy-le-prom-desktop` | passed on 2026-12-23 as `indy-rom-desktop`; the video lights an emulator only |
| Indy | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop at 1280 x 1024 | rebuilt PROM | `indy-blank-iso-setup` | passed twice on 2026-12-22; 18 of 18 install assertions |
| Indigo2 with Newport (not in this release) | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop at 1280 x 1024 | rebuilt PROM | `indigo2-newport-blank-iso-setup` | passed twice on 2026-12-22; 18 of 18 install assertions |
| Indigo2 with Express (not in this release) | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop at 1280 x 1024; our PROM stages the board's console files from the flash | rebuilt PROM | `indigo2-express-blank-iso-setup` | passed twice on 2026-12-22; 18 of 18 install assertions |
| Indigo2 with IMPACT (not in this release) | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop at 1280 x 1024; emulator only, a real board may stay dark | rebuilt PROM | `indigo2-impact-blank-iso-setup` | passed on 2026-12-22; 39 of 39 install assertions |
| Indy | Installs unattended from the SGI CD and a prepared disk | rebuilt PROM | `indy-iso-setup` | passed 2026-12-21; 19 of 19 install assertions; the run's launcher timed out afterwards and the recorded run was verified offline |
| Indy | Starts the installed system to the desktop from cold power-on | rebuilt PROM | `indy-le-prom-desktop` | passed 2026-12-19 |
| Indy | Restarts from Start, Shut Down, Restart | rebuilt PROM | `indy-restart` | passed 2026-12-19 |
| Indy | Answers ping through the Seeq Ethernet driver | rebuilt PROM | `indy-net` | passed 2026-12-19; ten of ten replies |
| Indy | Writes a crash dump after a STOP and restarts | rebuilt PROM | `indy-dump` | passed 2026-12-19 |
<!-- /claims -->

### O2

<!-- claims:ip32 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| O2 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `o2-blank-iso-setup` | passed 2026-12-21 and again 2026-12-22; 12 of 12 install assertions |
| O2 | Installs unattended from the SGI CD and a prepared disk | rebuilt PROM | `o2-iso-setup` | passed 2026-12-21 |
| O2 | Starts the installed system to the desktop on the R5000 module | rebuilt PROM | `o2-prom-desktop` | passed 2026-12-19 |
| O2 | Starts the installed system to the desktop on the R10000 module | rebuilt PROM | `o2-r10000-prom-desktop` | passed 2026-12-19 |
| O2 | Answers ping through the MACE Ethernet driver | rebuilt PROM | `o2-net-node` | passed 2026-12-19 |
| O2 | Shuts down and powers off | rebuilt PROM | `o2-poweroff` | passed 2026-12-19 |
<!-- /claims -->

### Origin 200 and Origin 2000

<!-- claims:ip27 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Origin 200 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `origin200-blank-iso-setup` | passed 2026-12-21; 21 of 21 install assertions; the display is a VGA card in the emulator |
| Origin 200 | Installs unattended from the SGI CD and a prepared disk, with one processor | bring-up firmware | `origin200-iso-setup` | passed 2026-12-21 |
| Origin 200 | Installs unattended with two processors | bring-up firmware | `origin200-mp-iso-setup` | passed 2026-12-21 |
| Origin 2000 | Installs unattended with one node | bring-up firmware | `origin2000-iso-setup` | passed 2026-12-21 |
| Origin 2000 | Installs unattended with two nodes | bring-up firmware | `origin2000-mp2-iso-setup` | passed 2026-12-21 |
| Origin 200 | Starts the installed system to the desktop, one processor | stock PROM and chain loader | `origin200-prom-desktop` | passed 2026-12-19 |
| Origin 2000 | Starts the installed system to the desktop, one node | stock PROM and chain loader | `origin2000-prom-desktop` | passed 2026-12-19 |
| Origin 200 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin200-le-prom-desktop` | passed in one run on 2026-12-20 |
| Origin 2000 with IMPACT | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `origin2000-impact-blank-iso-setup` | passed twice on 2026-12-22; 21 of 21 install assertions |
| Onyx2 (Origin 2000 with graphics boards) | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `onyx2-blank-iso-setup` | passed twice on 2026-12-22; 21 of 21 install assertions |
| Origin 200 with RAD4 | Installs NT from the SGI CD onto a blank disk with no VGA card, so our RAD4 driver is the only display, and reaches the desktop at 1280 x 1024 | bring-up firmware | `rad4-blank-iso-setup` | passed twice on 2026-12-22 once the family CD gave the board its default display settings; 21 of 21 install assertions |
| Origin 200 with the PCI Digital Audio Board | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `origin200-audio` | playback and volume passed 2026-12-22; recording failed |
| Origin 2000 | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `origin2000-audio` | playback and volume passed 2026-12-22; recording failed |
<!-- /claims -->

### Origin 300, Fuel, Origin 350, Tezro and Onyx 350

<!-- claims:ip35 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Origin 300 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `origin300-blank-iso-setup` | passed 2026-12-23 with USB input; 45 of 45 install assertions |
| Origin 300 | Installs unattended from the SGI CD and a prepared disk | bring-up firmware | `origin300-iso-setup` | passed 2026-12-23 |
| Fuel | Installs unattended | bring-up firmware | `fuel-iso-setup` | passed 2026-12-21 |
| Origin 350 | Installs unattended | bring-up firmware | `origin350-iso-setup` | passed 2026-12-21 |
| Tezro | Installs unattended | bring-up firmware | `tezro-iso-setup` | passed 2026-12-21 |
| Onyx 350 | Installs unattended | bring-up firmware | `onyx350-iso-setup` | passed 2026-12-21 |
| Origin 300 | Installs through SGI's PROM and the chain loader | stock PROM and chain loader | `origin300-prom-setup` | passed 2026-12-20 |
| Origin 300 | Starts the installed system to the desktop, two processors | stock PROM and chain loader | `origin300-prom-desktop` | passed 2026-12-19 |
| Fuel | Starts the installed system to the desktop | stock PROM and chain loader | `fuel-prom-desktop` | passed 2026-12-19 |
| Origin 350 | Starts the installed system to the desktop | stock PROM and chain loader | `origin350-prom-desktop` | passed 2026-12-19 |
| Tezro | Starts the installed system to the desktop | stock PROM and chain loader | `tezro-prom-desktop` | passed 2026-12-19 |
| Origin 300 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin300-le-prom-desktop` | passed in one run on 2026-12-20 |
| Fuel | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `fuel-le-prom-desktop` | passed in one run on 2026-12-20 |
| Origin 350 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin350-le-prom-desktop` | passed in one run on 2026-12-20 |
| Tezro | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `tezro-le-prom-desktop` | passed in one run on 2026-12-20 |
| Onyx 350 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `onyx350-le-prom-desktop` | passed in one run on 2026-12-20 |
| Fuel with VPro | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `fuel-vpro-blank-iso-setup` | passed twice on 2026-12-22; 18 of 18 install assertions |
| Origin 300 | Keeps a boot variable that NT sets (TimeZone) through a power cycle, in the PROM's own NVRAM rows | stock PROM and chain loader | `origin300-store` | passed 2026-12-22; it failed on the code before the change |
| Fuel with a DM8 | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `fuel-audio` | passed 2026-12-22 |
| Tezro | Plays sound, with volume control, on the uniprocessor kernel | stock PROM and chain loader | `tezro-audio` | passed 2026-12-22 on its second run; the first stalled before NT |
| Origin 300 with a DM8 (not a configuration SGI lists) | Plays sound, with volume control, through the driver the family CD installed | bring-up firmware | `origin300-audio` | passed 2026-12-22; failed 2026-12-23 with USB input: the volume playback's recording came out 5136 frames short |
<!-- /claims -->

The Octane and Octane2 (IP30) are not part of this preview: they have an install CD set and no passing Setup run. The Indigo2 is not documented
here either. It uses the Indy's HAL and drivers, and its Setup has passed from a prepared disk and, with a Newport or an Express board, from a blank one (the rows above). Its IMPACT board does not run.

## Quick start

1. Download the archive for your family, `shoji-VERSION-ip22.tar.gz` (Indy), `-ip32` (O2), `-ip27` (Origin 200 and 2000) or `-ip35` (Origin 300
   family), and `SHA256SUMS`. Check it: `sha256sum -c --ignore-missing SHA256SUMS`.
2. Unpack it and read the `README.md` inside. It is the install guide for that family, the same text as in this repository:
   [Indy](docs/release/install-ip22.md), [O2](docs/release/install-ip32.md), [Origin 200 and 2000](docs/release/install-ip27.md),
   [Origin 300 family](docs/release/install-ip35.md).
3. Make the install CD from your NT CD: `bin/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers built -o ip35.iso`.
4. Pick a firmware route from the guide, start the emulator with an empty disk and the CD, and run Setup.

The emulator command lines in the guides are the ones our test harness uses, with its scripting removed. They have not been typed in by hand, so
expect to adjust them.

## Licence

BSD 3-Clause. One [LICENSE](LICENSE) file covers the repository. Third-party code in the drivers keeps its own notice, and every release archive
carries those notices in `NOTICES`: the OpenBSD `bge` driver adapted for the Broadcom Ethernet driver, the QLogic ISP12160 firmware inside
`ql12160.sys`, and the Adaptec AIC-7880 sequencer code.

## For developers

[docs/development.md](docs/development.md) has the repository layout and how to build and check it. [docs/NOW.md](docs/NOW.md) says where the work stands.
