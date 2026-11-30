# prommerge

Use it when landing rounds of PROM rebuild package commits on an integration branch, where
the same few files conflict every time.

- `prommerge.py pick COMMIT --port ip27|ip35` cherry-picks one commit, keeping its author date
  as committer date. It resolves `lib.rs` module lines and scenario import lines by union
  without duplicates, merges `subsystems.tsv` by offset (rows only the branch has stay) and
  re-applies a commit's start moves in `ip35/prom/hand.txt`. Any other conflict, including code
  in a `lib.rs` hunk, aborts the cherry-pick and exits 1: merge those by hand.
- `prommerge.py hand --port ip35 COMMIT...` re-applies every start the commits moved into the
  hand-set head of `ip35/prom/hand.txt`, takes them out of the table list and recounts it.

Run inside the repository. Tests: `python3 -m unittest test_prommerge` in this directory.
