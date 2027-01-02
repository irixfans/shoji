# windy notebook

Indy and Indigo2 (IP22/IP24) on iris: HAL, devarc and boot work.

## 2026-12-27, the Express checks start from the little-endian PROM

- **All six passed, one run each, iris `2311cb13d`:** `indigo2-express-setup`, `-desktop`, `-gdi`, `-gl-scene`, `-stop`, `-poweroff`. The board's console files ride in the flash and the PROM stages them: [log](windy/indigo2-express-20261227.boot.txt), screenshots of the [desktop](windy/indigo2-express-desktop-20261227.png) and the [OpenGL scene](windy/indigo2-express-gl-scene-20261227.png).
- **Only `boot` had refused them.** The PROM, the flash packer and the Setup check already handled the files.
- **Seen, not explained:** the OpenGL scene's screenshot has a white bar above the taskbar clock, outside every hashed crop.

## 2026-12-27, the switch to IRIX and back passes, on a private iris

- **All four switch checks passed, one run each:** `indy-os-type`, `indigo2-os-type`, `indy-return`, `indigo2-return`. The iris was `2311cb13d` plus two fixes that the bench iris does not have (`../status/iris-dependencies.md` findings 1 and 6). IRIX reached its console login: [log](windy/indy-return-20261227.boot.txt). The NT desktop after the switch the other way: [screenshot](windy/indy-os-type-desktop-20261227.png).
- **Failed first, on the bench's `2311cb13d`:** both `os-type` checks stopped after the switch text, and both `return` checks ended in noise after `Running power-on diagnostics...`.
- **Failed with the restart fix alone:** both `return` checks, the same way. A power-on switch from the little-endian PROM to IRIX, with no NT, failed too, and a cold big-endian start reached the login. CP0 and memory controller registers matched between the two; iris's physical memory map did not: the low alias was gone.
- **A first `indy-return` ok was not one.** IRIX reached the login after 23 `XFS internal error` alerts. iris keeps a CHD disk's writes beside its path and reuses them, so every IRIX boot had shared one dirty filesystem. Each run now has its own, and both `return` checks fail on a kernel alert.

## 2026-12-28, the switch to IRIX and back passes on the release's iris

- **All four passed, one run each:** `indy-os-type`, `indigo2-os-type`, `indy-return`, `indigo2-return`, shoji `97c2dfbe6` on iris `v2026.12.28` as the release build made it. IRIX reached its console login: [log](windy/indy-return-20261228.boot.txt). The NT desktop after the switch the other way: [screenshot](windy/indy-os-type-desktop-20261228.png).
- **Failed first, on iris `indy/nt` `fa6b8c3ad`:** both `os-type` checks took a data bus error in the little-endian PROM's EEPROM read after the restart (`Cause 0000001c`). Both `return` checks passed.
- **Why:** that branch ends the run batch on a change of byte order only without `lightning`, which the release builds with. A unit test under `lightning` fetched an instruction in the old order. `v2026.12.28` takes the cold reset only in the new order's interpreter and needed no fix.

## 2026-12-28, serial passes on the release's iris

- `indy-serial` and `indigo2-serial` passed, one run each, on shoji `97c2dfbe6` and iris `v2026.12.28` as the release build made it. Until now they had run on `2311cb13d` only. Indy [log](windy/indy-serial-20261228.boot.txt), [screenshot](windy/indy-serial-desktop-20261228.png).

## 2026-12-12, the little-endian PROM sets up Newport's video

