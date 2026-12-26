# vixnt notebook: the Visual Workstation loader

## 2026-11-27: the loader's first three milestones (print, read files, map the images)

Written on 2026-11-28. Milestones 1 to 3 landed before the notebook started and the runs their commits describe left no boot log or screen in the repository, so the bullets below give what the commits record, and the last bullet is a fresh run of the milestone 1 and 2 check.
All runs were on the `visws540` model with PROM 1.1005, not hardware.

- **Milestone 1** (`079db35c`, `cce0d43d`, `334805fe`, `53581a24`): a Rust `no_std` PE that links with `lld-link`, starts at `0x300000` as an ARC client, prints argc, `argv[0]` and `OSLoadOptions` on the PROM console and on COM2, waits five seconds and returns. The commit records two runs with identical screen-crop hashes and a run with a zeroed file that failed as it should. The PROM started all three image forms tried (plain PE, headerless PE, first section at RVA 0) at ImageBase plus the entry RVA, so the loader ships as the plain PE. `boot-check` then required the loader's own `exit status 0` line on COM2, because the PROM's "Client program exits" text shows in some runs and not others. With `--nocd` the check fails on `exit status 8`, as intended.
- **Milestone 2** (`fee56a93`, `9844174c`, `f550f025`): file reading three ways, through the PROM by name, through `ntarc`'s FAT reader on the raw partition and through its ISO 9660 reader on the CD, with size and CRC-32 compared against numbers the host works out. `--corrupt fat|iso` flips one byte after the expected values are taken and the check fails for both. A read-write open of a FAT file returned status 0 here where an earlier survey on the Windows 2000 disk got 21: unexplained, printed and not judged.
- **Milestone 3** (`a883fe7f`, `6fd6b627`): the kernel, HAL and their imports mapped as PE images, relocated and snapped, checked against a second PE reader on the host (`hostpe.py`). A Windows 2000 SP4 disk loads kernel, HAL and boot video with no unresolved import. XP SP3's kernel on the same disk leaves exactly three unresolved imports, the queued spin lock routines SGI's HAL does not export, and the loader returns status 15.
- **Rerun on 2026-11-28: `boot-check` of milestones 1 and 2 passed on its second run.** `tools/build -w DIR loader-x86` on `main` `f77fb950` (every image check ok), QEMU `visws540` from the `visws540-guests` build (`f3602e93736`, `build-fast`), PROM 1.1005, a flash image made with `visws-prom-env` as the loader's README gives it (`/selftest`), the host's `mtools` and `xorriso`. The second run: COM2 shows the banner, the three `m2` file reads (`prom`, `fat`, `iso`) equal to the host's size and CRC-32, the spot reads, the past-the-end reads (status 17, count 0), the missing file (status 14) and `arcldrxp: exit status 0` ([COM2 log](visws/loader-m2-selftest-20261128.com2.txt)); the PROM console shows the same lines in a blue box ([screen](visws/loader-m2-selftest-20261128.png), viewed) and the Welcome menu returns after the five-second hold.
  **The first run failed two checks and is kept:** the COM2 side passed, but the PROM-console crops did not match, and the saved screen at that moment is the PROM's blank background with no loader text ([screen](visws/loader-m2-selftest-first-attempt-blank-20261128.png), [COM2 log](visws/loader-m2-selftest-first-attempt-20261128.com2.txt): the loader's output appears twice, so it ran twice in that boot). The README says the PROM's start-up timing varies and a failed run is worth one rerun; I did not find what moved. One failure in two runs, no rate.
  The PROM did not print its "Client program exits" text in either run, as the README says happens. Not rerun: `--m3` and `--m4`, which need a Windows 2000 disk image (I did not look for one); the milestone 3 and 4 evidence stays the COM2 log and screens below.

## 2026-11-27: Windows 2000 starts through our own loader (milestone 4)

The loader in [`visws/loader`](../../visws/loader/README.md) now builds the Windows 2000 loader parameter block and calls the kernel.
The archived SP4 disk reaches its desktop through it on the `visws540` model (PROM 1.1005), and `winmsd` there reads as it does under
SGI's own `arcldr.exe`.

