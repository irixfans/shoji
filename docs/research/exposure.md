# Source exposure in the NT-on-SGI research

Update 2026-11-23: the owner ruled `ip30-low-memory-source-facts.md`,
`early-mode-bit-check.md` and `origin2000-cpu-reset-mode.md` fine to read as
they are. Reading them carries no exposure, so the rows below that rest on them
no longer restrict anyone. The table is kept as the record of what was read.

Readers in this research who saw material derived from restricted IRIX
source, by device. None of these readers is assigned to implement or
clean-review the devices listed. the reverse-engineering effort classified the documents
on 2026-11-22.

| Reader (note it wrote) | What it saw | Exposed for |
|---|---|---|
| NT kernel requirements study (`nt4-mips-requirements.md`) | first ~40 lines of Launcher `docs/research/ip30-low-memory-source-facts.md` (restricted) | IP30 low memory and HEART |
| Octane feasibility study (`octane-feasibility.md`) | passages of `docs/datasheets/ip30-heart.md` and `ip30-machine.md` that quote findings from IRIX source | IP30 HEART start-up and low memory |
| IP27 feasibility study (`ip27-feasibility.md`) | Launcher `docs/library/early-mode-bit-check.md` (restricted) | the IP27 PROM's early mode-bit check |
| O2 feasibility study (`o2-feasibility.md`) | short snippets of restricted IRIX source in one Library search result (`dksc sash volume header`), not opened | O2 disk boot path (snippet level) |
| PROM knowledge inventory (`prom-knowledge-inventory.md`) | excerpts of chips IP22 and IP32 PROM console and environment pages, and Launcher `docs/library/prom-inventory.md` | IP22 and IP32 PROM console and environment |

`docs/datasheets/origin2000-cpu-reset-mode.md`, also read by the IP27
study, is cleared public and carries no exposure. The chips PROM pages are
usable by implementers under
Launcher `docs/decisions/D-0038-implementers-read-re-repositories.md`; the
entry above records that the inventory reader saw them before that ruling
was confirmed.
