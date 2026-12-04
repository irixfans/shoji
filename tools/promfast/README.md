# promfast

Five commands that make rebuilding one SGI PROM function in Rust cheaper. They replace the wrappers each
rebuild author used to write: the MIPS `objdump` that only the toolchain image has, per-function sizes the
linker does not print, and a payload path the harness can see.

Setup, once per session: export `IP27PROM_PAYLOAD` or `IP35PROM_PAYLOAD` (the user's unpacked payload, as the
harness reads it; see [running a proof](../bootcheck/README.md#running-a-proof)) and `PROMFAST_WORK` (a scratch
directory from `tools/launcher scratch new promfast`). `--port ip27|ip35` picks the PROM; offsets are hex, with
or without `0x`, and must be function starts in the port's `functions.txt` (`--size` overrides for a listing
from the middle of one).

| Command | Use it when | Needs |
|---|---|---|
| `promfast listing --port P OFFSET` | you want SGI's instructions with flash offsets, named call targets and branch targets as offsets | payload, image |
| `promfast summary --port P OFFSET` | you are about to write the Rust: size, frame, calls, memory accesses, constants, gp slots, basic blocks, coprocessor 0 and cache use | payload |
| `promfast decompile --port P OFFSET` | you want Ghidra's C for the function to read beside `listing` and `summary` | payload, Ghidra image |
| `promfast sizes --port P [--order be\|le] [--layout free\|sgi] [OFFSET...]` | after an edit: `offset rust_size sgi_size fits` for each rebuilt function, even when the link overlaps | image |
| `promfast scen --port P [--layout free\|sgi] FILE [NAME...]` | you want the scenarios of one file (or those whose names contain NAME) run against the fresh build | payload, image |

- `summary` decodes the payload itself and runs on the host. It lists facts, not code: call targets with their
  `subsystems.tsv` names, loads and stores as base register, offset and width, constants built by `lui`/`ori`
  and friends, `gp` slots, blocks with successors, how the function ends (return, tail jump, indirect jump or
  jump table). Write your own Rust from it and from the spec.
- `decompile` runs Ghidra the way sgi-retools does: its `re-ghidra` image (the newest local one, or `PROMFAST_GHIDRA_IMAGE`;
  build it with `tools/re-run --ghidra true` in an RE workspace) under rootless podman, the payload as raw big-endian
  MIPS64 (`MIPS:BE:64:default`) with its first byte at flash `0x1fc00000` in the extended cached window, and sgi-retools'
  `ReMipsGp.java` to recover `gp`. The first call per payload analyses it (about 40 s) into
  `$PROMFAST_WORK/ghidra/PORT-KEY`, keyed by the payload's SHA-256, the image and the load; later calls open that
  project read-only (about 8 s), make the function at OFFSET with its `functions.txt` size, define and name its known callees
  from `subsystems.tsv`, and print the C. Calls on one payload queue behind a lock. Ghidra's C is an aid to reading, not
  a spec: check it against `listing`.
- `--layout` picks the link: the IP27 builds the free layout (its main one) and runs the scenarios on `freelink.py`'s image of it; `--layout sgi` builds SGI's addresses as before. The IP35 still defaults to SGI's addresses. In the free layout `fits` is `yes` or `moves`: code that outgrew SGI's span is placed elsewhere, which is not an error.
- `sizes` builds the crate the way the port's `build.sh` does (in the image, in `$PROMFAST_WORK/P`, or `P-le` with `--order le`, reusing
  cargo's cache) but keeps the link output when sections overlap, then reads section sizes. `fits` is `yes`
  when the Rust is no larger than SGI's span, `no` when it overflows it, `ovf` for IP27 overflow code
  (`.text.ovf.*`, which sits elsewhere; its pieces are added up). Linker errors print as `# link:` lines. A data section the port forbids (`.rodata` on IP35) or the linker script's own assertion message exits 1; an overlap alone does not.
- `scen` builds with the port's full steps (IP27's second overflow pass included) and refuses to run if the
  link reports errors. FILE may be anywhere in the checkout; only the scenarios that file creates run, so it
  need not be wired into `scenarios_*.py` yet. `--any-count` clears `same_count` for the selected scenarios,
  for rebuilds that retire fewer instructions than SGI's; do not use it on code that runs before a timed wait.

## Clean room

`listing`, `summary` and `decompile` print from SGI's bytes, to your terminal only; they and the Ghidra projects
under `PROMFAST_WORK` stay local and are never committed. The owner ruled on 2026-12-02 that decompiler output may be
used freely as an aid to reading. Only our own Rust, and the spec in our own words, are committed: never write any
of this output into the repository, a comment or a commit message, and never paste it into one. Tests here use a function written by hand for them, no SGI bytes.

Tests: `python3 -m unittest test_promfast` in this directory (`build-all.sh tooling` runs them).
