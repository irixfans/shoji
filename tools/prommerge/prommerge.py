#!/usr/bin/env python3
"""Cherry-pick PROM rebuild package commits onto an integration branch, resolving the conflicts
every round of packages hits, and refusing anything it cannot resolve safely.

usage: prommerge.py pick COMMIT --port {ip27,ip35}
       prommerge.py hand --port ip35 COMMIT...
Run it inside the repository, with the integration branch checked out."""
import argparse
import os
import re
import subprocess
import sys

HEX = re.compile(r"0x[0-9a-f]+")
MARKERS = re.compile(r"^(<<<<<<< |=======$|>>>>>>> |\|\|\|\|\|\|\| )", re.M)
SPAN, TABLE = "# The span after", "# Starts the code pointer"

# Per port: list files (path -> list-line regex with the module name in group 1, comment
# prefix), the subsystem TSV and the hand-set start list (ip27 has none).
PORTS = {
    "ip35": dict(
        lists={
            "ip35/prom/src/lib.rs": (re.compile(r"pub mod (\w+);\s*"), "//"),
            "tools/ip27prom-diff/scenarios_ip35.py": (re.compile(r"import (scenarios_ip35_\w+)\s*(#.*)?"), "#"),
        },
        tsv="ip35/prom/subsystems.tsv",
        hand="ip35/prom/hand.txt",
    ),
    "ip27": dict(
        lists={
            "ip27/prom/src/lib.rs": (re.compile(r"pub mod (\w+);\s*"), "//"),
            "tools/ip27prom-diff/scenarios.py": (re.compile(r"import (scenarios_\w+)\s*(#.*)?"), "#"),
        },
        tsv="ip27/prom/subsystems.tsv",
        hand=None,
    ),
}


class Refuse(Exception):
    pass


def git(*args, check=True, env=None, cwd=None):
    r = subprocess.run(["git", *args], capture_output=True, text=True, env=env, cwd=cwd)
    if check and r.returncode:
        raise Refuse(f"git {' '.join(args)} failed: {r.stderr.strip()}")
    return r


def show(rev, path, cwd):
    r = git("show", f"{rev}:{path}", check=False, cwd=cwd)
    return r.stdout if r.returncode == 0 else None


def resolve_list_file(text, rx, comment, path):
    """Keep both sides of every conflict, once per module. Only list lines, blank lines and
    comments may sit in a conflict: any code means a merge by hand (a line union once dropped
    closing braces from Rust)."""
    segs, state, lines = [], "text", text.split("\n")
    ours = theirs = None
    for n, l in enumerate(lines, 1):
        if l.startswith("<<<<<<< ") and state == "text":
            state, ours, theirs = "ours", [], []
        elif l.startswith("||||||| ") and state == "ours":
            state = "base"
        elif l == "=======" and state in ("ours", "base"):
            state = "theirs"
        elif l.startswith(">>>>>>> ") and state == "theirs":
            segs.append(("conflict", ours, theirs))
            state = "text"
        elif state == "text":
            segs.append(("text", l))
        elif state == "ours":
            ours.append(l)
        elif state == "theirs":
            theirs.append(l)
    if state != "text":
        raise Refuse(f"{path}: malformed conflict markers")
    seen = {m.group(1) for k, *r in segs if k == "text" and (m := rx.fullmatch(r[0]))}
    out, notes = [], []

    def classify(l):
        if rx.fullmatch(l):
            return "list"
        if not l.strip():
            return "blank"
        if l.startswith(comment):
            return "comment"
        raise Refuse(f"{path}: conflict holds a line that is not a module list entry or comment, merge by hand: {l!r}")

    for seg in segs:
        if seg[0] == "text":
            out.append(seg[1])
            continue
        ours, theirs = seg[1], seg[2]
        for l in ours + theirs:
            classify(l)
        ours_comments = any(classify(l) == "comment" for l in ours)
        for side, ls in (("ours", ours), ("theirs", theirs)):
            for l in ls:
                kind = classify(l)
                if kind == "list":
                    key = rx.fullmatch(l).group(1)
                    if key in seen:
                        continue
                    seen.add(key)
                elif kind == "blank" and side == "theirs":
                    continue
                elif kind == "comment" and side == "theirs" and (ours_comments or l in ours):
                    notes.append(f"{path}: dropped the commit's comment line, kept the branch's: {l}")
                    continue
                out.append(l)
    return "\n".join(out), notes


def parse_tsv(text, path):
    rows = {}
    for l in (text or "").splitlines():
        if not l.strip():
            continue
        k = l.split("\t")[0]
        if k in rows:
            raise Refuse(f"{path}: two rows for {k}")
        if not k.startswith("#"):
            try:
                int(k, 16)
            except ValueError:
                raise Refuse(f"{path}: row key is not an offset: {k!r}")
        rows[k] = l
    return rows


def merge_tsv(base, ours, theirs, path):
    """Three-way merge by offset: the commit's changed rows win, rows only the branch has stay."""
    b, o, t = (parse_tsv(x, path) for x in (base, ours, theirs))
    keys = list(o) + [k for k in t if k not in o] + [k for k in b if k not in o and k not in t]
    out, notes = {}, []
    for k in keys:
        if t.get(k) == b.get(k):
            row = o.get(k)
        elif o.get(k) in (b.get(k), t.get(k)):
            row = t.get(k)
        else:
            row = t.get(k)
            notes.append(f"{path}: {k} changed on both sides, took the commit's row")
        if row is not None:
            out[k] = row
    head = [out[k] for k in out if k.startswith("#")]
    body = [out[k] for k in sorted((k for k in out if not k.startswith("#")), key=lambda k: int(k, 16))]
    return "\n".join(head + body) + "\n", notes


