# O2 PROM `firmware` segment (4.18): the version segment finder (`0x81003fa4` to `0x810040b8`)

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`). Addresses are
run-time addresses. Grades: **established** = reproduced by running the stock routine under Unicorn against
recorded flash images; **observed** = seen in a stock request trace only; **inferred** = what a value or
name means; **not run** = read in the instructions, never executed by the stock boot. 4.8 was not checked.

Rebuilt in `windo2/prom/firmware/src/fw_version_segment.rs`. The recorded answers are in
`windo2/prom/firmware/tests/version_segment_stock.txt`, made by `tests/record/version_segment_stock.py`.

## Purpose and callers

The routine finds the flash segment named `version` and returns the address of the build text stored in it.
The module map names the `version` monitor command as its caller. It does not run in the stock boot to the
menu (not run, from the stock trace), so it is not on the path the rebuilt boot takes.

## Behaviour (established)

1. Read the flash area descriptor at `0x81054f58` (four words: start, end, step, size). Walk the segments
   with the same header walk the name finder uses (the Rust shares it; inferred from the code). A segment
   whose header fails the header check is skipped.
2. Walk the segments in order. The first segment whose name, the NUL-terminated string at +0x14, is exactly
   `version` is the one searched. Later `version` segments are not looked at.
3. In that segment, test each byte offset `i` from 0 to 0x3ff, at `+0x40 + i`. The first place where the
   bytes are exactly `VSEGOK` followed by a zero byte is the marker. A marker starting at `+0x440` or later
   is not found.
4. Return the address 8 bytes past the marker: the marker, its zero byte and one pad byte. That is where the
   build text starts.
5. If the version segment has no marker in its scan, stop with an assertion at line `0x5c6`. If there is no
   version segment at all, stop with an assertion at line `0x5c9`. The Rust passes the expression
   `IMPOSSIBLE` and the file `IP32k.c`; the image strings behind them were not checked on this branch, and
   the recorder replays only the line.

The walk rejects a segment whose header fails (recorded, the damaged-header case). The routine never reads
the body sum, unlike the name finder (inferred from the code; no recorded case damages a body).

## Recorded cases (established)

The fixture holds fourteen flash images, each run through the stock routine. A result is the offset of the
returned address from the start of the image copy, or the assertion line.

| Case | Result | What it shows |
|---|---|---|
| marker at body start | `0x148` | marker at `+0x40`, text 8 bytes later |
| marker at body offset 8 | `0x150` | the offset arithmetic |
| marker unaligned (body offset `0x1d3`) | `0x31b` | no alignment needed |
| marker on the last scanned byte (`0x3ff`) | `0x547` | the scan covers `0x3ff` |
| marker at `0x400` (past the scan) | assert `0x5c6` | the scan stops before `0x440` |
| marker is `VSEGOKX` | assert `0x5c6` | the match needs the terminator |
| `VSEGOK` then zero, no terminator in the string | `0x158` | the zero byte is in the buffer after the string |
| no marker | assert `0x5c6` | |
| `env` segment first, then `version` | `0x34c` | other segments are walked past |
| damaged `version` header | assert `0x5c9` | a bad header hides the segment |
| first `version` has no marker, second has one | assert `0x5c6` | only the first `version` segment is searched |
| name `versio` | assert `0x5c9` | exact name match |
| name `version2` | assert `0x5c9` | exact name match |
| no segments | assert `0x5c9` | |

## Not reproduced

- The assertion's expression and file name, as above. They are not replayed.
- Whether the stock text at the returned address is printed as a version string. That belongs to the
  monitor's `version` command, which is not rebuilt yet.
- 4.8's routine. Its layout and strings were not checked.

## Verification

- `tests/record/version_segment_stock.py` reruns the stock routine on the fourteen images under Unicorn,
  with the flash area descriptor pointed at each image and the assertion routine replaced by a stop that
  reports its line.
- The host test in `fw_version_segment.rs` runs the Rust finder on the same images and checks the same
  offsets and assertion lines. It runs with `tools/build firmware`.
- The console check made with the monitor's `version` command is not repeated on this branch; the monitor
  is not rebuilt here.