- Boot log of the loader up to the jump (COM2, run stopped at the kernel's first instruction): [w2k-our-loader-m4.com2.txt](visws/w2k-our-loader-m4.com2.txt).
- Desktop through our loader: [w2k-our-loader-desktop-20261127.png](visws/w2k-our-loader-desktop-20261127.png).
- System Information (`winmsd`), ours and SGI's loader's: [ours](visws/w2k-our-loader-winmsd-20261127.png), [SGI's](visws/w2k-sgi-loader-winmsd-20261127.png).
  Both show `System Model SG540`, `BIOS Version PROM Version 1.1005.SGI`, Windows 2000 Professional 5.0.2195 SP4; 284 of 307,200 pixels differ.
- The field-by-field diff of the two blocks at the kernel's first instruction: [w2k-block-diff-20261127.txt](visws/w2k-block-diff-20261127.txt).
  176 rows: 140 equal, 36 expected-difference, 0 different.
- A deliberately wrong boot device name in the block: [the kernel's stop screen](visws/w2k-our-loader-stop-7b-20261127.png), `0x0000007B`.

What took the time, in order, and what was wrong at first:

1. The block's lists point at each other and into the heap, so a diff by address is useless. The diff walks both blocks and compares
   what they hold; only placement differs.
2. A boot driver's `Tag` field in SGI's block is not the registry's `Tag` value but its 1-based position in the group's
   `GroupOrderList` (PartMgr's tag 2 shows as 11). The first reading, the raw value, gave the right order and the wrong field.
3. SGI's list has `Fastfat`, whose `Start` is 4 in the hive: the loader adds the boot volume's file system driver itself, with no tag and
   error control 3.
4. The SYSTEM hive in SGI's memory differs from the file in 3,194 bytes, all in key nodes: volatile subkey counts and lists cleared,
   and a scratch word. Ours clears the volatile fields and leaves the scratch word; the desktop is reached with that, and the diff does not compare the word.
5. The kernel and HAL's load counts are one more than their importers' count, a dependent's is exactly the count.
6. The OEM font pointer is not the file but its font resource.

The first run of the whole thing, with those facts in, reached the desktop.

## 2026-11-27: Windows XP's loader block, and where XP stops (milestone 5)

The loader builds the block XP SP3's kernel reads (a 0x40-byte extension) when the kernel image says 5.1. No installed XP disk exists, so the
test disk is the Windows 2000 SP4 disk with XP's kernel and files swapped in and the earlier experiment's patched HAL (the stock
`halborg.dll` lacks three imports XP's kernel needs; the loader stops with status 15 on it, as SGI's stops with 7). Details are in the
[loader README](../../visws/loader/README.md).

- Field-by-field diff against SGI's loader on the same disk, at the kernel's first instruction: [xp-block-diff-20261127.txt](visws/xp-block-diff-20261127.txt).
  189 rows: 146 equal, 43 expected-difference, 0 different. Milestone 4's rules held for XP unchanged; only the extension differs
  (SGI builds Windows 2000's 0x28 bytes, version 5.0).
- Both loaders stop the same way: with the test HAL's stub section on its own page, `STOP: c000021a`, the Session Manager Initialization process
  ended with 0xc0000005 ([ours](visws/xp-our-loader-stop-c000021a-20261127.png), [SGI's](visws/xp-sgi-loader-stop-c000021a-20261127.png)). With the stubs
  sharing a page with the end of the HAL's discardable sections they double-fault instead (`STOP: 0x0000007F (0x8, ...)`, identical saved state under
  both: [ours](visws/xp-our-loader-stop-7f-20261127.png), [SGI's](visws/xp-sgi-loader-stop-7f-20261127.png)).
  A bad boot device gives `0x0000007B` through ours: [screen](visws/xp-our-loader-stop-7b-20261127.png).
  Boot log of the loader up to the jump: [xp-our-loader-m5.com2.txt](visws/xp-our-loader-m5.com2.txt).

What was found, in order:

1. Run through milestone 4's code unchanged, SGI's loader and ours already agreed on everything but the extension and its minor version.
   The XP kernel reads two extension words (`+0x28`, `+0x2c`) with no size test, so under SGI's loader it reads heap addresses there.
2. The first bug-check capture broke on `KeBugCheckEx` and saw nothing: a double fault calls the kernel's internal routine behind it
   directly. The harness now breaks on the target of the call inside `KeBugCheckEx`.
3. The first comparison of the two stops failed on the second parameter, which for a double fault is the task-state segment's address
   (placement). The comparison now lets an address in both match.
4. The double fault is not the loader's: it is the same under SGI's, repeats with other load options, and also on an older QEMU build.
5. Cause of the double fault (found the same day): the test HAL's added stub section shares its first page with the end of `.reloc`, and the kernel
   frees that page with the HAL's initialisation pages. Every spin lock then faults on the stub, the fault handler takes a lock, and the stack runs out
   (about 49 nested trap frames). A page-aligned section gives the session-manager stop `0xC000021A` the earlier experiment saw. Why the earlier
   experiment's QEMU build did not fault with the unaligned stubs is not known.

## 2026-11-27: a stock XP hive, and XP's desktop through our loader

A real XP SP3 install (on a PC machine, then given the visws540 disk layout, SGI's patched HAL and boot video and XP's multiprocessor kernel;
recipe in the evidence note `visws-xp-transplant-20261127`) boots to its desktop through our loader with its own SYSTEM hive: 2.9 MB,
format 1.5, `lh` subkey lists, a big-data value. SGI's loader cannot read that hive (status 14). The desktop and the field diff against SGI's loader
(on the compact format 1.3 version of the same registry, the only one SGI's reads): [desktop](visws/xp-install-our-loader-desktop-20261127.png),
[diff](visws/xp-install-block-diff-20261127.txt) (195 rows: 147 equal, 48 expected, 0 different).

What was wrong, in order:

1. With the hive over 2 MB, first fit put it on the kernel's preferred base. The kernel relocated and the processor shut down in its start-up.
   The kernel now loads before the hive, so nothing takes its base. The diff used to call any kernel base "placement"; it is a row of its own now.
2. With the kernel at its base the same boot still triple-faulted, in a different place. A write watch on the PROM's GDT showed a kernel routine
   storing a pointer in every page from 0x80cc1000 up, over the GDT at 0x80d5f000 (selector 0x10 became 0x80cc1000). That is the non-paged pool
   being built in the free pages above the highest loader page rounded to 4 MB (12 MB here), where only 0x100 pages were free before the
   PROM's pages at 0xd00. LoaderPagesSpanned (0x1000, SGI's value) did not move it.
3. SGI's loader, on a hive it can read, puts the hive right after the kernel and the modules that do not fit below it at 16 MB and up. First try:
   modules above 16 MB with the hive by first fit (so at 18 MB): bug check 0x0A, then 0xBE on a repeat (memory corruption, a different stop each time).
   Inferred, not shown: the pool again started over the hive's tail. Second try, the hive at 1 MB if it fits and otherwise right after the kernel
   as SGI's: the desktop. First fit skips 0x400 to 0x1000 until nothing else is free.
4. `boot-check --m5-boot` read the bug check at the kernel's link base, so a relocated kernel made it report `STOP: 0x00010000`, which is not one.
   It takes the base from the loader's log now and says "the guest stopped at EIP" for any stop that is not a bug check.
5. On the real install SGI's block has an INF image the loader never passes: `\WINDOWS\inf\biosinfo.inf`. XP starts without it; the diff expects the
   three rows it causes.


## 2026-11-28: boot-check holds Esc until the PROM's menu shows (the milestone 1 and 2 flake)

The rerun above passed once and failed once. The cause and the timing measurements are in the commit message of
`vixnt/loader: hold Esc until the PROM's menu shows in boot-check` and the [evidence README](visws/boot-check-hold-esc-evidence-20261128.md)
it cites (host paths removed; the runs and screens it describes are not copied). The check now holds Esc until the Welcome menu is drawn and requires the loader's banner exactly once on COM2.

- Run 1 and run 2 of the patched `boot-check` on `origin/main` `ab2a7b8e`, `tools/build -w DIR loader-x86` (`loader.exe` built from that tree), QEMU `visws540-guests` `build-fast` (`f3602e93736`),
  PROM 1.1005, flash image made with `visws-prom-env` as the loader's README gives it (`/selftest`): both passed, 24 s and 20 s. The saved COM2 logs
  and loader screens of the two runs are byte-identical, and neither has the PROM's "client status 0" line (the PROM's console was not saved), so
  the saved files cannot tell the runs apart or show their timings. Saved: [run 1 COM2 log](visws/loader-m2-hold-esc-run1-20261128.com2.txt),
  [run 1 loader screen](visws/loader-m2-hold-esc-run1-20261128.png), [run 2 COM2 log](visws/loader-m2-hold-esc-run2-20261128.com2.txt),
  [run 2 loader screen](visws/loader-m2-hold-esc-run2-20261128.png).
- Not run: `--m3`, `--m4` and `--m5`, which use the same key sequence through `press_boot_keys` and need a Windows disk.

## 2026-11-30, the rename to visws, two loader fixes and the first x86 sound run

Written from the commit messages on `main`; no guest was run for this entry.

- **Rename.** The directory is `visws` and `vixnt` stays the name of the project only, so no file, crate, image or directory carries it. The tree, this notebook and the two loader specifications moved by `git mv` (`a4be4727`), the crate is `visws-loader` and the image `arcldrxp` (`31e33bf8`), and the links and documented commands follow (`77dedc2b`). Recorded runs keep the old names they quote: the COM2 logs and the Esc-hold evidence README still show the old image and console lines.
- **Loader fixes.** XP's double fault (`0x7F`) on the test disk was the disk's HAL, not the loader: the stub section sat on the page XP frees after start-up. The loader's README names the page-alignment script and the date of the experiment build that is gone (`1a3c24db`, `5e1f9a93`). `clear_volatile` walked to the end of the hive file and read the zero slack a real XP SYSTEM hive leaves after its last bin as a bin, so it returned an error; it now stops at the length in the base block (`70eab12d`). The loader has host unit tests for the hive code, run by the `loader-x86` step, and the slack test fails without the fix. No guest run followed either fix.
- **Hand-over from the Visual Workstation session.** The session's first guest run of the PCI audio board's driver on NT 4.0 SP4 found two driver bugs, recorded in the [Octane notebook](octane.md): the driver passed no registry path to the HAL, and every format played at 44.1 kHz. Both are fixed on `main` (`8edbe45d`, `506209c4`) and neither fix has run in a guest. The session's evidence is not in this repository.

## 2026-12-04, the fixed `rad1` driver on NT 4.0 SP4 and SP6a, both visws models: it loads unpatched and the rates are right, but the 44.1 kHz stereo tone breaks in 6 of 8 plays

Evidence: `visws-fanout1-da1100-rerun-20261206` (its README dates the runs 2026-12-04). The driver is shoji `20f889a3`, which holds `506209c4` and `8edbe45d` and no later `drivers/rad1` change. QEMU is the Visual Workstation integration branch at `0f42081b28ac` (not sgi-origami), TCG, one CPU, the card `sgi-rad1-pci`, host load 119 to 374. Four cells: SP4 on `visws320`, SP6a on `visws320` (winver reads "Revised Service Pack 6a"), SP4 on `visws540`, and SP4 on `visws320` with the card on the other PCI bridge.

- **Observed, loads.** In all four cells the driver installed through the Multimedia applet, restarted and printed `rad1: ready` with no binary patch. With the driver installed and no card the boot text says `rad1: no RAD1 on any PCI bus`, boot goes on to the desktop and there are no wave devices.
- **Observed, rates.** Through NT's ACM wave mapper, 22.05 kHz mono, 11.025 kHz 8-bit and 48 kHz each play at their own pitch. The first run's 44.1 kHz-for-everything fault is gone.
- **Observed, the failure.** The 44.1 kHz stereo tone was bit-exact in 2 of 8 plays and showed lost or repeated frames in the other 6. The traces tie the breaks to long gaps between the driver's position-register reads. Not settled: whether the gaps are host load or the driver's refill margin.
- **Inferred, from reading the driver.** The refill runs from a 10 ms deferred procedure call over a 46 ms ring with no overrun detection, so a stalled guest on a loaded host replays stale data. That fits the breaks. No run tested it on these guests. The Octane and Origin 2000 audio checks got a 64 KiB ring and an overrun count in the next lane (`rad1-margin-20261205`; their checks pass, with no "refills late" line on the Octane run); that driver change has not been run on a Visual Workstation guest.

