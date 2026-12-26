#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["git-filter-repo==2.47.0"]
# ///
"""Build the history to publish from main, in a new bare clone. The source only gains a tag.

usage: uv run rewrite.py SOURCE OUT [--max-run N]

First git filter-repo removes the files that must not be published and redacts what
tools/leakcheck matches, in file contents and paths; a kind allow.txt exempts under a path is left
as written there. The new tip must be the source's tip without the private CI and the launcher
patches, or the run fails. Then each run of consecutive commits
becomes one commit per group of areas that do not reference each other. A commit listed in
milestones.txt stays one commit of its own, with its message.

The source's tip is kept as the tag archive/pre-rewrite there. OUT receives filtered.git,
public.git (the result), map.txt (each source commit and what now holds it) and report.txt. Exit status 1 means a
check failed: see the report. The private name list is found as leakcheck finds it, and there
must be one; set both SHOJI_LEAK_TERMS and SHOJI_LEAK_DENYLIST to use two.
"""
import argparse
import collections
import importlib.machinery
import importlib.util
import os
import posixpath
import re
import shutil
import subprocess
import sys
import weakref

HERE = os.path.dirname(os.path.abspath(__file__))

CI = ".forge" "jo/"  # private, and names its secrets
# Never published, at any point in history. The launcher patches are found by content.
DROP = (
    "^" + re.escape(CI),
    r"^tools/scengen/data/ip32fw-4\.18/",                    # SGI's recorded outcomes, 50 MB of JSON
    r"^tools/scengen/(functions|routines)-ip32fw-4\.18",
    r"^ip32/prom/data/version\.bin$",                       # SGI's O2 version segment, generated now
)
# Records whose earlier versions are not published: only the last commit has them.
LATE = re.compile(r"^docs/(notebooks|plans|status)/")
# Redacting these would break the checker, or the rewrite's own test.
VERBATIM = ("tools/leakcheck/", "tools/history/")
# Rebuilt PROM sources. Their assembly has held SGI's instructions and comments do not say reliably which,
# so only the version that is published may carry any.
PROM_SOURCE = re.compile(r"(^|/)(prom|baseio)/.*\.rs$")
DOCS = "docs"
# source commits that stay single commits: "sha reason" per line
MILESTONES = os.path.join(HERE, "milestones.txt")
ARCHIVE = "refs/tags/archive/pre-rewrite"
BUILD = "build"
OWN_AREAS = ("chainload", "devarc", "docs", "drivers", "ip22", "ip27", "ip30", "ip32", "ip35", "recomp", "visws")


def load_leakcheck():
    path = os.path.join(HERE, "..", "leakcheck", "leakcheck")
    loader = importlib.machinery.SourceFileLoader("leakcheck", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("leakcheck", loader))
    sys.dont_write_bytecode = True
    loader.exec_module(mod)
    return mod


def launcher(m):
    def case(x):
        s = x.group(0)
        return "LAUNCHER" if s.isupper() else "Launcher" if s[0].isupper() else "launcher"
    return re.sub("(?i)origami", case, m)


def bench(m):
    # keep the separator and the case, so an identifier stays one word
    return re.sub("(?i)proof", lambda p: "TEST" if p[0].isupper() else "Test" if p[0].istitle() else "test", m)


def queue(m):
    if m.startswith("--"):
        return re.sub(r"\w+$", "$QUEUE", m)
    if " -p " in m:
        return re.sub(r"\w+$", "$PARTITION", m)
    return re.sub(r" `\w+`$", "", m)


def decision(m):
    if m.lower().startswith("work"):
        return "work area " + m[-1]
    out = "project decision" + ("s" if m.endswith("s") else "")
    return out[0].upper() + out[1:] if m[0].isupper() else out


