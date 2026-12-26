# proof-variant-g: console=g proof build against stock, 2026-11-29

Result: fail. One run through `tools/bootslot/bootslot` (waited about two hours for a slot, ran 100 s, no timeout).

`ip32/prom/tools/run/run-g.sh SHOJI_DIR FWBIN TAG`, shoji `main` 2bbdb270 (the firmware sources are unchanged from the 8db02707 the build used). FWBIN is the proof build
(`SHOJI_VARIANT=proof`, sha256 `aa31eda6...`) of sloader, post1 and firmware for `mips-r5000-none`, with the bitmaps copied from the user's unpacked stock firmware segment.
QEMU O2 branch `7c422cb2fc8` (`build-fast`), the run tool. The stock capture is the earlier 40,000,000-record one (`--stop-ic 2000000000`);
a stock capture stopped at 900,000,000 instructions, as run-g.sh stops ours, shows the same menu.

- Requests: `one side ends after 1156814; the other continues`. Expected identical through the idle menu (1,198,559). Our trace ends at the 900,000,000
  instruction stop (record 1,438,698) before the idle menu.
- Console: identical, 258 bytes.
- Screendump: `cmp` reports `differ: byte 495828, line 4` (72,794 bytes differ). Viewed: ours is the welcome screen with no menu entries
  ([ours](ours-proof-900M-welcome-only.png)); stock has the six menu entries at 900,000,000 ([stock](stock-900M-menu.png)) and at the end of the long capture ([stock](stock-40M-menu.png)).

Not run again: the run did not time out. Cause not investigated; the proof build needs more than 900,000,000 instructions to draw the menu on this QEMU build,
or its draw is slower than stock's. [run-g.boot.txt](run-g.boot.txt) is the script's output with paths shortened.
