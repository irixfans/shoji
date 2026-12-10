# Deleted branches

On 2026-12-10, 686 merged or superseded branches were deleted from the forge. Each one's last commit is kept under `refs/archive/branches/<name>`, so a document that cites an old branch by name still resolves: `git fetch origin refs/archive/branches/<name>` fetches it.

The list of names and tip commits, with the evidence for each deletion, is in the evidence store under `shoji-branch-triage-20261209` (`deleted-20261210.tsv`, `deleted2-20261210.tsv`, `pass2.md`).