REPLACE = {
    "private IPv4 address": lambda m: "192.0.2.1",
    "internal host name": lambda m: "host.example",
    "forge link": lambda m: "https://forge.example/owner/",
    "forge name": lambda m: "forge",
    "repository of the author's account": lambda m: m.split("/", 1)[1],
    "email address": lambda m: "(address removed)",
    "account name": lambda m: "user",
    "host path": lambda m: "/path/to/",
    "home directory": lambda m: "/path/to/home",
    "runtime directory": lambda m: "/path/to/run",
    "agent scratch path": lambda m: "/path/to/scratch",
    "private run tool": launcher,
    "private run tool variable": launcher,
    "private run tool by name": launcher,
    "private run tool name": launcher,
    "proof " "bench": bench,
    "secret store reference or gateway": lambda m: "secret-store",
    "batch queue": queue,
    "forge branch prefix": lambda m: m[3:],
    "forge pull request": lambda m: "an earlier change",
    "private repository issue": lambda m: "an earlier issue",
    "cluster job id": lambda m: "a batch job",
    "queue name": lambda m: m[:-1] + "example-" + m[-1],
    "agent or model name": lambda m: "helper",
    "session reference": lambda m: "another run",
    "internal role or branch": lambda m: "branch" if "/" in m else "maintainer",
    "planning vocabulary": decision,
    "private name": lambda m: "labhost",
}


class Redactor:
    def __init__(self, rules, allow, exemptions=()):
        self.rules, self.allow = rules, sorted(allow, key=len, reverse=True)
        self.exemptions = [(path, label) for path, label in exemptions if label]
        self.counts = collections.Counter()

    def exempt(self, path, label):
        return any(label == only and (path == f or (f.endswith("/") and path.startswith(f)))
                   for f, only in self.exemptions)

    def text(self, s, path=""):
        for i, a in enumerate(self.allow):
            s = s.replace(a, "\x01%d\x01" % i)
        # one replacement can complete another pattern
        for _ in range(4):
            changed = 0
            for label, rule in self.rules:
                if self.exempt(path, label):
                    continue
                s, n = rule.subn(lambda m: REPLACE[label](m.group(0)), s)
                self.counts[label] += n
                changed += n
            if not changed:
                break
        for i, a in enumerate(self.allow):
            s = s.replace("\x01%d\x01" % i, a)
        return s

    def data(self, b, path=""):
        if b"\0" in b[:8192]:
            return b
        return self.text(b.decode("utf-8", "surrogateescape"), path).encode("utf-8", "surrogateescape")


def git(repo, *args, data=None, env=None):
    p = subprocess.run(("git", "-C", repo) + args, input=data, capture_output=True,
                       env=None if env is None else {**os.environ, **env})
    if p.returncode:
        sys.exit("git %s: %s" % (" ".join(args[:4]), p.stderr.decode("utf-8", "replace").strip()))
    return p.stdout


def tree(repo, rev):
    """path -> (mode, sha) of every file in rev."""
    out = {}
    for rec in git(repo, "ls-tree", "-r", "-z", "--full-tree", rev).split(b"\0"):
        if rec:
            meta, path = rec.split(b"\t", 1)
            mode, _, sha = meta.decode().split()
            out[path.decode("utf-8", "surrogateescape")] = (mode, sha)
    return out


