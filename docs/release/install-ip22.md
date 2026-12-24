# Indy: installing Windows NT 4.0

This guide covers the SGI Indy (IP24, R4400) on the iris emulator. The Indigo2 shares the Indy's HAL and drivers but is not documented here.
Everything below has run only in an emulator. [The known issues](known-issues.md) lists what is missing or unreliable.

## What you need

- Your own Windows NT 4.0 Workstation for MIPS CD image (build 1381 with Service Pack 1 is the supported one).
- For the rebuilt-PROM route only, your own IP24 PROM image, version 5.3 Rev B10, a 512 KiB flash image. The release holds none. The
  `devarc` route needs no PROM image.
- The iris build from the release, `shoji-VERSION-iris-linux-x86_64.tar.gz`. It is built from our iris fork: upstream iris plus the little-endian
  Indy (upstream pull request 981, still open) and the Windows NT fixes (upstream pull request 980, merged on 2026-12-22). `IRIS-SOURCE` in it names
  the exact commits. It needs Linux on x86-64 with glibc 2.39 or newer and a libstdc++ that provides `GLIBCXX_3.4.30`.
- Python 3.11 or newer for the rebuilt PROM's join step.

## What works

<!-- claims:ip22 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Indy | Installs NT from the SGI CD onto a blank disk, answered by hand, from devarc's flash, which holds nothing of SGI's | devarc flash | `indy-blank-iso-setup` | passed on 2026-12-23 as `indy-rom-blank-iso-setup`, started big-endian; 39 of 39 install assertions; no real monitor tried |
| Indy | Starts the installed system to the desktop from devarc's flash | devarc flash | `indy-le-prom-desktop` | passed on 2026-12-24 as `indy-rom-desktop`, started big-endian; no real monitor tried |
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

## Make the install CD

```
bin/sgimkiso --machine ip22 --nt-iso NTWKS40A.iso --drivers built -o ip22.iso
```

`sgimkiso` copies your CD's files unchanged, edits Setup's own list files to add our HAL and drivers, and writes a new ISO. Your CD is not
modified. It warns on any build other than the supported one and stops only if the CD is not an NT MIPS CD or one of our files is missing.

Setup picks the machine's HAL and drivers from what the firmware reports, so there is one CD for the family and nothing to choose.
With `--disk nt.raw` the tool also writes a 2 GiB disk laid out as NT's own installer would, and Setup then runs unattended to the desktop.
Without it the CD is for a blank disk and you answer Setup's questions.

## The three firmware routes

| Route | Indy | Pros | Cons |
|---|---|---|---|
| Bring-up firmware (`devarc`) | `firmware/devarc/flash-indy.bin` | A whole PROM image with nothing of SGI's in it. No join step | Its video timings are VESA's for 1280 x 1024 and have not been tried on a real monitor. An R5000 does not start |
| SGI's PROM and our chain loader | not offered | | The same reset code stops it |
| Our rebuilt little-endian PROM (tech preview) | with your PROM image | Starts the machine little-endian from power-on, like the O2 and Origin PROMs. Installs and boots to the desktop | Needs your own PROM image: most of the code in the result is still SGI's, joined with ours. The tool that makes it is an instruction-level translator that is being replaced |

## Route: devarc's flash

The image is the whole PROM: it starts the machine little-endian, brings up memory and Newport, builds the ARC tree and starts NT's loader.
A machine set up for IRIX starts big-endian. The firmware then writes the little-endian bits into the CPU-config EEPROM and restarts itself
(one line on the serial console says so), which only an R4000 or R4400 supports. The `iris.toml` below stops iris adding a disk of its own,
`scsi1.raw`, which it would not find.

```
echo 'devices = []' > iris.toml
truncate -s 2G nt.raw
./iris --machine indy_ip24 --prom firmware/devarc/flash-indy.bin --nvram nvram.bin --scsi2 nt.raw --cdrom4 ip22.iso
```

No `os_type` setting is needed. From a blank disk, continue at step 4 below.

## Route: our rebuilt PROM

1. Join our parts with your PROM image. The first command writes `flash.bin`, the second checks it:

   ```
   python3 -I join/tools/pack/ip22dual.py image YOUR_IMAGE firmware/rebuilt-prom/ip24prom-le.elf firmware/rebuilt-prom/layer-ip22.bin firmware/rebuilt-prom/ip24unpack.elf flash.bin
   python3 -I join/tools/pack/ip22dual.py check flash.bin YOUR_IMAGE firmware/rebuilt-prom/ip24prom-le.elf firmware/rebuilt-prom/layer-ip22.bin firmware/rebuilt-prom/ip24unpack.elf
   ```

2. Seed the machine's settings. The PROM sends the machine to IRIX unless the battery RAM says `os_type` is `nt`, and the CPU-config EEROM must
   select little-endian (word 0 is `0xfbff`):

   ```
   python3 -I join/tools/bootcheck/bootcheck indy-nvram-seed nvram.bin --os-type nt
   python3 -c "import sys; sys.stdout.buffer.write(b''.join(w.to_bytes(2, 'big') for w in [0xfbff] + [0xffff] * 127))" > nvram.bin.cpu-eerom
   ```

3. Make an empty disk and start iris with the disk at SCSI id 2 and the CD at id 4. The `iris.toml` stops iris adding a disk of its own,
   `scsi1.raw`, which it would not find:

   ```
   echo 'devices = []' > iris.toml
   truncate -s 2G nt.raw
   ./iris --machine indy_ip24 --prom flash.bin --nvram nvram.bin --scsi2 nt.raw --cdrom4 ip22.iso
   ```

   `--validate` checks the setup without starting it. Everything was tested with iris's default two 128 MiB RAM banks.

4. On a blank disk the firmware finds no partition and starts `arcinst` from the CD. Its menus are on the serial console (iris serves serial
   port B on a socket named by `serial_socket_b` in the config file). Choose Configure Partitions, create the system partition, and let it format.
   Text mode then finds our HAL and the Newport display by itself. GUI mode asks the usual questions: name, CD key (the first box needs a Tab after
   its third digit), computer name, Administrator password, repair disk, components and network.
5. Setup restarts twice. The installed system comes up at 1280 x 1024 with 8 bits per pixel. Run iris again without `--cdrom4` to boot the
   installed disk.

Setup's network page does not detect the Ethernet adapter. Press Start Search, then Select from list, and pick "SGI Seeq 8003 Ethernet Adapter".
The OpenGL driver and the audio driver install by themselves.

## After the install

The Administrator password is whatever you chose. An unattended install (`--disk`) gives it an empty password and logs on by itself, so do not
connect such a guest to a network you care about. Start, Shut Down, Restart returns to the desktop. Shut Down is unreliable, and
[the known issues](known-issues.md) says how.

## If it does not start

- The PROM boots IRIX, or prints a boot menu, when the battery RAM does not say `os_type` is `nt`. Check that iris is reading the `nvram.bin` you seeded.
- iris reads the CPU-config EEROM from `nvram.bin.cpu-eerom`, beside the NVRAM file. Without it the machine starts big-endian, which the devarc flash switches itself and the rebuilt PROM does not.
