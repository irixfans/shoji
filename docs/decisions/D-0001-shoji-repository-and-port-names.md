# D-0001: The Windows side lives in a repository called shoji, with Win-plus-SGI port names

- Date: 2026-11-22
- Decided by: owner
- Status: in force; amended 2026-11-27: directories carry IP numbers and the codenames are display names (see the amendment at the end)
- Amended on 2026-12-03 by [D-0039](D-0039-os-type.md): the dual-boot selector is `os_type`, not `osmode`

## Context

The first plan kept plans and research in the emulator tooling's repository and had no home for HALs, drivers and firmware. NT for MIPS and the x86 Visual Workstation work needed one place for Windows-side code.

## Decision

The repository is named shoji (a Japanese paper window). Machine ports take Win-plus-SGI names: windigo for the Indigo family, windy for the Indy, windo2 for the O2. Later ports follow the pattern (origint, ip35, ip30, vixnt). Plans, designs and notebooks now live in shoji too.

## Alternatives rejected

Keeping plans there until the project had its own repository (the earlier plan's stance). Collision checks on the other names are in the naming note.

## Consequences

Every port directory and its README follow this layout. The plan.md text that says plans stay there is stale.

## Links

- [plan.md, Decisions](../plan.md)
- [naming collisions](../research/naming-collisions.md)

## Amendment 2026-11-27: directories by IP number, codenames as display names

Decided by: owner, on 2026-11-27. The port directories now carry the IP number of the board, as `ip30` and `ip35` already did, and the codenames move to what a user sees: the HAL's display name, the notebooks and the prose. The original decision above still stands for the codenames themselves; this amendment replaces its directory names and adds the names that came after it.

Directories:

| Directory | Machines | Codename |
|---|---|---|
| `ip22` | Indy (IP24) and Indigo2 (IP22) | windy for the Indy, windigo2 for the Indigo2 |
| `ip27` | Origin 200, Origin 2000, Onyx2 | origint |
| `ip30` | Octane, Octane2 | octant |
| `ip32` | O2 | windo2 |
| `ip35` | Origin 300 and 350, Fuel, Tezro, Onyx 350 and 4, Origin 3000 | sindows |
| `visws` | Visual Workstation 320 and 540 (x86) | project name vixnt |

Codenames:

- windy: the Indy. windigo: the Indigo (IP20, planned, no directory yet). windigo2: the Indigo2. windo2: the O2.
- origint: the SN0 era, the Origin 200, Origin 2000 and Onyx2. Nickname snow.
- sindows: SN1, the Origin 300 and 350, Fuel, Tezro, Onyx 350 and 4, and Origin 3000. Nickname snippy.
- sintwo: SN2, the Altix and the IA-64 machines. Nickname shubby or shrub.
- octant: the Octane and Octane2.
- visws: the directory of the Visual Workstation port, whose project name stays vixnt.
- sherpa: the working name for the Everest generation, the Challenge and Onyx (IP19 and IP25). A working name only.

The HALs show these as their display names, set at boot: "Windy HAL (IP24 Indy)" or "Windigo2 HAL (IP22 Indigo2)" from the board the IP22 HAL finds, "OrigiNT HAL (IP27)", "Octant HAL (IP30)", "Windo2 HAL (IP32)" and "Sindows HAL (IP35)". The HAL file names on the install media (`halwindy.dll`, `origint.dll`, `windo2.dll`) and the crate package names (`hal`, `ip24prom`, `ip27prom` and so on) are unchanged.

Other names:

- `osmode` is the dual-boot selector: a PROM environment variable with the values `irix` and `nt`, set with `setenv` and followed by a reset, as [D-0022](D-0022-os-choice-is-the-latch.md) describes. It replaces D-0022's placeholder `OSBOOT`.
- `arcfw` is the name of the shared ARC library crate, which `crates/ntarc` is renamed to. The bring-up tool is `devarc`, which now holds the ARC stage's boards.

Consequences: the directory renames and the HAL display names land as separate changes before this one. Notebook and decision text that names the old directories keeps them as history. The first decision's remark that later ports "follow the pattern" is replaced by this table: a new port takes its IP number, and its codename is a display name only.
