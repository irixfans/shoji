# Origin 300 family

Origin 300, Fuel, Origin 350, Tezro and Onyx 350 (IP35) on QEMU. [Install](install.md) says how to run them, and
[known issues](known-issues.md#origin-300-family) what is broken.

The Fuel and Tezro show their VPro and the Onyx 350 its InfiniteReality. The Origin 300 and 350 have no SGI graphics
and take a Cirrus card.

## What works

- Unattended install from your own CD on all five machines
- Blank-disk install on the Origin 300 and the Fuel
- Starting to the desktop through SGI's PROM and our chain loader
- Disk, keyboard and mouse
- Two processors (the most Windows NT Workstation uses)
- Sound playback and volume on the Tezro, and with a DM8 option board on the Fuel and Origin 350
- The Fuel's VPro as the only display: Windows installs and reaches the desktop
- Going back to IRIX on the Fuel, Origin 350, Tezro and Onyx 350, with your own IRIX disk

## Other firmware

The [install steps](install.md) use our bring-up firmware (`devarc`). Two other routes start from SGI's PROM.

| Firmware | Tested |
|---|---|
| SGI's PROM and our chain loader | Setup on the Origin 300 |
| Rebuilt PROM, a tech preview | One run to the desktop on each machine, with its SGI display board where it has one |

The rebuilt PROM drives the same display boards as the install steps: keep the display device from
[the install table](install.md#origin-300-family). The chain loader route is not tested with the SGI boards; use these in their place:

| Machine | Display on the chain loader route |
|---|---|
| Tezro | `-device cirrus-vga,bus=pic-pic-xio-f-head-1.0,addr=2,romfile=` |
| Onyx 350 | `-device cirrus-vga,bus=pic-pic-head-1.0,addr=2,romfile=` |

The Fuel has no tested display on the chain loader route.

Download [ip35prom-6.210.img](https://origami-dist.irix.fans/prom/ip35prom-6.210.img) and make the machine's flash and settings store from
it once, naming your machine as QEMU lists it (`--machine help`):

```
qemu-sgi-machine-init --machine origin300,nodes=1 --boot-prom ip35prom-6.210.img state
```

(Until QEMU can start this PROM with `-bios`.)

Start your machine with `,node0-flash=f,nvram0=n,nvram0-clock=c` added to `-M`, without `-bios` and `-S`, with `-serial stdio` in place of
`-monitor stdio`, and with:

```
-blockdev driver=file,filename=state/node0-flash.raw,node-name=f \
-blockdev driver=file,filename=state/nvram0.raw,node-name=n -blockdev driver=file,filename=state/nvram0-clock.raw,node-name=c
```

Add a loader disk at SCSI id 2. The NT disk stays at id 1 and the CD at id 4. At the PROM menu choose 5, Enter Command Monitor.

### SGI's PROM and our chain loader

The loader disk is `firmware/chain-loader/boot-origin300.img`, `boot-fuel.img` or `boot-origin350-tezro-onyx350.img`.

1. Run `boot -f dksc(0,2,8)shim install`. The machine resets.
2. Choose 5 again and run `boot -f dksc(0,2,8)shim commit`. NT starts.

### Rebuilt PROM

The loader disk is `firmware/rebuilt-prom/boot-origin300.img`, `boot-fuel.img` or `boot-origin350-tezro-onyx350.img`. For this route, take
the settings store from the release in place of the one you made: `filename=firmware/rebuilt-prom/nvram0.raw`. It selects NT. With it and the SGI
display board fitted, SGI's PROM menu came up on the serial line on the Fuel, Tezro and Onyx 350; `reflashcommit` from this store has not been
run with a board. If SGI's PROM first says it cannot boot, press a key.

Run `boot -f dksc(0,2,8)shim reflashcommit`. This writes our PROM over SGI's in `state/node0-flash.raw`, and the machine restarts from it. Then
[install](install.md#install-from-your-own-cd).
