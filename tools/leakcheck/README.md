# leakcheck

Fails on identifiers that only mean something in one lab, in the tracked files and in commit messages, so the
repository can be published.

```sh
tools/leakcheck/leakcheck                      # every tracked file, every path, the HEAD message
tools/leakcheck/leakcheck --range origin/main..HEAD   # what the commits add, and their messages (a landing)
tools/leakcheck/leakcheck --publish            # also list the files allow.txt exempts: the gate before going public
tools/leakcheck/leakcheck --history            # per kind, how many commits carry it (for a history rewrite)
```

- `terms.txt`: `LABEL<TAB>REGEX` rows, none of which names a host. They catch private address ranges, internal host
  suffixes, forge links, absolute paths on a lab host, the lab's tools, queues and secret references, pull request and cluster job
  numbers, and its process words. The product name in the GL driver strings passes; other uses of it do not.
- Names of the hosts and domains themselves are not in the repository. List one regular expression per line in
  `.leak-terms` (ignored by git), `~/.config/shoji-leak-terms` or the file `SHOJI_LEAK_TERMS` names; the CI workflow
  passes the denylist secret in `DENYLIST`. A hit on a private name prints only its length.
- `allow.txt`: `STRING<TAB>REASON` removes one exact string from a line before matching. `@PATH<TAB>REASON` exempts a
  file or a directory (ending in `/`) that is internal by nature, `@PATH#LABEL` only one kind of hit in it.
  `identity:STRING<TAB>REASON` removes a string from commit authors and committers only. Every row
  needs a reason; `--publish` ignores the `@` rows.
- Tests: `python3 -m unittest test_leakcheck` here. It runs in the `tooling` step of `tools/build`, and the CI workflow's
  `leakcheck` job checks each push's commits with the private list.
