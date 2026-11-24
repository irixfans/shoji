#!/bin/bash
# usage: pick.sh COMMIT...   cherry-pick keeping committer date = author date
set -e
for c in "$@"; do
  d=$(git log -1 --format=%ad --date=raw $c)
  GIT_COMMITTER_DATE="$d" git cherry-pick $c >/dev/null
  echo "picked $(git log -1 --format='%h %s')"
done