- **A cold power-on now shows NT's desktop on iris's screen.** The PROM brings Newport up itself (`ip22/prom/src/newport.rs`, steps traced from the IP24 5.3 Rev B10 image in the newport repository's `platforms/newport/prom-bringup.md`), with the timing records copied out of the user's own IP24 image by `mkflash.py`. On iris `indy/nt` 2311cb13d (features tlbvmap) with 128 + 128 MiB banks it printed `Newport: monitor ID 10, 1280 x 1024 at 60 Hz, 24 planes`, the CI screenshot worked (before, "the display has no video mode yet") and NT reached the logon dialog and the desktop. The desktop differs from the stock-route reference in 11,556 of 1,310,720 pixels (the clock, the Welcome box's active title bar and a focus border). Console: [indy-le-prom-cold-newport-20261212.boot.txt](windy/indy-le-prom-cold-newport-20261212.boot.txt); screenshots: [logon dialog](windy/indy-le-prom-cold-logon-dialog-20261212.png), [desktop](windy/indy-le-prom-cold-desktop-20261212.png). Driven by hand (monitor `ps2` keys), not by `indy-le-prom-desktop`; see below.
- **`indy-le-prom-desktop` did not run.** It boots the disk `indy-setup` keeps, and `indy-setup` did not finish here. On an iris built with `ci_clock` (the instruction-counting clock the PROM comparison scenarios use) it ended without `FACTS.TXT` twice, with 420 s added after the desktop the second time; the cause is not known, and whether `ci_clock` is it was not tested. On an iris without `ci_clock` (the HAL's counter line was sane, 75009849 Hz) Setup's last restart stopped making progress after `1 System Processor [254 MB Memory]` for over an hour (the log stayed at 11,377 bytes; the screen still showed the Setup finish dialog). Someone else's `indy-setup` on main's iris stopped at the same line with a log of the same length, so the cause is likely not this change; it was not investigated. The host load average was 180 to 240.
- **Not verified.** Hardware: iris answers the display bus as "first byte in bits 31:24", the page leaves a little-endian CPU's lanes unknown. A flat-panel board is not detected (its probes are not decoded), and a monitor that gives another ID.

## 2026-11-29, indy-prom-desktop passes on main

- `indy-prom-desktop` passed once on main 5b89ad62, with iris `indy/nt` 2311cb13d (release build) and the Jazz-made install: `bootcheck: indy-prom-desktop: ok`, exit 0, run through `tools/bootslot/bootslot`. Log: [indy-prom-desktop-main-2311cb13d-20261129.boot.txt](windy/indy-prom-desktop-main-2311cb13d-20261129.boot.txt). Screens: [desktop](windy/indy-prom-desktop-main-desktop-20261129.png), [winmsd system page](windy/indy-prom-desktop-main-winmsd-system-20261129.png).

## 2026-11-29, two Setup checks and the O2 driver land on main

Two of the three Setup branches in the entry below are on `main`; none has booted. The Indy refresh is still open.

- **O2 Setup installs `crime.dll`, on `main` as `f9fee43d`.** `tools/build check` ran through bootslot with all steps ok (`hals-x86` skipped, the wdk71 kits are missing), `test_bootcheck` passed 89 tests and `tools/ntdisk` passed 12. `txtsetup.oem` names `crime` on `main`. Not booted.
- **`origin300-setup` is on `main` as `cd4d0ebb` and `89f2ab9c`.** `tools/build check` ran all steps ok on the base before the last rebase, `tools/build hals` ok, `test_bootcheck` 89. Not booted.
- **Indy disk refresh (branch `land-setup-disk-foundation`, `9e5503e1`) is not on `main`.** `tools/build check` passed on base `3d824e45`. After the final rebase only the bootcheck and ntsetup unit tests were rerun, and both pass. The full check was not rerun on the final tree.

## 2026-11-29, Setup branches not yet on main

Three Setup branches were open or pushed. The Origin 300 check and the O2 entry have since landed on `main`; the Indy refresh has not, and none has booted, so these are states, not results. The design is [setup-media-and-disks](../designs/setup-media-and-disks.md).

- **Indy disk refresh runs in the toolchain image (branch `land-pkgA`, three commits).** The refresh now runs as `ctr python3 /src/tools/ntsetup/refresh`, so the host needs no mtools. A failed attribute change or restore exits, and setup_disk fails when an input or the CD is missing instead of stamping a partial set. `REF=1` is refused for the two Indy desktop checks, since the stock-driver swap no longer applies. `test_refresh` (8) and `test_bootcheck` (80) pass at each commit on the host. Not run: the `ctr` refresh path and a first kept-disk build. The winmsd crop hashes in `indy-desktop.toml` and `indy-prom-desktop.toml` are unproven until a boot.
- **O2 Setup installs the `crime` display driver (`land-C`, 7b7ddd08).** `ip32/setup` adds a `crime` OEM display entry, service `crime` started, `Jazzg364` disabled. Read-through only, and `test_bootcheck` (74) passes. No boot.
- **Origin 300 Setup check (on `main`, rebased from `d-setup` 8e8a46c6).** Adds `origin300-setup`. The ip35 HAL and devarc builds pass in the toolchain and kits images, `check-hal` passes on `hal.dll`, and the 116 ip35 HAL tests and 61 `arcfw` tests pass (60 on the branch's old base, one test added on `main` since). `origin300-setup.toml` parses under `bootcheck verify` and `proof`, and `test_bootcheck` passes (89 on the rebased `main`). The rebase onto `main` took `main`'s `tools/bootcheck/boot` and re-applied the branch's Origin 300 lines on its RAD4 card variables. Not booted.

`tools/check-banned-words` and the `tools/ntsetup` host test are not in this checkout, so the banned-word check was a manual grep.

## 2026-11-28, the Indy's volume through the mixer API

- **`indy-audio` sets the master volume through `sgimix.dll` and the dump of what HAL2's codec read shows the second pass at 0.75 and 0.375, with the first pass still frame-for-frame equal to the source.**
  shoji `main` `95825113` plus the mixer change and the HAL2 software volume; iris a release build of the branch this tree's stub boots (commit not recorded; `indy/nt` `2311cb13d` stopped at MEMCFG as the 2026-11-27 entry says), host load average about 190, one run (`indy-audio`, exit 0, 9 min 52 s). The driver used to write the 8-bit volume registers, which iris's dump does not see (it records before its own volume); the scale of the registers is unknown, so `hal2.sys` now leaves them at `0xff` and scales each sample as it writes the ring ([crate README](../../crates/hal2/README.md)). After the first pass `audiotool mix 49152 24576` (see the [octane notebook](octane.md)) and the second pass: first pass **all 96,000 source frames equal, gain 1.0000**, second pass **gain 1.0000 of 0.7500 on the left and 1.0001 of 0.3750 on the right**, residuals 4.9e-05 and 9.3e-05, over 93,360 frames each.
  Not run: `sndvol32` (the Indy check does not take its screen), the Indigo2, hardware. The register scale and the ring layout stay unknown for the chip.
  Boot log: [indy-audio-volume-20261128.boot.txt](windy/indy-audio-volume-20261128.boot.txt).

## 2026-11-28

- **Setup on the Indy installs `newport.sys` and our display driver `newport.dll` as an OEM display entry, and the installed system runs them: `indy-setup` passes three times with `checkdisplay` reading the kept disk.**
  shoji `main` `c34a0252` (runs 1 and 2) and `b050098a` (run 3, the rebased commit) plus this change (`ip22/setup/txtsetup.oem`, `winnt.sif`, `tools/ntsetup/checkdisplay`, the check's keep-disk step); iris `indy/nt` `2311cb13d` (the `indy-setup-iris` release build, a worktree at that commit); the NT 4.0 MIPS CD; host load average 160 to 180, the two runs side by side (about 16 minutes each from the start of the devarc build to the kept disk). `tools/build check` and `tools/build images` ("all steps ok" each) ran on both trees. Before: the installed system ran the CD's `framebuf.dll` under the stand-in service `Jazzg364` (`newport.sys` under the CD's `jazzg364.sys` name), as the entry below says.
  | Check | Result on iris `indy/nt` `2311cb13d` |
  |---|---|
  | `indy-setup` | passed, 3 of 3 ([run 1](windy/indy-setup-oemdisplay-run1-20261128.boot.txt), [run 2](windy/indy-setup-oemdisplay-run2-20261128.boot.txt), [run 3](windy/indy-setup-oemdisplay-run3-20261128.boot.txt)); the verdict of each ends with `checkdisplay: newport.sys and newport.dll installed and in use` |
  | `checkdisplay` on its own, three damaged copies of the kept disk | each fails with its own message: `newport.dll` deleted ("is not on D:"), `newport` Start set to 3 ("does not start at system start"), `Jazzg364` Start set back to 1 ("the stand-in service Jazzg364 is not disabled") |
  What Setup installs now, read from the kept disk's SYSTEM hive and file system: `system32\newport.dll` and `system32\drivers\newport.sys`; service `newport` (type 1, Start 1, group Video, ImagePath `system32\drivers\newport.sys`); `newport\Device0` with `InstalledDisplayDrivers` = `newport` (REG_MULTI_SZ) and `VgaCompatible` 0; and `Jazzg364` (the stand-in) with Start 4: it was Start 1 on the disk after text mode, so GUI mode or the boots after it set it. The logon dialog, the desktop and the proof screens hash as the `framebuf.dll` ones did, so the picture is unchanged ([install done](windy/indy-setup-oemdisplay-run1-install-done-20261128.png), [logon](windy/indy-setup-oemdisplay-run1-logon-dialog-20261128.png), [desktop](windy/indy-setup-oemdisplay-run1-desktop-20261128.png), [System Properties](windy/indy-setup-oemdisplay-run1-sysdm-20261128.png), [winmsd System](windy/indy-setup-oemdisplay-run1-winmsd-system-20261128.png)).
  ![Setup's closing dialog](windy/indy-setup-oemdisplay-run1-install-done-20261128.png) ![Logon Information](windy/indy-setup-oemdisplay-run1-logon-dialog-20261128.png)
  ![The first logged-in desktop, with the Welcome tip](windy/indy-setup-oemdisplay-run1-desktop-20261128.png) ![System Properties](windy/indy-setup-oemdisplay-run1-sysdm-20261128.png)
  ![winmsd System tab](windy/indy-setup-oemdisplay-run1-winmsd-system-20261128.png)
  **That the installed system runs `newport.dll`** rests on the registry and the file system, and on the first attempt below that stopped: with `InstalledDisplayDrivers` naming a DLL that is not there (or no `Device0` key at all), Win32 stops at `DISPLAY_DRIVER.DLL` (STOP c0000143), so a logon desktop with this name set means the DLL loaded. It was not seen drawing: `indy-gdi-scene` on a Setup-made disk (its register-store counters) is the runtime proof, and needs the desktop checks to boot such a disk, which is the next step.
  **How it works.** The loader still needs a display it can load, so the CD copy carries `newport.sys` as `JAZZG364.SYS` and the tree names the node `G364`. Once that driver is loaded, text mode honours `[DisplayDrivers] "SGI Newport (Indy)" = OEM` in `winnt.sif` against `[Display]`, `[Files.display.NEWPORT]` (`driver`, `dll`) and `[Config.NEWPORT]` in `txtsetup.oem`, copies the two files from `$OEM$\TEXTMODE` and makes the service. The `[Config]` lines are what write `Device0\InstalledDisplayDrivers`; text mode writes no `Device0` key itself. The OEM files are `newport.sys` and `newport.dll` next to `wd33c93.sys` and the HAL (`OEM_FILES` of the Indy's `indy-setup` in `tools/bootcheck/boot`).
  **Failed attempts, in the order they were made.**
  1. *GUI mode's own route, `[Display] InstallDriver = 1`, `InfFile`, `InfOption` in `winnt.sif`, with an `oemsetup.inf` in the display INF format of the CD's `display.inf`.* The strings are in `desk.cpl` (read from the CD's cabinet); its code (read from a disassembly, not run) builds the INF's path as `<source>\$OEM$\DISPLAY\<InfFile>` and picks the model whose description equals `InfOption` through SetupDi. With `InfFile` a full path Setup stops with "The drivers were not successfully pre-installed" ([screen](windy/indy-setup-gui-infdriver-error-20261128.png)). With the file name and the INF and files in `$OEM$\DISPLAY` the run passed every crop, but nothing was installed: the kept disk had service `newport` with Start 4, a `Device0` key, no `newport.dll` or `newport.sys` anywhere on D:, and `Jazzg364` still the display. With the files only under `$OEM$\$$\System32`, GUI mode asked for `newport.sys` on "SGI Indy support disk" in `$OEM$\DISPLAY` ([screen](windy/indy-setup-gui-infdriver-files-needed-20261128.png)) and waited. With `ConfigureAtLogon = 1` the first logon showed Display Properties and an invalid-resolution warning over the desktop. Why the unattended install leaves the service at Start 4 without copying files was not found; the route was dropped, not explained.
  2. *The text-mode entry without `[Config.NEWPORT]`.* Text mode copied both files and made the service, and the first boot after it stopped: STOP c0000143, "The required system file DISPLAY_DRIVER.DLL is bad or missing" ([screen](windy/indy-setup-oem-display-no-device0-stop-c0000143-20261128.png)). The kept disk had no `Device0` key for `newport`.
  3. *The same with the two `[Config]` lines:* passed.
  **Not shown.** The IOC3, MACE and RAD4 stages of this (the O2's `o2-setup` still installs the CD's `framebuf.dll`; the Origin checks use VGA); that the seven-character service name `newport` is safe in every case (the SCSI service `wd33c93` stopped the Indy with STOP 0x1E and the cause is unknown; the display service ran in all runs here); `newport.dll` drawing in a Setup-made system; more than three runs. Not run: the other Indy checks (this change touches only `indy-setup` and its tools; the desktop checks still use the Jazz-made disk and `bigdisk.sh`).
  **The kept disk.** `devarc/run-iris.py` takes `DEVARC_KEEP_DISK=1` and sends iris's `cow commit` after the script, so the Setup run leaves its installed disk in `media/disk.raw`; the commit took 20 to 30 seconds alone and outlasted a two-minute wait once with two runs and a build at once, so the launcher waits up to 15 minutes for iris's answer. A `cow commit` sent while a run was going stalled iris's screenshot socket in the one try that kept running (the run never reached its desktop), so nothing reads the disk before the script ends. The guest is not shut down first: the FAT volume is as a power cut left it.

- **`indy-setup` passes twice in a row: NT 4.0 Setup runs on the Indy from `setupldr` on the CD to the installed desktop, and System Properties and winmsd show `MIPS-R4400`, `SGI-IP22`, 262,144 KB and `Windy HAL (IP24 Indy)`.**
  shoji `main` `3a0dfead` (then `041eca4b`: its changes touch no Indy file, so only `indy-setup` and `indy-desktop` were rerun) plus the six `indy-dw-invariant` commits and the check, rebased onto it (the branch now lands on main); iris `indy/nt` `2311cb13d`, built in a worktree at that commit (release profile); the NT 4.0 MIPS CD for Setup; host load average 160 to 270. `tools/build images` passed ("all steps ok") on the `3a0dfead` tree and `tools/build check` on both ("all steps ok"); `images` was not rerun on `041eca4b`.
  | Check | Result on iris `indy/nt` |
  |---|---|
  | `indy-setup` | passed, 2 of 2 in a row on `3a0dfead` (logs [run 1](windy/indy-setup-run1-20261128.boot.txt), [run 2](windy/indy-setup-run2-20261128.boot.txt)), and a third time on the tree as pushed, rebased on `041eca4b` ([run 3](windy/indy-setup-run3-20261128.boot.txt)); each 12 to 14 minutes from the start of the check; the other Indy checks ran beside them |
  | `indy-desktop` | passed, one run on `3a0dfead` ([log](windy/indy-desktop-indy-nt-20261128.boot.txt)), and again on `041eca4b` (no log kept) |
  | `indy-restart` | passed, one run ([log](windy/indy-restart-indy-nt-20261128.boot.txt)) |
  | `indy-gdi-scene` | passed, one run ([log](windy/indy-gdi-scene-indy-nt-20261128.boot.txt)) |
  | `indy-gl-scene` | passed, one run ([log](windy/indy-gl-scene-indy-nt-20261128.boot.txt)) |
  | `indy-audio` | passed, one run, with `bootcheck audio-dump` ([log](windy/indy-audio-indy-nt-20261128.boot.txt)) |
  | `indy-prom-desktop` | passed, one run ([log](windy/indy-prom-desktop-indy-nt-20261128.boot.txt)) |
  | `indy-stop` | passed, one run ([log](windy/indy-stop-indy-nt-20261128.boot.txt)) |
  The two Setup consoles differ only in the clock calibration the HAL prints at each boot (Count 75,012,250, 75,012,149 and 75,012,250 Hz in run 1, 75,009,899, 75,010,800 and 75,010,150 in run 2) and in one text-mode progress line. The screens: Setup's closing dialog, the Logon Information dialog, System Properties and winmsd's System tab.
  ![Setup's closing dialog](windy/indy-setup-run2-install-done-20261128.png) ![Logon Information](windy/indy-setup-run1-logon-dialog-20261128.png)
  ![The first logged-in desktop, with the Welcome tip](windy/indy-setup-run2-desktop-20261128.png) ![System Properties](windy/indy-setup-run2-sysdm-20261128.png)
  ![winmsd System tab](windy/indy-setup-run2-winmsd-system-20261128.png)
  **What changed since the 2026-11-27 passes.** Nothing in the Indy's HAL or drivers: the check came from `indy-dw-invariant`, which needed rebasing over the merge of `ntarc` into `devarc` (the check builds `devarc/build.sh ip22`, passes `DEVARC_OUT` and `DEVARC_RAM=0` to `windy/run-iris.sh`, and its first marker is devarc's banner, `devarc: bring-up and diagnostics firmware`, as the other Setup checks have it) and over the layer change that sets the MC's LITTLE bit first (now in `devarc/src/ip22.rs`, with the `mc` crate added to `devarc`'s dependencies). The Setup check's `newport.sys` is the current one (`58cd988b`), which maps a shadow frame buffer for Setup's text mode, so there is no `SETUP_DISPLAY_SYS`. The earlier hang at the restart after the closing dialog (one of five runs on 2026-11-27, never diagnosed) did not recur in these two runs; two runs say nothing about its rate.
  **A failed first attempt: a stale iris binary.** The binary already in the `indy-nt` target directory was not built from `2311cb13d`: it stopped at "unknown field `prom_patch`" in its configuration parser, which the branch's source has. It was rebuilt from a fresh worktree at the commit before any check was run; the first Setup run on it passed. Which commit the old binary was built from is not known.
  **What the Indy checks need now.** The branch's stub stores for doubleword-invariant memory, so on main every Indy check needs iris `indy/nt`; main's old iris (`spike/indy-ps2-tab`) cannot start it (empty serial console for 15 minutes on 2026-11-27). `docs/running.md` says so.
  **Not shown:** the checks on iris's upstream main, any Indy hardware, the Indigo2 checks on this tree (they are on main now, not yet run there), the checks run once each beyond `indy-setup`, Setup under `newport.dll` (the installed system runs the CD's `framebuf.dll`), and more than two Setup runs.

## 2026-11-27

- **NT 4.0 plays sound on the Indy: `hal2.sys` plays NT's own logon sound and a test WAV through winmm, `mmdrv.dll` and HAL2, and `indy-audio` finds all 96,000 source frames equal in what iris's codec read.**
  shoji `main` `4b57abc2` plus this change; iris `spike/indy-ps2-tab` `5919f98f4` (built binary, loop profile; the iris the other Indy checks run on); host load average about 300; two runs (`indy-audio`, exit 0 both: the first is logged below, the second used the HAL and `hal2.sys` built from the final tree and read 96,163 frames at 48 kHz with the same 96,000 equal). `indy-desktop` with the same HAL passed once (proof stage included). The driver is [`hal2`](../../drivers/hal2/README.md) over [`hal2`](../../crates/hal2/README.md); the NT sound path it follows is in [the research note](../research/nt4-mips-sound-path.md), and the chip facts are chips `devices/hal2` (`acee8eb5`). After logon the Run box starts `mplay32 /play /close d:/tone.wav` (2 s, 48 kHz, 16-bit stereo: silence, a click of eight full-scale frames, then 1 kHz on the left and 2 kHz on the right at half scale, the `o2-audio` file).
  iris needed no change for the capture: `IRIS_AUDIO_DUMP=FILE` records every burst the codec reads, as a rate, a frame count and s16 pairs, before volume and conversion, and works with `[audio] host = "null"`. The launcher's configuration had `no_audio = true`, which leaves HAL2 out of the machine, so `devarc/run-iris.py` now takes `DEVARC_AUDIO=FILE`.
  Result (`bootcheck audio-dump`, [log](windy/indy-audio-20261127.boot.txt)): the click starts at dump frame 2400.000 and **every one of the source's 96,000 frames is in the dump, equal, where the click puts it** (gain 1.0000 on both channels, residual 1.5e-05 of the amplitude, 1.00000 of the power at each channel's own frequency). The dump holds 96,144 frames at 48 kHz, the firmware's chime (92,150 frames at 44.1 kHz) and NT's logon sound (219,986 frames at 22.05 kHz, through the same driver, 8-bit stereo from the look of it: every sample a multiple of 256 and a smooth envelope over ten seconds). The desktop shows the Start button as `indy-desktop` has it.
  ![The desktop after mplay32](windy/indy-audio-desktop-20261127.png)
  What was tried first, in order:
  - The first build connected the HPC3's DMA interrupt (INT3 local 1 bit 4, vector `0x2c`) and pumped the ring from it. Its descriptors carried no interrupt bit and iris raises none for a PBUS channel, so the ring played its first 8,192 frames over and over (the dump repeats with a period of exactly 8,192 frames, equality 1.0) while NT's logon sound looped. The driver now polls from a 10 ms timer, as the shipped IRIX driver does (chips: it clears the interrupt bit in every descriptor it builds), and the HAL is unchanged.
  - A console line from the driver when the stream closed (the check's end marker) went through `HalDisplayString`, and the screen afterwards had no taskbar or icons: the desktop shot failed its Start-button crop. Inferred cause: the HAL's text routine calls `newport.sys`'s reset hook, which stops the refresher. The driver prints nothing after start-up and the run waits a fixed minute after `mplay32` starts.
  - `mplay32` started from the Run key at logon played nothing: the dump has no 48 kHz frames, only the logon sound, which holds the device (our `IRP_MJ_CREATE` refuses a second writer, as a one-DAC chip should) for ten seconds. Not confirmed with the error `mplay32` would show; the Run box after the desktop works.
  - iris `indy/nt` `2311cb13d` with this tree's stub stopped at "MEMCFG, then the PROM's flip to little-endian" for over four minutes. Main's iris is the one that boots this tree's stub, so the check ran on it; `indy/nt` needs the `indy-dw-invariant` stub (the next entry) and was not run with the driver.
  - The packed build (`HAL2_FEATURES=packed`: Linux's four-byte frames with its `cfgdma` word) fails on iris, as expected from its code: no click in the dump (48,141 frames at 48 kHz, peak 224). iris reads a PBUS channel configured as an 8-bit device one byte a word, so it cannot play that layout. This says nothing about the chip.
  Unknown for the chip, and decided by neither run: which ring layout goes with which `cfgdma` word, the byte order from a little-endian CPU (the channel's bit is set, HAL2's `dma_end` is not) and the volume registers' scale. The pass is the driver and iris agreeing on the specification's word with the word-per-sample layout. [Audio design](../designs/audio.md#5-hal2-the-indy-and-indigo2) lists the asks for iris.
  Boot log: [indy-audio-20261127.boot.txt](windy/indy-audio-20261127.boot.txt). Screenshot: [desktop](windy/indy-audio-desktop-20261127.png).

- **`indy-gdi-scene` follows the program now (5 of 5 on main's iris, 3 of 3 on iris `indy/nt`), and `newport.sys` maps a shadow frame buffer again, so `indy-setup` passes with the current miniport and no `SETUP_DISPLAY_SYS`.**
  Main `64c9a687` plus `tools/bootcheck: make indy-gdi-scene wait for the host's screenshots` (`22f4ffba`) and `newport.sys: map a shadow frame buffer for clients that ask for one` (`58cd988b`); iris `spike/indy-ps2-tab` `5919f98f4` and iris `indy/nt` `2311cb13d` (built binaries, loop profile), the Jazz-made install, host load average 100 to 140 while the runs went.
  | Check | Result |
  |---|---|
  | `indy-gdi-scene`, iris `spike/indy-ps2-tab` (main's) | passed 5 of 5 ([log of the fifth](windy/indy-gdi-scene-ack-20261127.boot.txt)); before: 1 of 4 |
  | `indy-gdi-scene`, iris `indy/nt` | passed 3 of 3 (from the `indy-dw-invariant` tree, whose stub that iris needs); before: 0 of 3 |
  | `indy-desktop`, iris `spike/indy-ps2-tab` | passed, one run |
  | `indy-setup`, iris `indy/nt`, `indy-dw-invariant` rebased on the two commits, no `SETUP_DISPLAY_SYS` | passed, one run ([log](windy/indy-nt-indy-setup-shadow-20261127.boot.txt)), proof screens included |
  **The race.** Both pointer bars and the white bar stay on the screen, so a host that polled late still matched them and saved a screen a whole step of `gdiscene.exe` after the one it was waiting for. Now the Indy check starts the program with `ack` (`RUN_ARGS` in `bigdisk.sh` puts it in the Run key): after the white bar and after each pointer bar the program waits until Ctrl is down or was pressed since its last `GetAsyncKeyState` call, and the check's script presses Ctrl (the monitor's existing `ps2 key ctrl down`/`up`, now a `ctrl` key name in `run-iris.py`) after it has saved that screen. The program gives up after ten minutes. Without `ack` the sleeps stay, which is how the three O2 checks run it (not rerun here: nothing on their path changed but `bigdisk.sh`'s empty `RUN_ARGS` and the program's argument test).
  **A failed attempt: the first `indy/nt` batch ran from main's tree.** Main's stub stores for doubleword-invariant memory and cannot start on that iris, so the guest printed nothing for the 15 minutes before the run was killed (empty serial log, no screen past the PROM). The three passes above run from the branch tree.
  **Setup.** The miniport's request log (a throwaway `HalDisplayString` line per request, never committed: [log](windy/indy-nt-setup-map-video-trace-20261127.boot.txt)) ends in `0x230458` with an input of 4 bytes and an output of 16, answered `ERROR_INVALID_FUNCTION`. That is `IOCTL_VIDEO_MAP_VIDEO_MEMORY` (a `VIDEO_MEMORY` in, a `VIDEO_MEMORY_INFORMATION` out), which the video port reports as `STATUS_NOT_IMPLEMENTED` (`0xc0000002`). It settles the request the entry below called inferred. Setup's text mode and the stock `framebuf.dll` draw into the frame buffer that call maps, and Newport has none, so the miniport gets back the shadow and refresher it lost when `newport.dll` took over drawing: the memory the firmware reserved, mapped on that request, with the 33 ms timer started by it and by nothing else (a desktop under `newport.dll` is never overdrawn from a blank shadow). The refresher is the old code in `newport::refresh`, with the host pixel taken through the lane rule the mode set found; the installed system still runs under the stock `framebuf.dll`, as with the older miniport. Not shown: the refresher's cost on hardware, and the installed system's desktop under `newport.dll` (its Setup route installs the CD's `framebuf.dll`).
- **Indy Setup (`indy-setup`) now runs to the installed desktop on iris `indy/nt` `2311cb13d`, and every Indy and Indigo2 check passes on it except `indy-gdi-scene`, whose screens the host takes too late; it fails on the iris main uses too.**
  iris `indy/nt` `2311cb13d` (14 commits on upstream `4245b40e2`, built from a `git archive` export, loop profile), shoji `indy-dw-invariant` `f91d91c1` and `indigo2` `a36100a1` (rebased on main `05f9fa32`; the runs below were on the same commits cut on main `a44ef4d0`, and the HAL is `imgcmp`-identical to main's), the Jazz-made install for the desktop checks and the NT 4.0 MIPS CD for Setup, host load average 250 to 350 (up to six guests at once). `tools/build check` passed on the `indigo2` tree ("all steps ok"); not run: `tools/build images` (no HAL or driver source changed).
  | Check | iris `indy/nt` `2311cb13d` | iris `spike/indy-ps2-tab` (main's) |
  |---|---|---|
  | `indy-desktop` | passed | passed (main `a44ef4d0`) |
  | `indy-restart` | passed | not run |
  | `indy-prom-desktop` | passed (CPUCTRL0 line `LITTLE 1`, EEPROM word 0 `0xfbff`) | cannot run (the stub needs doubleword-invariant memory) |
  | `indigo2-desktop`, `indigo2-prom-desktop` | passed, both | cannot run |
  | `indy-setup` | passed, two runs (before and after the rebase; the check's own crop errors cost two more) | cannot run |
  | `indy-gdi-scene` | **failed**, 3 of 3 runs | passed once, failed 3 times (main `a44ef4d0`) |
  **Setup.** The unaligned-access BadVAddr fix (all eight loads and stores) is what moved Setup: text mode loads our HAL and `wd33c93.sys`, copies the files, restarts through the PROM's hook, GUI mode installs, restarts again, and the installed system logs on and passes the proof screens (`MIPS-R4400`, `SGI-IP22`, 262,144 KB, HAL row `Windy HAL (IP24 Indy)`). The new check `indy-setup` is in `indy-dw-invariant`; its crop hashes come from the passing run. The installed system's computer name is the answer file's `PROBE`, so the winmsd crops start below the title bar, and the first Welcome tip sits 35 pixels higher than on the Jazz-made install.
  ![Setup's closing dialog](windy/indy-nt-setup-install-done-20261127.png) ![System Properties on the Setup-made system](windy/indy-nt-setup-sysdm-20261127.png) ![winmsd System tab](windy/indy-nt-setup-winmsd-system-20261127.png)
  Log: [indy-setup](windy/indy-nt-indy-setup-20261127.boot.txt).
  **Two things Setup needed that were ours.** (1) With the current `newport.sys` (no linear frame buffer since `newport.dll` took over drawing) text mode stops at once: "Setup has encountered a fatal error while initializing your computer's video", status `(0x5, 0xc0000002)` ([screen](windy/indy-nt-setup-newport-video-fatal-20261127.png), [log](windy/indy-nt-setup-newport-video-fatal-20261127.boot.txt)). The same run with the `newport.sys` built from the commit before `newport.dll` (the one with the shadow buffer) passes, so the check takes it as `SETUP_DISPLAY_SYS`. The request it refuses is **inferred** (text-mode video maps the frame buffer; the new miniport answers every unknown request with `ERROR_INVALID_FUNCTION`), not traced. The installed system then runs under that miniport and the stock `framebuf.dll`, not `newport.dll`. A Setup-capable miniport is open work. (2) Two crop hashes were wrong in the first draft of the check (the Welcome box position, the winmsd title) and are fixed.
  **A Setup run that hung.** One of five full runs (before the rebase, same iris) never restarted after "Windows NT 4.00 has been installed successfully": the script pressed Enter on the dialog, the screen went to a plain teal background and stayed there for over 35 minutes with no "restarting" line on the console ([the console up to then](windy/indy-nt-setup-hang-restart-20261127.boot.txt)). Seen once, not diagnosed (**unknown**; the other four runs went through the restart).
  **What the iris changes did to our route.** The stub's call to the PROM's flip is a wrong-view store on the big-endian CPU, as the iris notes say, and our stub restarts with its own store; the run is unchanged by that. WR_ST now reloads LITTLE from EEROM, so the layer's first write of the bit (`mc::with_little`) is a no-op here: the layer reads `CPUCTRL0 0x3d4434f2 (LITTLE 1)` back (bit 18 set, bit 17 clear) on both boards. Nothing in a run can discriminate our write from iris's reload, so the "does WR_ST reload LITTLE" item stays **unknown for hardware**. The iris log of the passing runs has two `MC: CPU Error at 1fa00000` lines and one `Bus error on uncached read32` at PC `0xbfc00414`, VA `0xbfa00000` (the stock PROM's reset path; the earlier iris had the same kind of error at VA `0xbfa00004`, PC `0xbfc00488`). Seen, not diagnosed, and the run goes on to the layer ([iris log](windy/indy-nt-indy-prom-desktop-2311cb13d-iris-20261127.txt)). The Indigo2's log shows the same two lines.
  ![winmsd on the Indigo2 on 2311cb13d](windy/indigo2-prom-desktop-winmsd-system-2311cb13d-20261127.png)
  Logs: [indy-prom-desktop](windy/indy-nt-indy-prom-desktop-2311cb13d-20261127.boot.txt), [indigo2-prom-desktop](windy/indigo2-indigo2-prom-desktop-2311cb13d-20261127.boot.txt).
  **Which CPUCTRL0 bit is LENDIAN.** Our stub and layer use bit 18 (`1 << 18`, `cpuctrl0::LITTLE` in `crates/mc`, `restart_little` in `ip22hw::lanes`); the HAL never sets or tests the bit (its restart is a read-modify-write of WR_ST, which keeps whatever is there). iris uses 18 too (`CPUCTRL0_LITTLE`). Linux's `mc.h` names bit 17. The design pages settle 18 from the MC specification and NetBSD ([windy design](../designs/windy-nt-platform.md)). No run bears on it: iris models bit 18 whichever way our code writes, and the read-back (`0x3d4434f2`) has bit 17 clear, so a run on iris cannot say which bit the hardware decodes. It is a documentation question, settled by the specification and not by an emulator.
  **`indy-gdi-scene` fails on both irises because the host takes its screens too late.** Main `a44ef4d0` with iris `spike/indy-ps2-tab`: one pass in four runs. iris `indy/nt`: three failures in three runs. Each failure has the scene crop hash `2ff9a0d1...` (check file `0c74504a...`), and the only differences from the earlier passing screen are the arrow and the taskbar clock: the hardware arrow is already at its first place in the scene shot ([screen](windy/indy-gdi-scene-main-arrow-in-scene-20261127.png), [log](windy/indy-gdi-scene-main-arrow-in-scene-20261127.boot.txt)). In the last `indy/nt` run the `cursor1` and `cursor2` screens are identical, both with the arrow at the second place, and the scene screen has it at the first: each shot came a whole step of `gdiscene.exe` late (it sleeps 6 s after the white bar, then 5 s and 8 s per place, and the bars stay on screen, so a gate matches at any later time). That the host's polling is what lags, under a load average of 250 to 350, is **inferred** from those screens, not timed; load does not predict the one pass, which ran beside another guest. Before main's pointer change the check had no pointer to move, and it passed twice on both irises this morning. A fix is to make the shots follow the program (the program waits for the host, or the sleeps outgrow the poll); neither was tried.

- **The Indigo2 (IP22) boots NT to the desktop on iris `indy/nt` through its own stock PROM: `indigo2-desktop` and `indigo2-prom-desktop` pass, and winmsd's HAL row reads `Windy HAL (IP22 Indigo2)`.**
  iris `indy/nt` `22560160e` (the built `iris-indy-nt-22560160e` binary), machine `indigo2_ip22` (R4400, Newport, PS/2 keyboard, WD33C93A on the first of two controllers, 256 MiB), shoji branch `indigo2` `56d33adb` on `indy-dw-invariant` `cbfa22e8` (not main: it needs that iris), the Jazz-made install, `STAGE=ntarc`. Both checks pass on the committed tree, one run each (7 minutes each); the Indy's `indy-prom-desktop` and `indy-desktop` (`STAGE=ntarc`) still pass on it. `tools/build check` passes. Not run: `tools/build images` (no HAL or driver source changed; the HAL and drivers used are the ones built from `cbfa22e8`).
  The route is the Indy's with the Indigo2's PROM: iris's built-in IP22 5.3 Rev E, patched at load with the same 25-word hook, whose only difference is the address of the PROM's flip routine (`0xbfc01f00` against `0xbfc0a810`; the call site `0xbfc003f4` and the free area `0xbfc7fa00` are the same, and chips `software/firmware/byte-order.md` lists the routine). The patch is pinned to the image's blake3 (`cb37a712...`, the Library's image `7b3eb338...`). The EEROM flip and `WR_ST` bring the CPU up little-endian (`CPUCTRL0 0x40000 (LITTLE 1)`, EEROM word 0 `0xfbff`, as on the Indy), the same HAL runs with no change, and the board comes from the IOC system ID: `Windy HAL (IP22 Indigo2): MC rev 3, IOC 0.8, R4400SC`. System Properties and winmsd show `MIPS-R4400`, `SGI-IP22` and 262,144 KB. The layer builds the same ARC tree as on the Indy, with the board's name changed.
  Only one check crop changed against the Indy's: the HAL row in winmsd. The first Indigo2 run failed that crop and nothing else; the rest of the crops (logon dialog, Start button, the dialogs, the processor row) hash the same as the Indy's.
  ![System Properties on the Indigo2](windy/indigo2-prom-desktop-sysdm-20261127.png)
  ![winmsd System tab, Indigo2](windy/indigo2-prom-desktop-winmsd-system-20261127.png)
  ![Indigo2 desktop](windy/indigo2-prom-desktop-desktop-20261127.png)
  Logs: [indigo2-prom-desktop](windy/indigo2-indigo2-prom-desktop-20261127.boot.txt), [indigo2-desktop](windy/indigo2-indigo2-desktop-20261127.boot.txt).
  The HAL's INT2 base `0x1fbd9000` with INT3's register layout matches Linux `ip22-hpc.c` (INT2 in HPC3 PBUS channel 4, the same `sgint_regs`; `hpc3.h` gives channels of 0x400 bytes from `0x1fbd8000`): a software expectation, and the boot's keyboard and disk interrupts reach the HAL through it on iris. **Not shown:** the second SCSI controller, EISA, GR2 or Impact graphics, an R5000, a restart or power-off return on the Indigo2, a real Indigo2. Whether the PROM reads the zero-fill area the hook sits in is not checked (a search of the image for `lui` plus offset references into it found none); it is a pattern search, not a proof.
  For iris: nothing needed. Two notes. `docs/indigo2-ip22.md` says the Indigo2's MC SYSID is `0x10`, and `src/dev/mc.rs`'s test says `0x13` on both profiles; the HAL read revision 3. The PROM's probing of empty GIO slots prints `GIO Timeout` and bus-error lines on both machines (3 timeouts in the Indy run's iris log, 9 in the Indigo2's, which has more slots to probe: not investigated).

- **The Indy boots NT to the desktop on iris's little-endian CPU with doubleword-invariant memory (`indy/nt`, `22560160e`): `indy-desktop`, `indy-restart` and the new `indy-prom-desktop` (on branch `indy-dw-invariant`, not main) pass; Setup stops in text mode on a BadVAddr that iris still gets wrong.**
  iris `indy/nt` `22560160e` (12 commits on upstream `f02e6f450`, built from a `git archive` export, loop profile), shoji `indy-dw-invariant` (rebased on main `06c63dfc`, four commits) with two fixes found on the way (below), the Jazz-made install, host load not recorded. One run of each.
  `indy-prom-desktop` is the real route with no emulator byte-order property: the stock IP24 PROM, patched at load with the 25-word hook a modified PROM chip would carry (`--prom-patch`, the documented stopgap), boots the big-endian stub; the stub stages the layer and the hand-off block as doubleword-invariant memory needs, moves a bank to physical 0 and calls the PROM's own flip (EEROM word 0 XOR `0x8400`, then `WR_ST`); the CPU comes up little-endian from the EEROM and the hook enters the layer. The layer logs `CPUCTRL0 0x40000 (LITTLE 1)` and `CPU-config EEPROM word 0 0xfbff`; the check requires both. It ends at System Properties (`MIPS-R4400`, `SGI-IP22`, 262,144 KB) and winmsd (identifier `SGI-IP22`, HAL `Windy HAL (IP24 Indy)`, CPU 0 `MIPS-R4400`).
  ![The desktop](windy/indy-nt-prom-desktop-desktop-20261127.png) ![System Properties](windy/indy-nt-prom-desktop-sysdm-20261127.png)
  ![winmsd System tab](windy/indy-nt-prom-desktop-winmsd-system-20261127.png)
  `indy-restart` passed too (Start > Shut Down > Restart, the boot variable still set after it; [restart desktop](windy/indy-nt-restart-desktop-20261127.png)). Logs: [indy-prom-desktop](windy/indy-nt-indy-prom-desktop-20261127.boot.txt), [indy-desktop](windy/indy-nt-indy-desktop-20261127.boot.txt), [indy-restart](windy/indy-nt-indy-restart-20261127.boot.txt).
  Main on the iris it was already green on: `indy-desktop` on main `06c63dfc` with iris `spike/indy-ps2-tab` (`5919f98f4`) passes ([log](windy/indy-desktop-main-tab-iris-20261127.boot.txt), [winmsd](windy/indy-desktop-main-tab-iris-winmsd-system-20261127.png)). The branch's stub cannot run there (it stores for doubleword-invariant memory), so `indy-dw-invariant` and `indy-prom-desktop` wait for an iris release with these commits.
  Two things were ours and are fixed on the branch, both found because iris now models what the hardware documents:
  1. **The layer set `CPUCTRL0.LITTLE` after its first serial access.** iris steers HPC3's byte registers only once LITTLE is set, and the register read 0 on entry, so the layer polled the SCC's transmit-ready bit and printed nothing ([iris log](windy/indy-nt-layer-mute-iris-20261127.txt), [screen](windy/indy-nt-layer-mute-screen-20261127.png): the PROM console still shows the stub's last line). The write is now the first thing `boot()` does. Why LITTLE was clear on entry (the restart store sets it) is not diagnosed: iris's MC tests say `WR_ST` keeps it, and something between the stub's restart and the layer cleared it (**unknown**).
  2. **The stub printed after the flip returned.** The MEMCFG write has moved the RAM under the PROM's ARCS vector, so the print crashed it (a reserved-instruction exception in the first run). The flip does return on this iris: its `WR_ST` store is a wrong-view write and is dropped and logged, so the stub's own restart store is what restarts the CPU. The print is gone.
  Seen, not diagnosed: on the little-endian restart the stock PROM reads CPUCTRL0 at `0xbfa00004` (PC `0xbfc00488`) and takes a bus error from iris's wrong-view rule; the run goes on to the hook and the layer ([iris log lines](windy/indy-nt-layer-mute-iris-20261127.txt)). Whether hardware does the same is unknown.
- **Indy Setup (`indy-setup`) gets past the old 0xC1040000 loop and then stops copying files: iris reports `BadVAddr` for `LDL`, `LDR`, `LWL` and `LWR` as the aligned address.**
  Same iris and shoji, `NT_CD` the NT 4.0 MIPS CD, `windy/setup` as the answer file, the CD as `DEVARC_CDROM`, Setup's own monitor shots every four minutes. Text mode loads the HAL and `wd33c93.sys`, prints the kernel banner (the earlier `0xC1040000` loop did not occur: halfword and byte BadVAddr are fixed) and reaches "Setup is copying files... 0%, Copying: tga.dll" ([screen](windy/indy-nt-setup-copying-0pct-20261127.png)); the screen did not change in over 20 minutes and the disk overlay was not written after the first minute.
  The CPU is not stopped: it repeats a TLB-invalid fault at EPC `0x80128798`, `ldl t2, 23(a1)` with `a1 = 0x430fec`, so the effective address is `0x431003` in the next page, and BadVAddr is `0x431000` ([state](windy/indy-nt-setup-hang-state-20261127.txt)). The kernel's `KiReadMissException` compares BadVAddr with the effective address it computes from the instruction and returns without paging when they differ (the shared notebook, 2026-11-26), so the faulting `ldl` is retried forever. iris's `exec_lwl`, `exec_lwr`, `exec_ldl` and `exec_ldr` pass the aligned address to the access, which is what BadVAddr then holds (**read in the source**; the cause of the loop is **inferred** from that and from the kernel's check, not shown by a patched iris run). The R4000 manual reports the unaligned effective address for these; the SWL, SWR, SDL and SDR forms need the same treatment. No `indy-setup` check was written: nothing passes to take crop hashes from.
  ![Setup stops at 0%](windy/indy-nt-setup-copying-0pct-20261127.png)
  Not run: a second Setup attempt; `indy-setup` after an iris fix; hardware.

## 2026-11-26

- **The Indy's intermittent STOP 0x7B is a stale cache line in the boot disk's sector 0, not the restart: `wd33c93.sys` now bounces a read whose buffer shares a cache line, and first boots stop 0 of 150 times, from 7 of 150.**
  iris `spike/indy-ps2-tab` (`5919f98f4`, the same copied `iris`), shoji main `05dee9c4` plus the commits "windy/hal: give bus masters physically contiguous common buffers" and "wd33c93: bounce reads that share a cache line with other data", the Jazz-made install, `STAGE=ntarc`, host load average 85 to 120 on 224 cores.
  Reproduction, first boots only: `windy/run-iris.sh` on the `out` directory of a finished `indy-restart` run (`NTARC_OUT=$out/ntarc DISK=$out/disk`, `DEVARC_SHOT` set, so iris keeps each run's disk overlay under that run's own `TMPDIR`), `DEVARC_AT="ENVTEST: NTENVTEST absent"`, eight at a time; a boot passes at its first `ENVTEST` line. About a minute a boot.

  | HAL and miniport | first boots | STOP 0x7B |
  |---|---|---|
  | main | 150 (and 60 earlier) | 7 (and 1) |
  | main, diagnostic miniport (breadcrumbs, two versions) | 150, 150 | 5, 7 |
  | HAL commit only, diagnostic miniport | 150 | 9 |
  | both commits | 150 | 0 |
  | miniport commit without the HAL commit | 32 | 32 |

  Full `indy-restart` runs on main: 1 stop in 11, on the **first** boot; 0 in 12 with the diagnostic miniport. With both commits `indy-restart` passed 3 of 3 and `indy-desktop` 2 of 2 ([log](windy/indy-restart-bounce-20261126.boot.txt), [restart desktop](windy/indy-restart-bounce-restart-desktop-20261126.png)); a stopped first boot on main: [log](windy/indy-stop-7b-first-boot-20261126.boot.txt).
  What was seen (**observed**), from a diagnostic miniport that writes counters through KSEG1 into its own data section, read with iris's `mem` at the stop ([patch](windy/indy-stop-7b-breadcrumbs-20261126.patch), which also carries a tried `AlignmentMask = 127`; [one dump](windy/indy-stop-7b-breadcrumbs-20261126.txt)):
  - In every stopped boot HwFindAdapter and HwInitialize succeed, 40 requests complete, only targets 0 and 3 to 6 time out, and the disk class reads targets 1 and 2; then nothing more is sent. The scan does not miss the disk, so the earlier entry's inference below is wrong.
  - A boot reads target 2's sector 0 seven times. Six buffers are page-aligned; the seventh is a pool buffer at offset 0x10 or 0x30 of a 128-byte line (VA `0xf2698490` or `...530`; `0x...5d0` in a passing boot). Its KSEG1 checksum at completion is `0x48a55643` in every boot, stopped or not, the same as the other six: the data reached memory intact.
  - ScsiPort calls `HalFlushIoBuffers` once per request, before `HwStartIo`, and nothing after (iris breakpoint on the HAL export, 14 requests in a row). Nothing calls `IoMapTransfer`.
  - At the stop the KSEG0 view of the line the buffer shares with its pool header differs from memory (KSEG1) in all 8 stopped boots dumped: this iris build holds line data in its caches. The design's "iris has no caches" was out of date.
  - `AlignmentMask = 127` in the port configuration leaves that buffer where it was (`0x...5d0`).
  - Bouncing through the uncached extension needed a 64 KiB extension, and every boot then stopped with 0x7B: the HAL's `MmAllocateNonCachedMemory` pages are not contiguous, and ScsiPort derives physical addresses past the first page from the first. The HAL commit takes contiguous memory as windo2's HAL does.
  **Inferred**: a CPU access to the shared line during the DMA refills or dirties it with old bytes; the kernel reads a stale sector 0 and its checksum disagrees with the one the loader passed (`ARC_DISK_SIGNATURE`), so no ARC name is made for the boot disk and the boot stops with object-name-not-found. Not checked: which access touches the line, and the kernel's matching itself. Not run: hardware.

- **`indy-desktop` passes with a crop of the HAL row (`HAL: Windy HAL (IP24 Indy)`), and `indy-restart` passes in four of five runs on current main: the first stopped with 0x7B on the second boot.**
  `STAGE=ntarc tools/bootcheck/boot CHECK` on iris `spike/indy-ps2-tab` (`5919f98f4`, loop profile, `iris` and `mkvh` copied from its build), shoji `origin/main` `1cbf9b90` and again `e3a58a94` (which moves the Indy's stub onto the chain-loader crate)
  (plus the HAL-row crop for `indy-desktop`, `[558, 426, 150, 17]` on the 1282 x 1024 screen), `windy.dll` sha256 `e33e5586...`, the Jazz-made install, host load average 150 to 300.
  `indy-desktop` passed on its first run on `0bdede15`, `1cbf9b90` and `e3a58a94`. `indy-restart` on `1cbf9b90`: one run stopped, three passed (one more pass with the commit
  that drops the SCC node from the Indy's tree reverted, which says nothing about that commit either way); on `0bdede15` it passed once and on `e3a58a94` once. Earlier entries have it passing three of three.
  The logs and screens kept here for the passing runs are from `e3a58a94`.
  The failed run: the first boot reached the logon dialog and the desktop and printed `ENVTEST:` lines up to `NTENVTEST=shoji-1`, the HAL said `Windy HAL: restarting, routine 3`, the stage came back with
  `environment restored from the NT block`, and the second boot stopped `*** STOP: 0x0000007B (0xF200AA30,0xC0000034,0x00000000,0x00000000) INACCESSIBLE_BOOT_DEVICE` (**observed**). `C0000034` is
  object-name-not-found: nothing served the boot disk's ARC name, `scsi(0)disk(2)rdisk(0)partition(1)`, which the loader had just opened. The driver list at the stop has `SCSIPORT.SYS`, `wdhpc3.sys`, `Disk.sys`
  and `CLASS2.SYS`, so the miniport loaded and the disk class ran without finding the disk (**observed**). The serial log is otherwise identical to a passing run's. That the SCSI scan after the restart missed the target, whether
  from iris's WD33C93A state or the miniport's selection timing, was **inferred** here and is wrong: the entry above finds the cause, a stale cache line in sector 0.
  ![winmsd System tab, Indy](windy/indy-desktop-winmsd-system-20261126.png)
  ![restart desktop](windy/indy-restart-restart-desktop-20261126.png)
  Boot logs: [indy-desktop](windy/indy-desktop-20261126.boot.txt), [indy-restart, passing](windy/indy-restart-20261126.boot.txt), [indy-restart, the 0x7B stop](windy/indy-restart-stop-7b-20261126.boot.txt).
  Screens: [sysdm](windy/indy-desktop-sysdm-20261126.png), [winmsd-version](windy/indy-desktop-winmsd-version-20261126.png), [winmsd-system](windy/indy-desktop-winmsd-system-20261126.png); [indy-restart restart logon dialog](windy/indy-restart-restart-logon-dialog-20261126.png); [the stop run's restart logon dialog](windy/indy-restart-stop-7b-restart-logon-dialog-20261126.png).

## 2026-11-25

- **The Indy path assumed word-invariant memory; the chips pages grade it doubleword-invariant, so the stub's two writes for little-endian readers changed.**
  Branch `indy-dw-invariant`, host tests only (`ip22hw` `lanes`, `mc`, and `devarc/stub/test_hook.py` under Unicorn in little-endian mode); the iris branch that models doubleword-invariant memory was not available, so nothing here ran on a guest. Source: chips `cfd642ee` (`platforms/ip22/reset-byte-order.md` sections 5 to 7, reviewed; `devices/hpc3/byte-order.md`; the stub-restart item also reads `257ea4bc`, unreviewed). A big-endian access at `a` is reached by a little-endian byte at `a^7`, halfword at `a^6`, word at `a^4`, doubleword at `a`. The page grades this established at specification level only: read from the MUX, MC, GIO64 and R4000 texts, not observed on hardware, and resting partly on what those texts do not describe (no byte-order input in the MUX; its read-path diagram has `swapA` and `swapB` boxes the text does not define). It is the reading to build on. Devices keep the sub-word rule the code already used.
  Every place big-endian and little-endian code share memory, or little-endian code reaches a device:

  | Access | Writer, reader | Graded rule | State |
  |---|---|---|---|
  | Staged files: `layer`, `ramdisk`, `ntenv` | big-endian stub, little-endian layer | memory is doubleword-invariant | **changed**: the stub swapped each word's bytes, which reads back wrong at every width; it now swaps each doubleword's words and bytes (`lanes::le_image_pair`). A file ending inside a doubleword reads correctly up to its end |
  | Hand-off block, nine words at `0x60000` | big-endian stub, the hook's little-endian `lw` | memory | **changed**: word *i* is stored in slot *i* ^ 1 (`lanes::le_word_slot`); stored word for word, the hook found `ENTRY` where it wanted the magic and took the stock path |
  | Restart marker the layer rewrites, boot-variable page, exception vectors, RAM probes | little-endian both ways | memory | unchanged: consistent whatever the mapping |
  | CPUCTRL0 `LITTLE` (bit 18) | little-endian layer | the stock flip's `0x10000` store clears it; whether `WR_ST` reloads it is unknown | **changed**: the layer sets it first (`mc::with_little`, request bits masked off) and logs what it reads back |
  | MC registers, EEROM at `+0x30` | little-endian code, word accesses | word-invariant, address `^4`, even word | unchanged (`mc` crate, layer) |
  | MEMCFG at `+0xc4`, `+0xcc` | big-endian stub, word stores | odd word for a big-endian CPU | unchanged addresses, now from `lanes::mc_big_endian_word` |
  | HPC3, REX3 and GIO word registers | little-endian code | word-invariant, same address | unchanged |
  | 8-bit devices (IOC, SCC, WD33C93A, Seeq, RTC) | little-endian code, bytes | byte `^3` of the big-endian lane, halfword `^2`; word offset `+0` | unchanged (`dev8`, `Block::read8`; the page grades the HPC3 lane inferred) |
  | DMA descriptors | little-endian code writes, HPC3 reads | descriptor bit `0x1fbb0004` bit 1 | unchanged: plain words, bit set by `hpc3::set_descriptor_endian_little` |
  | DMA payload (SCSI, Ethernet) | HPC3 writes, little-endian code reads | per-channel bit | unchanged: the SCSI and Ethernet drivers set it, no payload byte is swapped |
  | PROM words, the hook's own instructions | PROM, either order | "bits, not bytes" | unchanged |

  The stub also called the stock flip from a big-endian CPU, where the routine's `WR_ST` store at `0xbfa00000` is a wrong-view access (right on the stock path, where the CPU is already little-endian); iris answers both views and hides it. **Changed**: if the routine returns, the stub stores `WR_ST` with `LITTLE` at `0xbfa00004` (`lanes::mc_big_endian_word`, `lanes::restart_little`; MEMCFG uses the same helper). It does not reach that store on iris. Not changed: the routine's EEROM write (at `0xbfa00034`, the right view for a big-endian CPU) is still SGI's, and whether the wrong-view store restarts, faults or is dropped is unknown without hardware (divergence 12 in the [hand-off note](../designs/indy-firmware-handoff.md#divergences)). The HAL's and the stage's `WR_ST` are read-modify-writes that write the request bits back as read; whether they read back is unknown.
  Needs the doubleword-invariant iris branch: an `indy-desktop` boot, an `indy-restart` boot (the hook re-entering through the block), the `CPUCTRL0 ... (LITTLE n)` line from the layer, the discriminating case from the chips page (`0x11223344` and `0x55667788` stored big-endian, word load reads the second), and, on a model that faults a wrong-view MC access, that the stub's stock flip returns and its `0xbfa00004` store restarts the CPU.

- **The Indy's desktop check ends on NT's System Properties and Windows NT Diagnostics too, and passes: `MIPS-R4400`, `SGI-IP22`, 262,144 KB.**
  `STAGE=ntarc tools/bootcheck/boot indy-desktop` on iris `spike/indy-ps2-tab` (`5919f98f4`, on `spike/indy-prom-hook` `10b8fad0f`, loop profile), shoji main `1b8ba01` plus the commit "tools/bootcheck: add a proof stage to the desktop checks", HAL `windy.dll` sha256 `373d30ef...` and `newport.sys` built from that tree, the Jazz-made install. One run, passed at the first attempt on the rebased tree; `indy-restart` also passes on it.
  After the desktop the stage closes the Welcome box with Esc, opens Run with Ctrl+Esc and R, runs `control sysdm.cpl` and `winmsd`, and switches to the System tab with Ctrl+Tab, waiting for a crop hash of each dialog.
  System Properties, General: Microsoft Windows NT 4.00.1381, computer `MIPS-R4400`, `SGI-IP22`, 262,144 KB RAM. `winmsd` Version tab: 4.0 (Build 1381: Service Pack 1), `MIPS Uniprocessor Free`. System tab: identifier `SGI-IP22`, HAL blank, BIOS fields `<unavailable>`, CPU 0 `MIPS-R4400`.
  Screenshots (cropped from iris's 1282-pixel screen to 1280): [System Properties](windy/indy-desktop-sysdm-20261125.png), [winmsd System](windy/indy-desktop-winmsd-system-20261125.png), [winmsd Version](windy/indy-desktop-winmsd-version-20261125.png). Boot log: [indy-desktop-proof-20261125.boot.txt](windy/indy-desktop-proof-20261125.boot.txt).
  ![System Properties on the Indy](windy/indy-desktop-sysdm-20261125.png)
  Earlier captures of the same dialogs, taken by hand, are in the 2026-11-23 entries below ([System Properties](windy/indy-nt-system-properties.png)).
- **iris's PS/2 monitor had no Tab key, and clicking with `ps2 mouse` is not reliable here.** The System tab of `winmsd` needs Ctrl+Tab. A click aimed at it with the pointer pushed into the corner and moved in packets landed 80 pixels away: 300 mickeys in packets of 6 moved NT's pointer 997 pixels, 168 mickeys in packets of 30 moved it about 640, so the pixels a mickey depend on the packet size. iris `spike/indy-ps2-tab` (`5919f98f4`, pushed to a fork, one commit and a unit test on `spike/indy-prom-hook`) adds `ps2 key tab down|up`; `IRIS` for the Indy checks should now point at a build of that branch.
- **Same display fix as the Origin checks:** `DISPLAY_MODE=1280 1024 8 60`, so first logon shows only the Welcome box and not "Invalid Display Settings" over Display Properties. Both Indy checks pass with it. One `indy-restart` run in the first development round, with seven checks running at once, ended in STOP 0x7B (INACCESSIBLE_BOOT_DEVICE) before the first `ENVTEST` line. The same check passed on two reruns, one with the display mode and one without it, and on the rebased tree. It was the stale-sector stop the 2026-11-26 entry explains.

- **The Indy's STOP screen puts the driver list in a second pane since the HAL honours `HalSetDisplayParameters`.**
  iris `spike/indy-prom-hook` (`10b8fad0f`, built `loop` profile), shoji main `38f1304` plus this change, the Jazz-made install, `STAGE=ntarc`. The same console change as the Origin 200's ([origint notebook](origint.md), 2026-11-25) in `windy/hal`: `HalSetDisplayParameters` moves the cursor. `FEATURES=stop-test` STOP 0x574E4459 now shows the registers on the left and the driver list from column 80, ending at `win32k.sys` ([screen](windy/indy-stop-driver-pane-20261125.png), [serial](windy/indy-stop-driver-pane.boot.txt)).
  ![The Indy's STOP screen with the driver list in a second pane](windy/indy-stop-driver-pane-20261125.png)
  `indy-desktop` passes with the normal HAL. Not verified: more than one run of each; hardware.


## 2026-11-24

- **The Indy's blue boot text now goes through the shared console: Newport is one head under `hal-display`, and `indy-desktop` passes with its STOP screen as before.**
  iris `spike/indy-prom-hook` (`10b8fad0f`, no iris change), shoji main `2cdf43b` plus `fc58c36`, `ef761b3` and `198277b`, the Jazz-made install, `STAGE=ntarc`. The console, the font parser and the loader walk moved out of `windy/hal`
  into `crates/hal-display`; the REX3 drawing (a block fill per cell, a stipple row per scan line, a screen-to-screen copy for scrolling) is `newport::display`, which issues the same stores as the old console (its tests are the old console's, ported).
  The HAL picks Newport by the display node's identifier, `Newport`, now a constant the stage and the HAL share. Boot screen at 25 s: the HAL line, the kernel banner, the processor count and six dots from the loading drivers
  ([screen](windy/indy-bluescreen-boot-20261124.png), [serial](windy/indy-bluescreen-boot.boot.txt)). `FEATURES=stop-test` bug-checks as the video port takes the display; STOP 0x574E4459 shows in full, through the reset callback and
  `Console::reclaim` ([screen](windy/indy-bluescreen-stop-20261124.png), [serial](windy/indy-bluescreen-stop.boot.txt)).
  ![The Indy's boot text on Newport](windy/indy-bluescreen-boot-20261124.png)
  Not verified: hardware; an 8x16 font (the CD's is 8x12); a board other than the iris Newport model.

- **The Indy half of the ARC stage's acceptance is met on iris: 10 of 10 boots with devarc absent, a restart from NT's Start menu back to logon, and a boot
  variable set by NT surviving it.** iris `spike/indy-prom-hook` (`10b8fad0f`, no iris change), shoji at the commit "tools/bootcheck: add the Indy restart check" (built and run on main `80edbc5`; main up to `33ac4eb`, which the branch is rebased on, changes none of the HAL, stage, drivers, check or launcher files), HAL
  sha256 `0bf97b41...`, the Jazz-made install. `STAGE=ntarc tools/bootcheck/boot indy-desktop`: 10 of 10 runs pass the check file (marker lines,
  logon dialog and Start button crops), five at a time, each run's devarc directory empty and its volume-header disk holding `stub`, `layer` and
  `ntenv` only. `STAGE=ntarc tools/bootcheck/boot indy-restart` (the new check): 3 of 3 pass. Logs:
  [ten desktop boots](windy/indy-desktop-ntarc-10-boots.boot.txt), [one restart run](windy/indy-restart-ntarc.boot.txt). Screenshots from that run:
  [Start menu](windy/indy-restart-start-menu.png), [Shut Down dialog with Restart picked](windy/indy-restart-shutdown-dialog.png),
  [logon dialog after the restart](windy/indy-restart-logon-dialog.png), [desktop after the restart](windy/indy-restart-desktop.png).
  The second boot's logon dialog and desktop crops hash the same as the first boot's.
  ![Shut Down dialog on the Indy](windy/indy-restart-shutdown-dialog.png)
- **The Indy HAL now has `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the stage's NT block.** The page address comes from the
  platform words on the system node; the layout and the code are `ntarc::env`, shared by building the crate without its `fw` feature. Nothing in
  the shared store code changed. The code works through NT's own path. A native program (`tools/bootcheck/envtest`,
  installed as `autochk.exe`, which the session manager runs at every boot) printed `NTENVTEST absent`, set it with `NtSetSystemEnvironmentValue`
  (status 0) and read it back with `NtQuerySystemEnvironmentValue`. After Start > Shut Down > Restart the HAL wrote `Windy HAL: restarting, routine 3`
  (NT asks for the reboot routine), the stage printed `environment restored from the NT block`, and the program read `NTENVTEST=shoji-1`. Every
  first boot found the variable absent, so the seed file does not carry it and a power cycle drops it. The program ran twice per boot in all
  runs (two identical lines each time); why the session manager starts it twice was not looked at.
- **What went wrong on the way.** The first run read the value back as `shoji-`: the test program treated the returned length as counting a NUL,
  and the HAL's string has none. A restart host test hung the unit-test process until the container killed it (exit 137): the recorder backend
  returns 0 for the serial port's ready bit, so the new serial note polled forever; the halt test already sets the bit. A first attempt to launch
  parallel runs from a zsh loop passed `"indy-desktop d1"` as one word, so nothing ran for half an hour; the log was the only sign.
- **Not verified.** `SIN` (the HAL's return to the PROM) from NT and whether the marker survives it; a one-bank Indy; the IP22 5.3 Rev E PROM; a CD at
  id 4; the stage's own `Restart` and `Reboot` calls (NT's HAL does the restart, the stage never sees it); anything on hardware, including whether
  the MC keeps MEMCFG across `WR_ST`; the Origin checks after the `ntarc` feature split (the stage builds for both machines in `tools/build check`,
  no Origin guest was booted for this change). Rated divergences are in [indy-firmware-handoff](../designs/indy-firmware-handoff.md#divergences).

- **The Indy reaches the desktop behind the stock PROM and its hook through the NT ARC stage, with devarc absent.** iris
  `spike/indy-prom-hook` (`10b8fad0f`), `STAGE=ntarc tools/bootcheck/boot indy-desktop`, one run, passes its check file. The volume-header
  disk at SCSI id 1 holds only `stub`, `layer` and `ntenv`; the NT install is the id 2 disk, read by the stage through the WD33C93A and the
  HPC3 with no RAM disk. Boot log: [indy-desktop-ntarc.boot.txt](windy/indy-desktop-ntarc.boot.txt); screenshot:
  [desktop](windy/indy-desktop-ntarc.png). The hand-off note's eight points and what each now is: [indy-firmware-handoff](../designs/indy-firmware-handoff.md).

- **The Indy's MC, IOC2 with INT3, and DS1386 moved into chip crates, and the Indy still reaches the desktop.**
  shoji `9a11165` (rebased onto main `1cad561` afterwards, which changed devarc and docs only) on iris `spike/indy-nt-display` (396761542): `indy-desktop` passes its check file (marker lines, the logon dialog and
  Start button crops) with `newport.sys` and `wdhpc3.sys`. `ip22hw`'s `Hw` now extends `mmio::Io` and keeps only CACHE,
  coprocessor 0 and the TLB; the hardware backend keeps its 8- and 32-bit KSEG1 accesses and still panics on any other width.
  `crates/mc`, `crates/ioc2` (the IOC and the INT3 inside it) and `crates/ds1386` carry the register code, depend on `mmio` without
  the Origin's `kx` backend, and `ip22hw::map` re-exports their block addresses so the recorder's byte-lane rules and the HAL see the
  same values. The chips' tests stayed in `ip22hw`, because they run over its recorder (byte-lane and even-MC-word rules, the EEPROM
  model), which `mmio`'s recorder does not have. Not moved: HPC3 and its SCSI and Ethernet DMA, WD33C93A, Seeq 8003, Newport and
  its sub-blocks, the EEPROM, the timer calibration and the processor decode; those still sit in `ip22hw`.
  Boot log: [indy-desktop-chip-crates.boot.txt](windy/indy-desktop-chip-crates.boot.txt). Screenshot: [desktop](windy/indy-desktop-chip-crates.png).
- **The PROM hook is now a documented, hash-pinned loader option in iris; the Indy half of the ARC stage work stops there, because
  logon without devarc needs the product ARC stage.** iris `spike/indy-prom-hook` (10b8fad0f, on
  `spike/indy-nt-display`) adds `prom_patch` (`--prom-patch`): a file of `offset word` lines under a `prom-blake3` line.
  An image that hashes differently is refused whole before a word is stored. shoji's patch for the IP24 5.3 Rev B10 PROM is
  25 words: one at offset `0x3f4` (the reset path's call to the flip routine becomes a jump) and a 24-word hook in the free
  area at `0xbfc7fa00`. iris has 6 new unit tests (parser refusals, a foreign image left untouched, the real reset-path shape
  applied to the embedded PROM); shoji has 5 host tests running the hook under Unicorn (`devarc/stub/test_hook.py`).
  What the ARC stage must provide, a rated divergence list, and F's acceptance table are in
  [indy-firmware-handoff](../designs/indy-firmware-handoff.md).
- **The first hook broke the stock path, and nobody had run it.** It wrote MEMCFG before looking for the hand-off marker. Started
  little-endian with no marker (a power cycle after a hand-off), the PROM stopped in POST after the first bus error of its slot
  probe, with the CPU at `0x878745a0`, in no bank, and said nothing on serial in 75 s. A hook that writes nothing, or only 0 to
  MEMCFG0, reaches the PROM menu; writing a bank placement to MEMCFG0 (bank at `0x08000000` alone is enough) and then 0 breaks it,
  and so does the full set of writes with them restored. The cause is in iris's bank remap and is not diagnosed. The hook no
  longer writes MEMCFG. Whether `WR_ST` keeps MEMCFG on hardware stays unknown (design risk 2).
- **With devarc present, the new option boots the Indy to the desktop 3 of 3 times** (`tools/bootcheck/boot indy-desktop` on iris
  `spike/indy-prom-hook`, the Jazz-made disk with `wdhpc3.sys` and `newport.sys`, about 6.5 minutes each; HAL and drivers built
  from shoji `482b0d2` plus this change). This is a regression check of the loader option, not the ARC stage's acceptance, which
  asks for devarc absent. Boot log: [indy-prom-hook-desktop.boot.txt](windy/indy-prom-hook-desktop.boot.txt); screenshots:
  [logon dialog](windy/indy-prom-hook-logon-dialog.png), [desktop](windy/indy-prom-hook-desktop.png).
- **A `WR_ST` written to a running layer comes back through the hook** (iris monitor `mw 0xbfa00000 0x10000 w` at "nothing to boot":
  the layer banner printed twice, iris logged the restart little-endian both times). That is the Indy's Restart/Reboot path with the
  write made by hand instead of by NT's HAL; no NT run reached the Shut Down dialog. `SIN` (`mw 0xbfa00000 0x200 w`) is a hard
  reset in iris and the PROM's POST ran, with no re-entry. [Log](windy/indy-prom-hook-wr-st.boot.txt).
- **Stock path from a little-endian cold start now reaches the PROM menu.** With the EEPROM seeded little-endian
  (`IRIS_SPIKE_EEPROM_LE=1`), the hook ran, found no marker, called the PROM's flip, the EEPROM went back to `0xffff` and the CPU
  restarted big-endian: the menu appeared. [Log](windy/indy-prom-hook-stock-path.boot.txt).
- **Not verified.** A boot variable surviving a restart (the Indy HAL has no `HalSetEnvironmentVariable`); `HalReturnToFirmware(Reboot)`
  from NT; whether `SIN` leaves the marker valid on hardware; anything on real MC or EEPROM behaviour; a one-bank Indy; 10 of 10
  boots (3 run, with devarc present); the IP22 5.3 Rev E PROM, which has no patch.

## 2026-11-23

- **iris already has a SCSI CD-ROM on the Indy; what is missing is a test with NT's stack, and one reset gap.**
  Read from iris upstream main (worktree `shoji-h-iris`, source only, not built or run). The Indy's default
  config fits `cdrom4.iso` at SCSI id 4 as a Sony CDU-76S (`wd33c93a.rs` `INDY_CDROM`, `config.rs`). The
  target (`scsi.rs`) answers INQUIRY (type 5, removable), TEST UNIT READY, REQUEST SENSE, READ(6) and READ(10)
  at 2048 bytes, READ CAPACITY(10), MODE SENSE(6/10) (pages 0x01, 0x2a, 0x0e; 0x03, 0x04 and 0x08 refused),
  MODE SELECT with a block descriptor of 512, 1024 or 2048, START STOP UNIT with eject,
  PREVENT ALLOW MEDIUM REMOVAL, SET CD SPEED, READ TOC (format 0 and 1, LBA or MSF) and GET CONFIGURATION,
  with a unit attention (0x28) on a disc change. READ SUB-CHANNEL (0x42), READ DISC INFORMATION (0x51) and
  READ CD (0xBE) get ILLEGAL REQUEST, invalid opcode: audio and burning commands, not mount or file copy.
  Images can be a file, a CHD, an `http(s)` URL, or a list of discs swapped by the window, the CI socket or the monitor. That covers
  every command a CD class driver and Setup's file copy should need (inferred; NT's `cdrom.sys` was not
  traced for its command list).
  What Setup on the Indy still needs from iris, none of it built:
  1. A run: `wdhpc3.sys` (windy/scsi) reading the NT CD (`NTWKS40A.iso`) through HPC3 DMA, with a 2048-byte
     READ(10) of many blocks. Nothing here has run a CD against the Indy's NT stack.
  2. Reset behaviour. The WD33C93A model never tells its targets about a bus or chip reset
     (`scsi/bus.rs` `bus_reset`: only the ISP12160 and Fibre Channel do), so a CD the PROM or IRIX switched to
     512-byte blocks by MODE SELECT stays at 512 after the NT miniport resets the bus, and no unit attention
     follows. SCSI-2 reverts MODE SELECT parameters on a reset; what the Sony drive does is unknown. The AIC-7880
     already has `reset_block_size`. Fix when item 1 shows it matters.
  3. Who reads the CD before NT runs. The stock Indy PROM boots SGI volume-header media and network
     images, so it will not boot the NT CD's plain ISO 9660 layout (inferred), so the ARC stage reads `setupldr` from the CD itself, by the
     PROM's SCSI calls or its own WD33C93 code. Which block size the PROM leaves the drive in is unknown
     until the PROM is traced on iris; the model accepts either.
  4. Throughput: Setup copies about 100 MB through the polled chip model; not measured.

- **NT's own System Properties and Windows NT Diagnostics run on the emulated Indy.** shoji `windy-props`
  (HAL, `newport.sys` and `wdhpc3.sys` built from it) on iris `spike/indy-nt-display` (396761542), the same
  installed NT 4.0 Workstation build 1381 disk as below. System Properties, General tab: "Microsoft Windows NT
  4.00.1381", registered to spike / lab, computer MIPS-R4400, SGI-IP22, 262,144 KB RAM. `winmsd`, Version tab:
  "Version 4.0 (Build 1381: Service Pack 1)", MIPS Uniprocessor Free. `winmsd`, System tab: identifier SGI-IP22,
  HAL blank, BIOS date and text `<unavailable>`, one processor, MIPS-R4400.
  Screenshots: [System Properties](windy/indy-nt-system-properties.png),
  [winmsd System](windy/indy-nt-winmsd-system.png), [winmsd Version](windy/indy-nt-winmsd-version.png)
  (cropped from iris's 1282-pixel screen to the 1280-pixel mode, which drops the two stray columns).
  ![NT System Properties on Newport](windy/indy-nt-system-properties.png)
- **The Service Control Manager box was the Jazz SCSI driver.** Event Viewer's System log has an error event
  7026, "boot-start or system-start driver(s) failed to load: Ncr53c9x"; the install came from a Magnum, whose
  disk controller this machine lacks. The disk now sets that service's ErrorControl to 0 (ignore), and the box is
  gone. Editing the same key with `hivexsh` (Start 4 twice, ErrorControl 0 once) instead stopped the boot with
  STOP 0x1E, 0xC0000005 at 0x80106ADC in the kernel, in all three runs; a `hivexsh` edit of Parallel next to Serial
  boots, so a grown hive is not the cause, and why this key breaks is not known. `hivepatch.py` changes the dword
  in place and the boot is unaffected.
- **What is left on the desktop.** Four dialogs still appear and the run drives them by keystroke and one mouse
  click: Limited Virtual Memory, a WOW VDM error for D:\TEMP, "Invalid Display Settings" under Display
  Properties, and Welcome. The first two are probably the 100 MiB disk being full (`mdir` shows 415 KB free). `sysdm.cpl`
  typed into Run says it has no associated program (cause not looked at); `control sysdm.cpl` opens it. iris's
  PS/2 monitor has no Tab or arrow keys, so the `winmsd` System tab was clicked with `ps2 mouse`: NT moves the
  pointer 2 pixels per mickey here, in packets of up to 50.
- **The stock Indy PROM also calls the system `SGI-IP22`.** `hinv -t -v` at the command monitor of iris's built-in
  IP24 PROM prints "system ARC SGI-IP22 key 0", so devarc's `SGI-IP22` matches it and stays.
- **NT shows its logon screen, the logon dialog and a desktop on the emulated Indy's Newport.**
  shoji `windy-m6` with `newport.sys` as the install's display service under stock `framebuf.dll`
  (no display DLL: the shadow-frame miniport from the design, about 6 KiB of code, was enough), on iris
  `spike/indy-nt-display` (396761542). "Begin Logon" and the Service Control Manager box were on
  screen in the first screenshot, taken 60 s after iris started; `ps2 key` Ctrl+Alt+Delete opened the logon dialog (Administrator,
  empty password) and Enter reached a 1280x1024, 256-colour desktop with the Start bar, a software
  pointer and NT's own first-run windows ("Display Properties" with the mode it found, "Welcome",
  and a WOW VDM error because the 100 MiB disk has no room for D:\TEMP).
  Screenshots: [Begin Logon under a Service Control Manager warning](windy/indy-nt-logon.png), [logon dialog](windy/indy-nt-logon-dialog.png), [desktop under Display Properties, Welcome, "Invalid Display Settings" and a WOW temp-file error](windy/indy-nt-desktop.png).
  Boot log: [indy-nt-logon.boot.txt](windy/indy-nt-logon.boot.txt)
  ![Begin Logon on Newport with the Service Control Manager warning "At least one service or driver failed during system startup" over it](windy/indy-nt-logon.png)
  ![The desktop on Newport buried under Display Properties, Welcome, "Invalid Display Settings" and a "16 bit Windows Subsystem" error: WOW could not write D:\TEMP\](windy/indy-nt-desktop.png)
- **Five things stood between the miniport and a screen, each found by running it.**
  (1) The display node must be a child of the multifunction adapter, as the Jazz trace has it: under
  the system node the video port's controller query never called the miniport back, which then
  returned DEV_NOT_EXIST and Win32 stopped at "DISPLAY_DRIVER.DLL missing" as before (progress words
  the miniport wrote to a spare RAM page, a throwaway build, showed `FindAdapter` ran and the callback did not).
  (2) The node named no shadow; the layer now reserves the top 2 MiB of RAM as firmware-permanent.
  (3) `MmMapVideoDisplay` maps a video range over 64 KiB with 1 MiB TLB pages and takes the
  physical base rounded down to one (read from the kernel: page size 4 KiB times 4 until twice
  the size covers the range, at least a 4 MiB window; the PTE keeps the unrounded frame number).
  With the shadow at 0x0FEC0000 `framebuf.dll` drew over 0x0FE00000 to 0x0FF40000, other memory,
  and a debug word page 0xC0000 below the shadow read 0x06 bytes (the desktop colour index). Aligning
  the shadow at 1 MiB fixed it. This is the Indy twin of OrigiNT's wired-entry-3 finding.
  (4) The HAL's page-flush window sat at the index Wired names: with Win32 mapping a frame the boot
  stopped with IRQL_NOT_LESS_OR_EQUAL at 0xFFFE0000; raising Wired for the window (the OrigiNT fix,
  ported with a host test) cleared it. (5) Stock `serial.sys` took the Zilog controller for a
  16550 and crashed in the service start, so the disk disables the service.
  The shadow path works as designed: the refresher pushed every changed band, the palette
  loaded (the colours are NT's own), and the screen follows what NT draws, dialogs included.
- **iris's PS/2 model dropped NT's keystrokes.** After a keyboard Reset iris stops scanning until a
  0xF4, and NT's i8042prt sends Set Typematic and Set LEDs but no Enable: `ps2 status` at the
  logon screen read scanning_enabled=false in 2 of 3 runs and Ctrl+Alt+Delete did nothing. With
  scanning left on after Reset, keys reached the logon dialog in 3 of 3. The monitor also had no
  Delete key; `ps2 key delete` joins shift, ctrl and alt. Both are on `spike/indy-nt-display` with
  unit tests. Mechanism for the first: that the keyboard was reset before the debug log could start
  is inferred; the command that turned scanning off was not captured.
- **iris's Newport screen is 1282 pixels wide.** The two right-hand columns are not part of the
  1280-pixel mode and show stray colours in every screenshot, including the HAL-text ones; not
  investigated.
- **Not measured.** The refresher's cost per tick (iris's clock says nothing about hardware), the
  byte lanes REX3 takes from a word store (iris follows the model's choice), and cache coherence
  of the shadow between `framebuf.dll`'s mapping and the miniport's.
- **NT boots from a SCSI disk on an emulated Indy and reaches Win32 start-up.** shoji `windy-hal-m5` (run at 6af24c1, landed as aba890d) with stock-NT `wdhpc3.sys`, our WD33C93A miniport, on iris branch `spike/indy-nt-disk` (cdb2f640a): 777 reads and 167 writes to the NT disk, then STOP c0000143, DISPLAY_DRIVER.DLL missing, the same end point as the Origin 200. HAL text now appears on the Newport screen as well as serial B. iris's HPC3 ignored the channel endian bit on 8-bit SCSI streams, so a little-endian CPU saw each word byte-reversed; with the bit set, byte a now lands at lane a^3. That the reversed INQUIRY data caused the earlier STOP 0x7B is inferred. The CD's console font is 8x12, not 8x16, so the screen is 160 by 85 characters. The REX3 clear of a 1280x1020 screen outlasted the idle wait and lost the banner in 5 of 8 runs until the wait was lengthened.
  Boot log: [indy-nt-disk-serial-b.boot.txt](windy/indy-nt-disk-serial-b.boot.txt)
![NT STOP c0000143 on Newport](windy/indy-newport-stop-c0000143.png)
![HAL text on Newport from a throwaway build: 100 lines, a tab and a long line](windy/indy-newport-hal-text.png)
- **NT's clock and INT3 interrupts work on the Indy HAL.** shoji `windy-hal-m4`
  (12c2cf3) on iris: every RTC second held exactly 100 ticks, and sources raised
  with iris's new `ioc raise` reached vectors 0x21, 0x23, 0x29, 0x2d and 0x34 at
  IRQL 3 or 4. A forced spurious 8254 interrupt was counted, not fatal. The
  kernel calls `PCR.InterruptRoutine[irql]` with the trap frame in s8 and the
  slot's own value in a0, on both IP22 and IP27. On iris's cycle-counted clock
  Count and the 8254 agree, but the MC refresh counter still follows host time.
- **NT 4.0 boots our Indy HAL to STOP 0x7B.** shoji `windy-hal-m2` (74a1bfb)
  under devarc-indy on iris's R4400SC Indy printed its MC, IOC and Count banner,
  then the kernel reported 1 processor and 238 MB and stopped at
  INACCESSIBLE_BOOT_DEVICE. Count measured within 0.02% of 75 MHz over six runs.
  The kernel calls the cache sweep routines before `HalInitSystem`, so cache
  geometry cannot live in phase-0 state. The R4400SC's secondary cache needs a
  type-7 node in the ARC tree, or the PCR reports size 0. Page colours must keep
  virtual address bits 14:12, which the R4400SC records as PIdx, or `memmove`
  takes DATA_COHERENCY_EXCEPTION. The kernel zeroes Count after phase 0, so
  Compare must be parked again in phase 1. With `--cpu r5000` the kernel loops
  in nested TLB refills before phase 1; the cause (kernel, iris model or the
  generic R4000 path) is not yet known.
- **NT reaches its kernel on an emulated Indy with SGI's PROM still in the
  chain.** On iris (shoji `devarc-indy` af4b9d3, iris `spike/indy-devarc`
  9988a8105) the stock 5.3 PROM booted our big-endian stub, which staged the
  layer and RAM disk and moved a bank to 0. The PROM's own flip routine switched
  the CPU, and osloader made all 13 Jazz-trace ARC calls and entered the kernel.
  iris hid a bank placed at 0 behind the old low alias for KSEG0 and instruction
  fetch until fixed.
- **Stock i8042prt takes the Jazz layout from one port range** (command at
  base+1). An Indy needs two one-byte Port descriptors.
- **NT's real osloader ran on an emulated Indy under SGI's own PROM.** On iris a
  big-endian stub moved a memory bank to physical 0, the PROM's flip routine made
  the CPU little-endian, and osloader ran at 0x600000. It made 11 of the 13 Jazz
  firmware calls in order and read the kernel and HAL, then rejected the CD's
  SYSTEM hive, which is probably the setup hive. osloader copies structures with
  LDL/LDR/SDL/SDR, so unaligned 64-bit loads must work little-endian.
- Cross-reference: the Indy's bi-endian chips next to the O2's are in [windo2.md](windo2.md#2026-11-23).

## Early attempts

Each entry is one run or one fix, oldest first. Times are the evidence folders' file times where the run did not record its own.

- **Indy HAL on iris, milestone 2: STOP 0x7B.** shoji `windy-hal-m2` (74a1bfb) on iris's R4400SC Indy printed its banner and stopped at INACCESSIBLE_BOOT_DEVICE, the expected missing-disk bug check. No log or screenshot from this run is in the evidence set, so this entry rests on its commit message alone.
- **2026-11-23 02:24 to 02:29, the Seeq 8003 miniport (windy/net, 0a24e42 and 961bd24).** The evidence folder for this work holds 17 page scans of the SEEQ 8003 datasheet and no screen or log of a run. The scans are vendor material, so they are not copied here.
- **2026-11-23 09:20, STOP 0x2B on the Indy HAL.** The windy-m5 run series on iris, R4400SC, Count 75,002,999 Hz. The banner "Windy HAL (IP24 Indy)" is followed by `STOP 0x0000002B` (PANIC_STACK_SWITCH) with the HAL at 0x80187000 and IRQL 8, with the SCSI and disk drivers loaded. Screenshot: [indy-stop-2b-ps-stack-switch-20261123.png](windy/indy-stop-2b-ps-stack-switch-20261123.png). Commit: not recorded. The folder README names windy-hal-m5 (6af24c1) for milestone 5, which may or may not be this build (unsure).
- **2026-11-23 09:36 to 09:47, Newport text, milestone 3.** A throwaway HAL build (not committed) wrote 100 lines, a tab and a 200-character line. The scroll and wrap test shows lines 58 to 99 at the bottom, the tab expanded and the wrap at column 160, then the same STOP 0x2B. Screenshot: [indy-newport-hal-text.png](windy/indy-newport-hal-text.png). The Win32 start-up stop with STOP c0000143 (DISPLAY_DRIVER.DLL missing) is [indy-newport-stop-c0000143.png](windy/indy-newport-stop-c0000143.png).
- **2026-11-23 09:47, NT boots from the SCSI disk, milestone 5.** The iris spike/indy-nt-disk cdb2f640a with shoji windy-hal-m5 (6af24c1) boots the installed disk to the same Win32 start-up stop, STOP c0000143. Serial channel B, ARC trace lines removed: [indy-disk-boot-serial-b-20261123.boot.txt](windy/indy-disk-boot-serial-b-20261123.boot.txt). Screenshot: [indy-newport-stop-c0000143.png](windy/indy-newport-stop-c0000143.png).
- **2026-11-23 13:36, NT's display on the Indy, milestone 6: three stops.** iris spike/indy-nt-display 396761542 (the ps2 key delete is 6c7ada240) and the shoji windy-m6 build. The runs failed in three ways before the logon screen was reached:
  - STOP 0x0A with the shadow buffer at 0x0FEC0000, which is not 1 MiB aligned, so the framebuffer drew over other memory. Screenshot [indy-stop-0a-misaligned-shadow-20261123.png](windy/indy-stop-0a-misaligned-shadow-20261123.png). The iris `mem` dump at the run's end shows 0x06 bytes from 0x0FE00000 upward and zeros at 0x0FFFF000: [indy-shadow-fill-0x06-20261123.txt](windy/indy-shadow-fill-0x06-20261123.txt).
  - STOP 0x0A at 0xFFFE0000 at IRQL 6. The HAL's page-flush window was evicted by a tlbwr. Screenshot [indy-stop-0a-page-flush-20261123.png](windy/indy-stop-0a-page-flush-20261123.png).
  - STOP 0x1E (c0000005) in Serial.SYS once Win32 ran, before the service was disabled. Screenshot [indy-stop-1e-serial-sys-20261123.png](windy/indy-stop-1e-serial-sys-20261123.png).
  The acceptance run's serial log, raw with ARC trace lines: [indy-logon-serial-b-raw-20261123.boot.txt](windy/indy-logon-serial-b-raw-20261123.boot.txt).
  The first logon and desktop screens of this build are not clean. The logon screen shows the Service Control Manager box "At least one service or driver failed during system startup" ([indy-nt-logon.png](windy/indy-nt-logon.png)), and the desktop shows the 16-bit Windows subsystem error that the hidden WOW console could not create its temp file ([indy-nt-desktop.png](windy/indy-nt-desktop.png)).
- **2026-11-23 21:45, System Properties on the Indy (windy-props run, 84 captures).** The run went from the SCM box (the same image as [indy-nt-logon.png](windy/indy-nt-logon.png)) to the System Properties General tab. The gold standard is [indy-sysprops-general-20261123.png](windy/indy-sysprops-general-20261123.png): Microsoft Windows NT 4.00.1381, MIPS-R4400, SGI-IP22, 262,144 KB RAM. The notebook's [indy-nt-system-properties.png](windy/indy-nt-system-properties.png) is a different file and was not compared pixel for pixel (unsure whether it shows the same screen). Only the first and the gold captures were reviewed; the other 82 were not. Commit 6ee7be8 records the result.
- **2026-12-23, NT from devarc's own flash on the Indy.** `devarc/build.sh ip22rom` makes a whole 512 KiB PROM image: our little-endian reset path, devarc's `ip22chain` layer and a video timing table of our own, with nothing of SGI's. `indy-rom-desktop` (`indy-le-prom-desktop` from that flash, on a disk an earlier `indy-setup` made) passed, and `indy-rom-blank-iso-setup` (`indy-blank-iso-setup` from it) installed NT from the SGI CD onto a blank disk, answered by key, with 39 of 39 install assertions. iris was the release build (`indy-nt-fixes` 7407a75d merged with `indy-little-endian` d882046e). The host was loaded (load average 130 to 470), which showed two faults that are now fixed: the PROM's Newport wait was bounded by a poll count and gave up while iris's draw thread was held off, leaving NT's text screens over noise, and Setup dropped keys the check sent while a page was drawing. The stock PROM's `indy-setup` also failed once on that load, after its restart, and was not investigated. The timing table has no syncs and no clock values, so only an emulator shows a picture, and an R5000 does not start. Boot log: [indy-rom-blank-install-20261223.boot.txt](windy/indy-rom-blank-install-20261223.boot.txt). Desktop: [indy-rom-desktop-20261223.png](windy/indy-rom-desktop-20261223.png).
- **2026-12-23 to 24, four gaps in devarc's Indy flash.**
  - *Video timings.* The flash's table now holds VESA DMT 1280 x 1024 at 60 Hz (108 MHz) and 75 Hz (135 MHz) with composite sync and real clock words, in place of zeros ([sources and unknowns](../../ip22/prom/README.md#the-little-endian-build)). Not tried on a monitor.
  - *Byte order.* A big-endian start on an R4000 or R4400 now rewrites the CPU-config EEPROM and resets through `WR_ST`, so nothing is typed at SGI's PROM first. Serial log of a start from EEROM word 0 0x7fff: [indy-rom-byte-order-switch-20261224.boot.txt](windy/indy-rom-byte-order-switch-20261224.boot.txt). An R5000 is not switched: iris starts every R5000 big-endian, so the sequence could not be checked.
  - *`indy-setup`.* The run that failed after its restart was cut off by the bootcheck: a later stage had lowered the whole run's time budget from 4200 s to 1800 s while Setup was still working. With that fixed, the next run stopped in text mode with `0x4, 0xc000000d` at a load average over 300 ([serial log](windy/indy-setup-video-init-failure-20261223.boot.txt)): `newport.sys` gave a busy engine 100,000 polls, which is no measure of time. One run with iris pinned to one CPU did not repeat it, so that iris's draw thread was held off is inferred. It now stalls between polls for up to a second.
  - *Result.* `indy-setup` passed with 13 of 13 install assertions, and `indy-rom-desktop` passed on its disk.
- **2026-12-29, the Express screen copy.** `gr2.dll` now sends the console
  microcode's `RECTCOPY` when the loaded pair has it: the PROM's pair, which
  `irixfw` cuts from the 6.5 media's `ide.IP22`. With the IRIX kernel's pair it
  declines every copy, as before. On iris `v2026.12.29`, `indigo2-express-gdi`
  and `indigo2-express-gdi-kernel` drew the same scene and bar hashes, those
  `framebuf.dll` gives. The scene's 1,000 screen copies went 986 to the board
  and 14 (overlapping) to the mirror with 11,133 FIFO stores, against 226,570
  stores with none on the board for the kernel pair. `indigo2-express-stop` and
  `indigo2-express-gl-scene` passed on the PROM pair's disk. The driver sends the
  PROM pair's operands to slot 0, as the PROM does; whether that pair also takes
  them at slot 479 is unknown, as is the copy on hardware. The first install on
  the new pair failed only because the check file still named the kernel pair's
  file sizes. Boot log:
  [indigo2-express-copy-20261229.boot.txt](windy/indigo2-express-copy-20261229.boot.txt).
  Scene: [indigo2-express-copy-20261229.png](windy/indigo2-express-copy-20261229.png). With the test
  bench holding the PROM's pair, `indigo2-express-gdi`, `-gdi-kernel`,
  `-desktop`, `-poweroff` and `-blank-iso-setup` (39 of 39 install assertions)
  passed.

## 2027-01-01, scene and STOP screen on Indigo2 IMPACT

- `indigo2-impact-setup` (new answer set `ip22/setup-indigo2-impact`), `indigo2-impact-gdi-scene` and `indigo2-impact-stop` passed on iris
  `v2026.12.31` with a Solid IMPACT: the scene twice, the other two once. All three started from the little-endian PROM.
- The scene's screen is the one the Origin 2000 and Octane IMPACT checks record at 1280 x 1024 x 32, which is what the all-punting driver draws
  there; that driver was not run on this board. The driver counted 11,655,420 board stores, exactly twice the Origin 2000's 5,827,710: a GIO
  packet is two 32-bit stores. `mgras.dll` takes no pointer, so GDI draws the arrow.
- The STOP screen's text hashes are Newport's.
- The first STOP run failed on the check file only: it expected the `mgras.sys` line before NT's processor banner, which comes first.
- Not run: OpenGL (`mgrasgl.dll` is registered by Setup), microcode download, two engines or two boards, hardware.
- Boot logs: [Setup](windy/indigo2-impact-setup-20270101.boot.txt), [scene](windy/indigo2-impact-gdi-scene-20270101.boot.txt),
  [STOP](windy/indigo2-impact-stop-20270101.boot.txt). Screens: [desktop](windy/indigo2-impact-desktop-20270101.png),
  [scene](windy/indigo2-impact-gdi-scene-20270101.png), [STOP](windy/indigo2-impact-stop-20270101.png).

## 2027-01-02, OpenGL scene on Indigo2 IMPACT

- `indigo2-impact-gl-scene` passed twice on iris `v2026.12.31` with a Solid IMPACT, on the disk `indigo2-impact-setup` made again in the first of
  those runs. `mgrasgl.dll` draws on the CPU and the board draws solid fills; no microcode is loaded.
- The frame and window hashes are the Origin 2000 and Octane IMPACT ones, and the span counts also the Express check's. The store counts are 18,924
  and 14,208, twice the Origin 2000's 9,462 and 7,104, as a GIO packet is two 32-bit stores.
- `bootcheck verify` on the first run's outputs failed each of three altered copies of the check: the Origin's store count, a wrong frame hash and the
  Express window hash.
- Not run: the board's own OpenGL path, microcode download, two engines or two boards, hardware.
- Boot log: [scene](windy/indigo2-impact-gl-scene-20270102.boot.txt). Screen: [scene](windy/indigo2-impact-gl-scene-20270102.png).

## 2027-01-02, byte-lane probe on Indigo2 IMPACT

- The HAL and `mgras.sys` now find the board's byte-lane rule themselves (`gio::probe_lane`). `indigo2-impact-blank-iso-setup`,
  `indigo2-impact-setup`, `-gdi-scene`, `-gl-scene` and `-stop` passed once each on iris `v2026.12.31`, the last three on that Setup's disk. The HAL
  printed `IMPACT byte-lane rule: Through` on every NT start, and at the STOP screen it probed again after the driver had used the board.
- iris keeps the privileged flag set and clear registers as a pair on one flag word, reads that word at either address and decodes words at their own
  address. So the runs show the probe works under the little-endian-bit rule. The fixed-lane rule, a board that changes rule when it is configured,
  one whose loads and stores differ, and the refusal have host tests only.
- The driver's store count in the GDI scene is unchanged, 11,655,420.
- An earlier build of the day passed Setup and the GDI scene too. It probed once after both configuration words and did not check loads on their own.
- Not run: two engines or two boards, hardware. No real board has run either rule.
- Boot logs: [scene](windy/indigo2-impact-lane-probe-gdi-scene-20270102.boot.txt), [STOP](windy/indigo2-impact-lane-probe-stop-20270102.boot.txt).
  Screens: [scene](windy/indigo2-impact-lane-probe-gdi-scene-20270102.png), [STOP](windy/indigo2-impact-lane-probe-stop-20270102.png).
