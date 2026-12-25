# Known issues

Everything here was seen in an emulator. Nothing has been run on real SGI hardware.

## All machines

- STOP 0x0000000A on a machine with two or more processors, about one start in 15 to 25. It is a fault in NT 4.0 itself. Restart.
- STOP 0x0000003B while a two-processor machine starts. It is a fault in NT's `win32k.sys`, common with a single-threaded emulator and rare
  otherwise. Restart.
- Setup can stall on a busy host. Click the Setup window. On the licence page, press Page Down again until F8 is offered.
- An attended install does not detect the network adapter. Press Start Search, then Select from list, and pick the SGI adapter.
- The unattended install and the ready-made disks have no Administrator password. Set one before you connect them to a network.
- Only NT 4.0 Workstation build 1381 with Service Pack 1 is supported. NT Server is not.
- The command lines in the guides are the test scripts' with the scripting removed. Nobody has typed them by hand.

## Indy

- Shut Down sometimes stops one word short of "computer." Close the emulator.
- The display is 1280 x 1024 with 8 bits only.
- An R5000 does not start. Use an R4400.
- Serial passed on an older iris build and has not been tested on the released one.
- No sound recording. Going back to IRIX fails.

## O2

- Run QEMU with `-icount shift=4,sleep=off`, or the PROM's settings write can fail.
- A blank disk installs with the bring-up firmware only: the rebuilt PROM cannot write disks.
- Sound playback has no current passing test. No USB driver.

## Origin 200 and 2000

- Some starts with two processors or two nodes fail. Restart, or use one.
- Sound recording is unreliable.
- A blank disk cannot take an unattended install. Use the `--disk` disk, or answer Setup's questions.
- No USB driver, and no way back to IRIX.
- Our rebuilt PROM does not start the Origin 2000.

## Origin 300 family

- Network, serial, USB and sound tests sometimes fail for reasons not yet found.
- The Onyx 350 does not always reach the desktop. Restart.
- A four-processor install on the Tezro or Onyx 350 has hung or stopped with STOP 0x3B. Use `-smp 1` to install.
- No SGI graphics board has passed a drawing or OpenGL test. The guides use a VGA card.
- Sound needs a DM8 option board.

## Rebuilt PROMs

They are a tech preview. The Indy, Origin and Origin 300 PROMs are mostly SGI's code joined with ours from your copy. The O2's is built from
our source and SGI's art, sound and data files.
