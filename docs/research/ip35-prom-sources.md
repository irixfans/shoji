# IP35 CPU PROM: existing reverse-engineering to reuse

Pages in the chips RE repository (main after the 2026-11-25 history rewrite) that already cover parts of the
IP35 PROM (6.210, instruction-identical to 6.211). Read them before rebuilding the parts they cover, and cite
them by commit.

- `platforms/ip35/`: reset-mode-bits (setmodebits, flash record, 0xb4 check), prom-memory-bringup (13 steps),
  boot-flash, prom-environment, prom-md-config, prom-module-ids, prom-console-input,
  prom-l1-link-and-delay-loop, prom-l1-request-timeouts, prom-boot-waits-and-reply-parser,
  prom-lead-test-and-shared-uart, prom-tod-clock, prom-host-xio-port, nasid-numbering,
  metarouter-route-and-roles, memory-population, pic-alias-big-window, usb-ohci (component builder at
  0x1fc46470), origin300-head-e-option-slots (PCI scan at 0x1fc4247c), and the boot/, members/, replay/ and
  sash64/ directories.
- `devices/pic/facts-outside-census.md`: Control store at 0x1fc4d20c, direct map at 0x1fc4c920, bridge_sanity.
- `devices/ioc4/`: UART set-up at 0x1fc29c88; monitor TOD routines at 0x...13040510 and 0x...13040560.
- `devices/isp12160/README.md`: QLogic microcode arrays inside the nested BaseIO gzip.
- `software/firmware/byte-order.md`: get_endian at 0x1fc04104.
- odsy `software/firmware/prom-board-handoff.md`: the gzip at image offset 0x8cbb0 inflates to a 1,468,990-byte
  ELF linked at 0x13000000 (BaseIO PROM, VPro console at 0x1305fd5c); payload offsets 0x66370, 0x75e00 and
  0x8bbb0 are in the RE-8 page.

No full module and function list exists yet; the rebuild's own map (promkit manifest, Ghidra) is the first one.
