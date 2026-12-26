# Crimson (IP17)

[Status overview](README.md)

Windows NT 4.0 on SGI's IRIS Crimson (IP17). **On hold** since the project owner's decision of 2026-11-27: reverse engineering and design only. Nothing has been built or run. No emulator models the IP17.

Last checked on 2026-11-29. The repository has no notebook for the Crimson, so the facts below come from [the design](../designs/crimson-nt-platform.md).

## Plan

The Crimson is a sibling of the Everest machines in CPU and PROM family, not one of them. It has its own design because its stock PROM already knows how to run the CPU little-endian, which makes it the cheapest route to test the idea.

1. Enter the little-endian setting at the PROM prompt, then reset.
2. Load a little-endian stage from disk, as the other machines do.
3. Build the board's own I/O and graphics layers.

The first proof depends on one open answer, described below, so it cannot start yet.

## What has been done

- **Design.** Split from the Everest design on 2026-11-27 and updated on 2026-11-28. Design only.
- **PROM reading.** The Crimson PROM is version 4.0.3 (April 1992). The design compares its byte-order handling with the Everest CPU board's, using the firmware pages in the chips repository.
- **Byte-order byte.** The design infers that the Crimson's little-endian setting is a bit in a small serial memory chip, the same kind of bit as on the Challenge. That is an inference, not a reading.
- **Emulator search.** A search of QEMU and iris for an IP17 model found none. The search looked for Everest names, not IP17, so this is unverified.

Not yet shown: anything on a machine. No Crimson boot log, PROM dump or screenshot exists in the repository.

## What blocks it

- **The hold.** The owner's decision of 2026-11-27 stops implementation until it lifts. The design also asks whether to start with the Crimson or with the Challenge, since both are on hold.
- **The byte-order byte.** The part that holds it, its location and what one access to a particular address does are unknown. The IO3-class board's jumpers are unknown too. The design asks for a `printenv` and a power-on boot log from any Crimson, which would settle most of it.
- **No machine.** The owner holds no Crimson. Only an observation from one would settle the open questions.
- **No model.** The board's register tables name addresses without layouts. A model would have to be built and grown from logs, with the same work the Challenge needs.

## Evidence

Nothing for this machine is in the repository yet. The sources are:

- [Crimson design](../designs/crimson-nt-platform.md), with its sources and ratings.
- [Everest design](../designs/sherpa-nt-platform.md), for the shared Everest facts the Crimson design cites.