def split_hand(text, path):
    lines = text.splitlines()
    try:
        s = next(i for i, l in enumerate(lines) if l.startswith(SPAN))
        t = next(i for i, l in enumerate(lines) if i > s and l.startswith(TABLE))
    except StopIteration:
        raise Refuse(f"{path}: no '{SPAN}' or '{TABLE}' marker")
    return lines[:s], lines[s:t], lines[t:]


def hand_moves(base, theirs, path):
    """Lines a commit added to the hand-set head (starts and their comments), by section, plus
    whether it changed anything else a move cannot reproduce."""
    bh, bs, bt = split_hand(base, path)
    th, ts, tt = split_hand(theirs, path)
    other = bs != ts or any(HEX.fullmatch(l) and l not in bt for l in tt)
    return [l for l in th if l not in bh], other


def apply_hand(cur, adds, path):
    """Put the starts in the head, take them out of the table list, recount the table comment."""
    head, span, table = split_hand(cur, path)
    headset = set(head)
    starts = {l for l in adds if HEX.fullmatch(l)}
    table = [l for l in table if not (HEX.fullmatch(l) and l in starts)]
    n = sum(1 for l in table if HEX.fullmatch(l))
    table[0], hits = re.subn(r"\): \d+ entries", f"): {n} entries", table[0])
    if not hits:
        raise Refuse(f"{path}: table comment has no '): N entries' count")
    head += [l for l in dict.fromkeys(adds) if l not in headset]
    return "\n".join(head + span + table) + "\n", sorted(starts), n


def hand(port, commits, cwd):
    path = PORTS[port]["hand"]
    if not path:
        raise Refuse(f"{port} has no hand-set start list")
    adds = []
    for c in commits:
        base, theirs = show(f"{c}~1", path, cwd), show(c, path, cwd)
        if base is None or theirs is None:
            raise Refuse(f"{c} has no {path} or no parent's")
        adds += hand_moves(base, theirs, path)[0]
    with open(f"{cwd}/{path}") as f:
        text, starts, n = apply_hand(f.read(), adds, path)
    with open(f"{cwd}/{path}", "w") as f:
        f.write(text)
    print("moved", starts, "table entries", n)


def resolve(port, commit, path, cwd):
    cfg = PORTS[port]
    if path in cfg["lists"]:
        rx, comment = cfg["lists"][path]
        with open(f"{cwd}/{path}") as f:
            return resolve_list_file(f.read(), rx, comment, path)
    if path == cfg["tsv"]:
        parts = (show(r, path, cwd) for r in (f"{commit}~1", "HEAD", commit))
        base, ours, theirs = parts
        if ours is None or theirs is None:
            raise Refuse(f"{path}: deleted on one side, merge by hand")
        return merge_tsv(base, ours, theirs, path)
    if path == cfg["hand"]:
        base, ours, theirs = (show(r, path, cwd) for r in (f"{commit}~1", "HEAD", commit))
        if None in (base, ours, theirs):
            raise Refuse(f"{path}: deleted on one side, merge by hand")
        adds, other = hand_moves(base, theirs, path)
        if other:
            raise Refuse(f"{path}: the commit changes more than moving starts into the head, merge by hand")
        return apply_hand(ours, adds, path)[0], []
    raise Refuse(f"{path}: not a list, subsystem table or hand-set file (Rust source and the rest are merged by hand)")


def pick(port, commit, cwd):
    sha = git("rev-parse", "--verify", f"{commit}^{{commit}}", cwd=cwd).stdout.strip()
    date = git("log", "-1", "--format=%ad", "--date=raw", sha, cwd=cwd).stdout.strip()
    env = dict(os.environ, GIT_COMMITTER_DATE=date, GIT_EDITOR="true")
    short = sha[:12]
    first = git("cherry-pick", sha, check=False, env=env, cwd=cwd)
    if first.returncode == 0:
        print("ok", short)
        return
    unmerged = git("diff", "--name-only", "--diff-filter=U", cwd=cwd).stdout.split()
    try:
        if not unmerged:
            raise Refuse(f"cherry-pick failed without conflicts: {first.stderr.strip()}")
        results, notes = {}, []
        for f in unmerged:
            text, n = resolve(port, sha, f, cwd)
            if MARKERS.search(text):
                raise Refuse(f"{f}: conflict markers left after resolving")
            results[f] = text
            notes += n
    except Refuse:
        if git("rev-parse", "-q", "--verify", "CHERRY_PICK_HEAD", check=False, cwd=cwd).returncode == 0:
            git("cherry-pick", "--abort", cwd=cwd)
        raise
    for f, text in results.items():
        with open(f"{cwd}/{f}", "w") as fh:
            fh.write(text)
        git("add", f, cwd=cwd)
    git("cherry-pick", "--continue", env=env, cwd=cwd)
    for n in notes:
        print("note:", n, file=sys.stderr)
    print("resolved", short, " ".join(results))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("pick", help="cherry-pick one commit, resolving list, TSV and hand.txt conflicts")
    p.add_argument("commit")
    p.add_argument("--port", choices=sorted(PORTS), required=True)
    h = sub.add_parser("hand", help="re-apply the commits' start moves to the port's hand.txt")
    h.add_argument("--port", choices=["ip35"], required=True)
    h.add_argument("commits", nargs="+", metavar="COMMIT")
    a = ap.parse_args(argv)
    try:
        cwd = git("rev-parse", "--show-toplevel").stdout.strip()
        if a.cmd == "pick":
            pick(a.port, a.commit, cwd)
        else:
            hand(a.port, a.commits, cwd)
    except Refuse as e:
        print(f"refused: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
