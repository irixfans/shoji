# Known issues

## All machines

- STOP 0x0000000A on a machine with two or more processors, while Setup builds the disk. It hit 3 of 29 multiprocessor installs in the last test run. It is a fault in NT 4.0 itself. Start the install again.
- The same STOP 0x0000000A can stop a ready-made disk on a two-processor machine as it starts. It stopped 6 of 75 boots of an Origin 300 disk, five of them just after logon, where NT started a program of no use beside the desktop. Ready-made disks and unattended install CDs from 0.1.4 on turn that program off; blank-disk and attended installs do not. The sixth came before logon, while NT's services started, and can still happen. Restart the emulator; the disk is not damaged.
- STOP 0x0000003B while a two-processor machine starts. It is a fault in NT's `win32k.sys`, common with a single-threaded emulator. Restart.
- The same STOP 0x0000003B can stop a ready-made disk before the logon box if Linux gives QEMU transparent huge pages for the guest's memory. The install guide's commands prevent that where `/sys/kernel/mm/transparent_hugepage/shmem_enabled` shows `[never]` or `[deny]`. In 20 boots each on the Origin 350, Tezro and Onyx 350, it stopped none with those commands, against 7, 5 and 3 with `-m` in their place. It can still happen with these commands: restart the emulator.
- Setup can stall on a busy host. Click the Setup window. On the licence page, press Page Down again until F8 is offered.
- An attended install does not detect the network adapter. Press Start Search, then Select from list, and pick the SGI adapter.
- The ready-made disks and unattended installs have no Administrator password. Set one before you connect them to a network.
- NT Server is not supported.
- The ready-made disk commands have been followed by hand, from the published downloads, on the Indy and Origin 300 only.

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
- With two nodes, Setup can stall at its last step. Start the install again.
- Sound recording is unreliable.
- A blank disk cannot take an unattended install. Use the disk `sgimkiso --disk` writes, or answer Setup's questions.
- No drawing or OpenGL test of IMPACT or InfiniteReality has passed.
- No USB driver, and no way back to IRIX.
- The rebuilt PROM does not start the Origin 2000.

## Origin 300 family

- Network, serial, USB and sound fail in some runs, mostly on the Onyx 350.
- Desktop drawing tests pass on the Fuel and Tezro VPro boards. OpenGL runs on the processor, not on the board.
- No sound recording, and no sound at all on the Origin 300.
- A Tezro with 4 GiB shows 4080 MB. NT 4.0 sizes its nonpaged pool from the total and stops with STOP 0x0000000A from 4092 MB on.
- An Onyx 350 with 8 GiB shows 8188 MB in NT's boot line, or 8180 MB where the display takes 8 MB for its frame. Programs count memory in 32 bits and see 4092 MB, so a machine with less than about 8176 MB to give stays at 4080 MB. An Origin 350 or Tezro above 4 GiB follows the same rule, and neither has been run. It also takes a registry that leaves `NonPagedPoolSize` at 0 or sets it between 256 KB and 96 MB; text-mode Setup stays at 4080 MB. Setup made an 8 MB pagefile on the Onyx 350; set its size by hand. What a crash dump, and the dump's pagefile check, do at this size is unknown: not run.
- An Origin 350 with 2 GiB shows 2044 MB. NT's `savedump.exe` cuts off a large crash dump that does not end on a whole 4 MB, so the firmware keeps back up to 4 MB when the dump would be between 1 and 2 GiB.
- A Tezro or Onyx 350 with 4080 MB leaves no `MEMORY.DMP` after a STOP. NT 4.0 cannot copy a crash dump of 2 GiB or more out of the pagefile.
- The Onyx 350 does not always reach the desktop. Restart.
- A four-processor install on the Tezro or Onyx 350 has hung or stopped with STOP 0x3B. Install with `-smp 1`.
- In the last test run the Onyx 350's VPro install left the screen black.
- No drawing or OpenGL test has run on the Onyx 350's InfiniteReality4.
- The rebuilt PROM route has passed only from the test script.
- After an unattended install only the onboard Ethernet port uses DHCP. Set up a second adapter in the Network applet.
