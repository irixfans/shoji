# Known issues

Everything below was seen in an emulator. None of it has been checked on real hardware, and the real machines may differ. The test names
are the automated boot checks in `tools/bootcheck/checks` of the source archive.

## What you must supply or build

- **Your own Microsoft CD.** Only the final NT 4.0 Workstation build for MIPS (4.0.1381 with Service Pack 1) is supported. `sgimkiso` warns on any other
  build and goes on. NT Server is not part of this preview. Some Server installs passed in the emulator, but the release does not document or support them.
- **Your own SGI PROM image** for every route that starts from or rebuilds SGI's PROM. The release holds no SGI PROM image, but the rebuilt PROMs still carry SGI-derived code and data ([our own PROMs](#our-own-proms)). The Indy needs its IP24 PROM, the
  Origin 200 and 2000 their 6.156 PROMs (and the Origin 2000 its base I/O PROM), and the Origin 300 family its 6.210 PROM. The O2's PROM needs
  none.
- **There is no one-command launcher.** The emulator command lines in the install guides are the test harness's with its scripting removed. They have
  not been typed in by hand. The harness itself, `tools/bootcheck/boot`, is in the source archive and is the reference.
- **The emulators.** The Indy needs the iris build in the release: upstream iris lacks the little-endian Indy and the NT fixes. The O2 needs a QEMU with the
  O2 flash model, which is still in review: until it lands the O2's checks run with `-icount`, and one of them (`o2-r10000-prom-desktop`) needs it for a separate reason. The Origin 200 and 2000 need a QEMU that reads a little-endian CPU's node flash a doubleword at a time and, on
  the Origin 300 family, one with the little-endian PIC.

## Reliability

- Several checks passed in one run and failed in the next, and nobody has found why: two-processor starts on the Origin 200 and 2000, the Onyx 350's desktop,
  and the network, serial, USB and sound checks of the Origin 300 family. Expect an occasional bad boot.
- Under heavy host load, a blank-disk install can stall because Setup's window loses focus. On the Origin 300 it stopped at the network page in 8 of 12
  runs with about 20 jobs running at once and in none of 13 at 5 to 8 jobs. The cause is a Setup window left inactive, so the check now clicks the page first; do the same by hand. Text mode can also lose keys: if it stays on
  the licence page, press Page Down again until F8 is offered.
- **STOP 0x0000000A on a machine with two or more processors.** A blue screen, `STOP: 0x0000000A (0x00000000, 0x00000002, 0x00000000, ...)`,
  about one start in fifteen to twenty-five, usually around the logon screen. It is a timing fault in NT 4.0's own kernel, not in our HAL or drivers,
  and was seen on the Octane, Octane2, Origin 200, 2000, 300 and 350. Restart the machine. It can also stop Setup; start the install again if it does.
- **STOP 0x0000003B while a two-processor machine starts.** A blue screen before the logon screen, from a start-up ordering fault in Windows's own
  graphics code (`win32k.sys`). With a single-threaded emulator it happens on most starts; with the multi-threaded mode, which the checks use and you
  should use, it is rare: about once in 64 starts of the Origin 200 on a heavily loaded host, and seen once on the Origin 300. Restart the machine.
- The Tezro's and Onyx 350's four-processor installs fail (`tezro-setup` hangs in GUI mode, `onyx350-setup` stops with STOP 0x3B on the first boot). The
  one-processor installs, which the family CD's checks use, pass.
- Setup through SGI's PROM and the chain loader has run on the Origin 200 with one processor and on the Origin 300. The other machines install on the bring-up firmware.

## Missing or limited, by machine

- **Indy.** The Newport display runs at 1280 x 1024 with 8 bits per pixel only. Shut Down passed in some runs and stopped one word short of
  "computer." in others. The serial check passed on an earlier iris build and has not run on the one in the release. The R5000 board does not start: devarc's flash says on the serial console that it cannot switch it.
  Sound plays and has a volume control and no recording. There is no USB, because the Indy has none. Dual boot back to IRIX fails.
- **O2.** OpenGL is software,
  tested on a few scenes. The playback check for sound is out of date, so only the driver install counts. There is no USB driver. The blank-disk install runs
  only on the bring-up firmware, because the PROM's layer cannot write the disk.
- **Origin 200 and 2000.** Most checks draw on a plain framebuffer (the RAD4) or a VGA card, with NT's own software OpenGL. The blank-disk installs reach the desktop with a RAD4 board alone, with IMPACT and on the Onyx2's InfiniteReality pipe. The RAD4's Display Settings box used to open at 640 x 480 and refuse Enter until Test was pressed; the family CD now gives the board its default settings. Setup does not run unattended on a
  blank disk on any machine, because `arcinst` cannot stage the files unattended text mode needs. The way back to IRIX is not shown. There is no
  USB driver. Sound plays on a RAD1 and recording is unreliable. The Origin 2000's own PROM does not start yet.
- **Origin 300 family.** The Fuel's VPro has installed from a blank disk and is the only display (`fuel-vpro-blank-iso-setup`); the Tezro's and Onyx 350's VPro and the Onyx 350's InfiniteReality pipe install from a prepared disk. The other checks use a VGA card, and no drawing, OpenGL or STOP check of a board has a recorded pass in this release.
  Crash dump and profile have checks on some machines and none on others. The audio driver installs on every machine of the family and works only with a DM8 option board.
- **Octane.** Sound recording is wrong: `octane-audio` fails its recording without `-icount` while playback and volume pass. The recorded tones come back at the wrong level. A recording ring overrun is the likely cause, inferred and not observed.
- **O2, Indy, Indigo2 and Octane.** Setup's network page does not detect the Ethernet adapter on an attended install: the user picks the machine's SGI entry from Select from list.

## Our own PROMs

The rebuilt PROMs are a tech preview. An instruction-level translator makes them, and it is being replaced. Most of the code in an Indy, Origin or Origin 300
PROM is still SGI's, joined with ours over your own image. The O2's is built from our source and SGI's data files. Each Origin 300 family machine reached the desktop from its own PROM in one run, and the
Origin 200 in one run.

## Security

The unattended install gives the Administrator account an empty password and logs on by itself. Do not expose a guest installed that way to a network you do not
control.

## Real hardware

Nothing is known. In particular, whether a real PROM replays the mode word at reset, how real flash behaves when the chain loader rewrites it, and the byte order of a real
O2 CPU module are inferred or unknown. If you try any of this on a real machine, the most useful report says which machine, which release and which PROM version, and
attaches the serial log.
