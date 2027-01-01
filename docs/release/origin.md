# Origin 200 and 2000

SGI Origin 200 and Origin 2000 (IP27) on QEMU. [Install](install.md) says how to run them, and
[known issues](known-issues.md#origin-200-and-2000) what is broken.

## What works

- Installing NT from your own CD, and starting to the desktop
- Disk, keyboard and mouse
- Network (tested with ping only) and serial
- Sound playback and volume, with a RAD1 or the PCI Digital Audio Board
- The RAD4 (Origin 200) or RAD4-KM (Origin 2000) as the display (no 3D acceleration)
- IMPACT on the Origin 2000 and InfiniteReality on the Onyx2: Windows installs and reaches the desktop
- Crash dumps on the Origin 200

Network, serial and crash dumps were tested with the bring-up firmware. Sound was tested with SGI's PROM and our chain loader.

## Larger configurations

| Machine | `-M` | Also |
|---|---|---|
| Origin 200, two processors | `origin200` | `-smp 2` |
| Origin 2000, two nodes | `origin2000-deskside,nodes=2,baseio-preset=io6g` | `-smp 2`, `size=256M`, `flash-origin2000.bin` |

## Other firmware

The [install steps](install.md) use our bring-up firmware (`devarc`). Two other routes are in the release archive.

| Firmware | Needs | Tested |
|---|---|---|
| SGI's PROM and our chain loader | SGI's PROM | Setup on a one-processor Origin 200 |
| Rebuilt PROM, a tech preview | Nothing more | One run, Origin 200 only |

### SGI's PROM and our chain loader

Download [ip27prom-6.156.img](https://origami-dist.irix.fans/prom/ip27prom-6.156.img), and for the Origin 2000
[io6prom-6.156.img](https://origami-dist.irix.fans/prom/io6prom-6.156.img) as well.

1. Start QEMU with SGI's PROM and the loader's boot disk, `boot-origin200.img` or `boot-origin2000.img`:

   ```
   qemu-system-mips64 -M origin200 -object memory-backend-memfd,id=ram,size=128M -machine memory-backend=ram -smp 1 -bios ip27prom-6.156.img \
     -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
     -drive if=none,id=b0,file=firmware/chain-loader/boot-origin200.img,format=raw,snapshot=on -device scsi-hd,bus=scsi.0,scsi-id=2,drive=b0 \
     -device psitech-rad4,addr=5 -serial stdio
   ```

   For an Origin 2000, add `,io-prom=io6prom-6.156.img` to its `-M`, and give the RAD4-KM as [the install steps](install.md#origin-200-and-2000) do.
2. At the PROM menu choose 5, Enter Command Monitor, and run `boot -f dksc(0,2,8)shim install`. The machine resets.
3. Choose 5 again and run `boot -f dksc(0,2,8)shim commit`. NT starts. On a two-node Origin 2000, add ` 2` to both commands.

Do this at each start: what the loader writes to the flash is lost when QEMU exits.

### Rebuilt PROM

Start `-M origin200,node0-flash=flash` with `-blockdev driver=file,filename=firmware/rebuilt-prom/origin200.bin,node-name=flash` in place of
`-bios`. Then [install](install.md#install-from-your-own-cd), without setting the byte order.
