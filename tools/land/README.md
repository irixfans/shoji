# land

```sh
tools/land/land BRANCH_OR_REV [--dry-run]
```

Run it from a clean shoji worktree once the branch is finished. It does not build or boot anything,
so first have:

- an independent review that passed,
- a landing build that ends "all steps ok" ([AGENTS.md](../../AGENTS.md#landing)),
- passing unit tests for what you changed.

It rebases the revision onto `origin/main` with committer dates equal to author dates, refuses
`Co-Authored-By` and `Signed-off-by` trailers, runs `statuspages --check`, `gapsummary --check` and
`leakcheck` over the new commits, and pushes a fast-forward to `main`. If `main` moves during the
push it starts over once. Your branch is not moved.

The private name list is required: `SHOJI_LEAK_TERMS`, or `~/.config/shoji/private-terms`.

A rebase conflict is resolved only on the generated parts of the status pages: they are regenerated.
A conflict in hand-written text, on those pages or anywhere else, aborts and names the files.
If a gate reports a stale page, run the generator, amend your commit and land again.

Tests: `python3 tools/land/test_land.py`.
