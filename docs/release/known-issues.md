# Known issues

## All machines

- STOP 0x0000000A on a machine with two or more processors, while Setup builds the disk. It hit 3 of 29 multiprocessor installs in the last test run. It is a fault in NT 4.0 itself. Start the install again.
- STOP 0x0000003B while a two-processor machine starts. It is a fault in NT's `win32k.sys`, common with a single-threaded emulator. Restart.
- Setup can stall on a busy host. Click the Setup window. On the licence page, press Page Down again until F8 is offered.
- An attended install does not detect the network adapter. Press Start Search, then Select from list, and pick the SGI adapter.
- The ready-made disks and unattended installs have no Administrator password. Set one before you connect them to a network.
- NT Server is not supported.
- No test has booted a ready-made disk in CHD form. The same firmware has booted raw disk files.
- The commands in these pages come from the test scripts. Nobody has typed them by hand.

## Indy

- Shut Down sometimes stops one word short of "computer." Close the emulator.
- No sound recording.
- An R5000 Indy does not start. Use an R4400.
- The display is 1280 x 1024 with 8 bits only.
- Serial has not been tested on the released iris build.
- Going back to IRIX fails.
- SGI's PROM with a chain loader does not work: the PROM switches the processor back to big-endian.

## O2

- Sound playback has no current passing test.
- Serial works in most runs. One failed receiving at 115200 baud.
- No USB.
- Going back to IRIX needs firmware that is not in this release.
- Without `-icount` the PROM's settings write can fail.
- The rebuilt PROM cannot write disks, so it cannot partition a blank one. Use the bring-up firmware for that. A disk installed this way has not
  been started with the rebuilt PROM.
- SGI's PROM with a chain loader does not work: the CPU module fixes the byte order.

## Origin 200 and 2000

- With two processors or two nodes, some starts fail. Restart, or use one.
- Sound recording is unreliable.
- A blank disk cannot take an unattended install. Use the disk `sgimkiso --disk` writes, or answer Setup's questions.
- No drawing or OpenGL test of IMPACT or InfiniteReality has passed.
- No USB driver, and no way back to IRIX.
- The rebuilt PROM does not start the Origin 2000.

## Origin 300 family

- Network, serial, USB and sound fail in some runs, mostly on the Onyx 350.
- No drawing or OpenGL test of any SGI graphics board has passed.
- No sound recording, and no sound at all on the Origin 300.
- On the Tezro, sound can repeat in short loops on a busy Linux host. QEMU asks for huge pages for its translated code, and the
  kernel can freeze the emulated processor while it makes them. Setting `/sys/kernel/mm/transparent_hugepage/enabled` to
  `never` avoids it. The next QEMU release fixes it.
- The Onyx 350 does not always reach the desktop. Restart.
- A four-processor install on the Tezro or Onyx 350 has hung or stopped with STOP 0x3B. Install with `-smp 1`.
- In the last test run the Onyx 350's VPro install left the screen black.
- The rebuilt PROM route has passed only from the test script.
- After an unattended install only the onboard Ethernet port uses DHCP. Set up a second adapter in the Network applet.