class Blobs:
    def __init__(self, repo):
        self.p = subprocess.Popen(["git", "-C", repo, "cat-file", "--batch"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE)
        weakref.finalize(self, lambda p: p.communicate(), self.p)

    def get(self, sha):
        return self.typed(sha)[1]

    def typed(self, sha):
        """(type, content) of an object."""
        self.p.stdin.write(sha.encode() + b"\n")
        self.p.stdin.flush()
        _, kind, size = self.p.stdout.readline().split()
        size = int(size)
        data = self.p.stdout.read(size)
        self.p.stdout.read(1)
        return kind.decode(), data


def milestones(path, source, ref):
    """The shas in the list, all of which must be in the source's history."""
    out = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.strip() and not line.startswith("#"):
                m = re.match(r"([0-9a-f]{40}) +\S", line)
                if not m:
                    sys.exit("%s: not a full sha and a reason: %s" % (path, line.strip()))
                out.append(m.group(1))
    missing = set(out) - set(git(source, "rev-list", ref).decode().split())
    if missing:
        sys.exit("milestones not in the source's %s: %s" % (ref, " ".join(sorted(missing))))
    return out


def archive(source, ref):
    """Keep the tip the history is rewritten from."""
    tip = git(source, "rev-parse", ref + "^{commit}").decode().strip()
    have = git(source, "for-each-ref", "--format=%(objectname)", ARCHIVE).decode().strip()
    if have and have != tip:
        sys.exit("%s already keeps %s" % (ARCHIVE, have))
    git(source, "update-ref", ARCHIVE, tip)


# ---- step 1: filter-repo

def filtered(source, ref, dest, redactor):
    """A bare clone of ref with removals and redactions applied to every commit."""
    import git_filter_repo as fr

    subprocess.run(["git", "clone", "-q", "--bare", "--no-local", "--single-branch", "--no-tags",
                    "--branch", ref, source, dest], check=True)
    tip = tree(dest, ref)
    blobs = Blobs(dest)
    drop = re.compile("|".join("(?:%s)" % d for d in DROP))
    removed, patches, replaced, cache = set(), set(), set(), {}

    def rewrite(path, blob_id, value):
        data = value.get_contents_by_identifier(blob_id)
        if path.endswith((".patch", ".diff")) and re.search(rb"tools/orig" rb"ami|orig" rb"ami_lib", data):
            patches.add(path)
            return None
        if PROM_SOURCE.search(path) and b"naked_asm" in data:
            # history carries only the published version of such a file, or nothing
            if path not in tip:
                return None
            data = blobs.get(tip[path][1])
            replaced.add(path)
        new = data if path.startswith(VERBATIM) else redactor.data(data, path)
        return value.insert_file_with_contents(new)

    def file_info(filename, mode, blob_id, value):
        path = filename.decode("utf-8", "surrogateescape")
        if drop.search(path):
            removed.add(path)
            return (None, mode, blob_id)
        name = path if path.startswith(VERBATIM) else redactor.text(path)
        if blob_id is None or mode == b"160000":
            return (name.encode("utf-8", "surrogateescape"), mode, blob_id)
        key = (blob_id, path)
        if key not in cache:
            cache[key] = rewrite(path, blob_id, value)
        if cache[key] is None:
            removed.add(path)
            return (None, mode, blob_id)
        return (name.encode("utf-8", "surrogateescape"), mode, cache[key])

    args = fr.FilteringOptions.parse_args(["--force", "--quiet", "--refs", "refs/heads/" + ref])
    cwd = os.getcwd()
    os.chdir(dest)
    try:
        fr.RepoFilter(args, file_info_callback=file_info,
                      message_callback=lambda m: redactor.data(m)).run()
    finally:
        os.chdir(cwd)
    return removed, patches, replaced


# ---- step 2: grouping

Commit = collections.namedtuple("Commit", "sha day an ae ad cn ce subject paths")


def log(repo, ref):
    raw = git(repo, "log", "--reverse", "--no-renames", "--name-only", "-z", "--date=iso-strict",
              "--format=%x01%H%x00%an%x00%ae%x00%ad%x00%cn%x00%ce%x00%s%x00", ref)
    out = []
    for rec in raw.decode("utf-8", "surrogateescape").split("\x01")[1:]:
        sha, an, ae, ad, cn, ce, subject, rest = rec.split("\0", 7)
        out.append(Commit(sha, ad[:10], an, ae, ad, cn, ce, subject,
                          {p.lstrip("\n") for p in rest.split("\0") if p.strip("\n")}))
    return out


def runs(commits, hi, keep=()):
    """Consecutive commits; a run ends when it is full or a later day starts. A kept commit is alone."""
    run, newest = [], ""
    for c in commits:
        if run and (len(run) >= hi or c.day > newest or c.sha in keep or run[-1].sha in keep):
            yield run
            run = []
        run.append(c)
        newest = max(newest, c.day)
    if run:
        yield run


def area(path):
    top, _, rest = path.partition("/")
    if not rest:
        return BUILD
    if top == "crates" or path.startswith("tools/toolchain/"):
        return BUILD
    if top == "tools":
        return "tools/" + rest.partition("/")[0]
    return top


REF = re.compile(r'(?:\bpath\s*=\s*"([^"]+)"|#\[path\s*=\s*"([^"]+)"\]|\binclude(?:_str|_bytes)?!\(\s*"([^"]+)")')


class Refs:
    """The relative paths each manifest and Rust source names, cached by blob."""

    def __init__(self, repo):
        self.blobs, self.cache = Blobs(repo), {}

    def of(self, path, sha):
        if not (path.endswith(".rs") or posixpath.basename(path) == "Cargo.toml"):
            return ()
        if sha not in self.cache:
            text = self.blobs.get(sha).decode("utf-8", "replace")
            self.cache[sha] = [next(g for g in m if g) for m in REF.findall(text)]
        base = posixpath.dirname(path)
        return [posixpath.normpath(posixpath.join(base, r)) for r in self.cache[sha]]


def components(old, new, changed, refs):
    """Split the changed paths so that no part refers into another, or took files from it."""
    parent = {area(p): area(p) for p in changed}

    def find(a):
        while parent[a] != a:
            a = parent[a]
        return a

    def union(a, b):
        if a in parent and b in parent:
            parent[find(a)] = find(b)

    for side in (old, new):
        for path, (_, sha) in side.items():
            if area(path) in parent:
                for target in refs.of(path, sha):
                    union(area(path), area(target + "/x" if target in OWN_AREAS else target))
    gone = {old[p][1]: area(p) for p in changed if p not in new}
    for p in changed:
        if p not in old and new[p][1] in gone:
            union(area(p), gone[new[p][1]])
    out = collections.defaultdict(list)
    for p in changed:
        out[find(area(p))].append(p)
    # the tools that stand alone go in one commit
    alone = [root for root, paths in out.items() if all(area(p).startswith("tools/") for p in paths)]
    if alone:
        out[alone[0]] = [p for root in alone for p in out.pop(root)]
    return list(out.values())


def subjects(commits):
    """The subjects in order, without reverts and what they reverted."""
    reverted = {m.group(1) for c in commits for m in [re.match(r'Revert "(.*)"$', c.subject)] if m}
    return list(dict.fromkeys(c.subject for c in commits
                              if c.subject not in reverted and not c.subject.startswith('Revert "')))


def message(paths, commits, last):
    size = collections.Counter(area(p).partition("/")[0] for p in paths)
    names = sorted(size, key=lambda a: (-size[a], a))
    head = ", ".join(names[:3]) + (" and %d more" % (len(names) - 3) if len(names) > 3 else "")
    days = sorted({c.day for c in commits}) or [last.day]
    span = days[0] if len(days) == 1 else "%s to %s" % (days[0], days[-1])
    body = "".join("- %s\n" % s for s in subjects(commits))
    return "%s: work of %s\n\n%s" % (head, span, body)


def grouped(source_repo, ref, dest, hi, keep):
    """Write the grouped history to dest. Returns the number of new commits, and which of them
    hold each old one."""
    subprocess.run(["git", "clone", "-q", "--bare", "--no-local", source_repo, dest], check=True)
    commits = log(source_repo, ref)
    index = os.path.join(os.path.abspath(dest), "group.index")
    env = {"GIT_INDEX_FILE": index}
    refs = Refs(dest)
    head, old, chain = None, {}, []
    held = collections.defaultdict(list)

    def commit(info, last, text):
        nonlocal head
        # removals first, so a file can turn into a directory
        lines = sorted(info, key=lambda x: not x.startswith("0 "))
        git(dest, "update-index", "--index-info", env=env,
            data="".join(lines).encode("utf-8", "surrogateescape"))
        written = git(dest, "write-tree", env=env).decode().strip()
        who = {"GIT_AUTHOR_NAME": last.an, "GIT_AUTHOR_EMAIL": last.ae, "GIT_AUTHOR_DATE": last.ad,
               "GIT_COMMITTER_NAME": last.cn, "GIT_COMMITTER_EMAIL": last.ce, "GIT_COMMITTER_DATE": last.ad}
        head = git(dest, "commit-tree", written, *(["-p", head] if head else []), env=who,
                   data=text.encode("utf-8", "surrogateescape")).decode().strip()
        chain.append(head)

    def lines_of(new, paths):
        return ["%s %s\t%s\n" % (*new[p], p) if p in new else "0 %s\t%s\n" % ("0" * 40, p) for p in paths]

    for run in runs(commits, hi, keep):
        new = {p: v for p, v in tree(dest, run[-1].sha).items() if not LATE.match(p)}
        changed = [p for p in sorted(set(old) | set(new)) if old.get(p) != new.get(p)]
        parts = []
        if run[0].sha in keep:
            text = git(dest, "cat-file", "commit", run[0].sha).split(b"\n\n", 1)[1]
            commit(lines_of(new, changed), run[0], text.decode("utf-8", "surrogateescape"))
            held[run[0].sha].append(head)
        for paths in [] if run[0].sha in keep else components(old, new, changed, refs):
            mine = [c for c in run if c.paths.intersection(paths)]
            # dated by its latest day, not its last commit, which can be an older day's
            parts.append((max(reversed(mine or run), key=lambda c: c.day), mine, paths))
        parts.sort(key=lambda t: run.index(t[0]))
        for last, mine, paths in parts:
            commit(lines_of(new, paths), last, message(paths, mine, last))
            for c in mine:
                held[c.sha].append(head)
        if new != (tree(dest, head) if head else {}):
            sys.exit("the grouped tree differs from %s" % run[-1].sha)
        old = new
    tip = commits[-1]
    late = ["%s %s\t%s\n" % (*v, p) for p, v in tree(dest, tip.sha).items() if LATE.match(p)]
    if late:
        commit(late, tip, "docs: notebooks, plans and status as of %s\n" % tip.day)
        for c in commits:
            if any(LATE.match(p) for p in c.paths):
                held[c.sha].append(head)
    if git(dest, "rev-parse", head + "^{tree}") != git(dest, "rev-parse", tip.sha + "^{tree}"):
        sys.exit("the grouped tree differs from %s" % tip.sha)
    linked = [ln.split() for ln in git(dest, "rev-list", "--reverse", "--parents", head).decode().splitlines()]
    if linked != [chain[:1]] + [[c, parent] for parent, c in zip(chain, chain[1:])]:
        sys.exit("the new commits do not form one chain")
    git(dest, "update-ref", "refs/heads/" + ref, head)
    os.remove(index)
    git(dest, "remote", "remove", "origin")
    git(dest, "reflog", "expire", "--expire=now", "--all")
    git(dest, "gc", "-q", "--prune=now")
    return len(chain), held


# ---- checks

def missing_refs(repo, rev, refs):
    files = tree(repo, rev)
    dirs = {posixpath.dirname(p) for p in files}
    for d in list(dirs):
        while d:
            d = posixpath.dirname(d)
            dirs.add(d)
    return {(p, t) for p, (_, sha) in files.items() for t in refs.of(p, sha) if t not in files and t not in dirs}


def leaks(repo, ref, lk, redactor, idents):
    """What the lists still match in any message, path or blob of the history, binary files too."""
    rules, allow = redactor.rules, redactor.allow
    private = [r for r in rules if r[0] == "private name"]
    hits = ["%s %s: %s: %s" % (sha[:12], where, label, m) for sha, ident, body in lk.messages(repo, [ref])
            for where, label, m in lk.scan_commit(rules, allow, idents, ident, body)]
    for p in set(git(repo, "log", "--no-renames", "--name-only", "-z", "--format=", ref).split(b"\0")):
        path = p.decode("utf-8", "replace").strip("\n")
        hits += ["%s path: %s: %s" % (path, label, m) for _, label, m in lk.scan_text(rules, allow, path)
                 if not redactor.exempt(path, label)]
    blobs = Blobs(repo)
    for rec in git(repo, "rev-list", "--objects", ref).decode("utf-8", "replace").split("\n"):
        sha, _, path = rec.partition(" ")
        if not path:
            continue
        kind, data = blobs.typed(sha)
        if kind != "blob":
            continue
        # binary files and the checker's own are not rewritten: held to the private names only
        verbatim = path.startswith(VERBATIM)
        use = private if verbatim or b"\0" in data[:8192] else rules
        hits += ["%s:%d %s: %s: %s" % (path, n, sha[:10], label, m)
                 for n, label, m in lk.scan_text(use, allow + idents if verbatim else allow,
                                                 data.decode("utf-8", "replace"))
                 if not redactor.exempt(path, label)]
    return sorted(set(hits))


def check(source, ref, public, removed, patches, replaced, left):
    """Compare the two tips, and look at every blob and tree of the result."""
    report, ok = [], True
    # fetch the source somewhere else, so the result never holds an unpublished object
    both = os.path.join(os.path.dirname(public), "check.git")
    subprocess.run(["git", "clone", "-q", "--bare", "--shared", public, both], check=True)
    git(both, "fetch", "-q", "--no-tags", source, ref)
    old, new = tree(both, "FETCH_HEAD"), tree(both, ref)
    blobs = Blobs(both)
    gone = sorted(set(old) - set(new))
    wrong = [p for p in gone if not (p in patches or p.startswith(CI))]
    wrong += sorted(p for p in set(new) if old.get(p) != new[p])
    ok = not wrong and not left
    report.append("leak check hits in the whole history: %d" % len(left))
    report += ["  LEAK " + h for h in left]
    report.append("tip: %d files, %d removed, %d unexpected differences" % (len(new), len(gone), len(wrong)))
    report += ["  removed " + p for p in gone] + ["  UNEXPECTED " + p for p in wrong]
    report.append("paths removed from history: %d" % len(removed))
    report += ["  " + p for p in sorted(removed)]
    report.append("files whose history holds only the tip version, for PROM assembly: %d" % len(replaced))
    report += ["  " + p for p in sorted(replaced)]

    refs, broken, prev = Refs(public), [], set()
    for rev in git(public, "rev-list", "--reverse", ref).decode().split():
        now = missing_refs(public, rev, refs)
        if now - prev:
            broken.append("  %s %s" % (rev[:12], sorted(now - prev)[:4]))
        prev = now
    report.append("commits that add a reference to a missing file: %d" % len(broken))
    report += broken

    lines = git(public, "cat-file", "--batch-all-objects",
                "--batch-check=%(objecttype) %(objectname) %(objectsize)").decode().split("\n")
    big = [ln.split() for ln in lines if ln.startswith("blob ") and int(ln.split()[2]) > 5_000_000]
    report.append("blobs over 5 MB: %d" % len(big))
    report += ["  %s %s" % (s, n) for _, s, n in big]
    magic = []
    for ln in lines:
        if ln.startswith("blob "):
            head = blobs.get(ln.split()[1])[:4]
            if head[:2] == b"MZ" or head in (b"MSCF", b"\x7fELF"):
                magic.append("  %s %r" % (ln.split()[1], head))
    report.append("executable or cabinet blobs: %d" % len(magic))
    report += magic
    tip_sha = git(both, "rev-parse", "FETCH_HEAD").decode().strip()
    before = int(git(both, "rev-list", "--count", "FETCH_HEAD"))
    shutil.rmtree(both)
    return tip_sha, before, report, ok


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("source")
    ap.add_argument("out")
    ap.add_argument("--ref", default="main")
    ap.add_argument("--max-run", type=int, default=100)
    a = ap.parse_args(argv)

    lk = load_leakcheck()
    source = os.path.abspath(a.source)
    private = lk.load_private(HERE)
    if not private:
        sys.exit("no private name list: set SHOJI_LEAK_TERMS or SHOJI_LEAK_DENYLIST")
    strings, exemptions, idents = lk.load_allow()
    redactor = Redactor(lk.load_terms() + private, strings, exemptions)
    listed = milestones(MILESTONES, source, a.ref)
    archive(source, a.ref)
    os.makedirs(a.out)
    flt, public = os.path.join(a.out, "filtered.git"), os.path.join(a.out, "public.git")
    removed, patches, replaced = filtered(source, a.ref, flt, redactor)
    with open(os.path.join(flt, "filter-repo", "commit-map")) as f:
        moved = dict(line.split() for line in f if not line.startswith("old"))
    gone = [s for s in listed if moved[s] == "0" * 40]
    if gone:
        sys.exit("nothing is left of these milestones after filtering: %s" % " ".join(gone))
    count, held = grouped(flt, a.ref, public, a.max_run, {moved[s] for s in listed})
    with open(os.path.join(a.out, "map.txt"), "w") as f:
        for old in git(source, "rev-list", "--reverse", a.ref).decode().split():
            f.write("%s %s\n" % (old, " ".join(held.get(moved.get(old), ["-"]))))
    counts = dict(redactor.counts)
    left = leaks(public, a.ref, lk, redactor, idents)
    tip_sha, before, report, ok = check(source, a.ref, public, removed, patches, replaced, left)
    report = ["source %s" % tip_sha,
              "commits: %d before, %d after filtering, %d after grouping"
              % (before, int(git(flt, "rev-list", "--count", a.ref)), count),
              "milestones kept: %d" % len(listed),
              "replacements: %s" % counts] + report
    with open(os.path.join(a.out, "report.txt"), "w", encoding="utf-8", errors="surrogateescape") as f:
        f.write("\n".join(report) + "\n")
    print("\n".join(ln for ln in report if not ln.startswith("  ")))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
