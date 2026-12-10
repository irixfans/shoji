#!/usr/bin/env python3
"""Helpers for the OEM-install probes (tools/ntsetup/probe). Everything here edits text or bytes it is handed; none of it reads the user's CD.

  sections FILE...                 each INF or SIF section header with its count of entries, nothing else
  extend IN.SIF ADD OUT.SIF        IN with the lines of ADD inserted after the last line of each named section, and a new section's
                                   lines at the end; ADD is `[Section]` headers each followed by the lines to add. Fails if a named
                                   section appears twice in IN, or if removing the added lines would not give IN back
  retag FILE OLD NEW               replaces OLD with NEW (the same length) in a binary, which must hold it exactly once
  phases LOG TEXT                  one line per phase of a serial log (text mode, GUI mode, the installed system: the loader reading the
                                   installed osloader.exe starts the next) saying how many lines hold TEXT, with the first two quoted
  manifest IN.toml OUT.toml [--drop DEST]... [--add DEST=SOURCE]... [--no-driver] [--legacy DEST]...
                                   a mkoem manifest with files dropped and added (SOURCE as in the manifest: a file name or build:NAME),
                                   with its [[driver]] tables removed (a probe that lists its own TXTSETUP.SIF), and with DEST named in
                                   legacy_standins (a probe that lays a stand-in over the CD)
  driverlines IN.toml OUT.add      the TXTSETUP.SIF lines IN's [[driver]] tables add, as an `extend` add-file, for a probe that adds more to them
"""
import argparse
import importlib.util
import pathlib
import re
import sys
import tomllib

# -I keeps this directory off sys.path, so the shared SIF editing is loaded by path
_spec = importlib.util.spec_from_file_location("sifedit", pathlib.Path(__file__).resolve().parent.parent / "sifedit.py")
sifedit = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(sifedit)
entries, split_sections, parse_add, extend, added_only = sifedit.entries, sifedit.split_sections, sifedit.parse_add, sifedit.extend, sifedit.added_only


def section_counts(text):
    return [(name, len(entries(body))) for name, body in split_sections(text) if name is not None]


def retag(data, old, new):
    if len(old) != len(new):
        raise ValueError(f"{old!r} and {new!r} differ in length")
    n = data.count(old)
    if n != 1:
        raise ValueError(f"{old!r} occurs {n} times, not once")
    return data.replace(old, new)


OSLOADER = re.compile(r"executing scsi\(0\)disk\(1\)rdisk\(0\)partition\(1\)\\os\\winnt40\\osloader\.exe")
PHASES = ("text mode", "GUI mode", "the installed system")


def phases(log, needle):
    """[(phase name, [lines holding NEEDLE])] for a serial log's text."""
    out, n = [[] for _ in PHASES], 0
    for line in log.splitlines():
        if OSLOADER.search(line):
            n = min(n + 1, len(PHASES) - 1)
        elif needle in line:
            out[n].append(line.strip())
    return list(zip(PHASES, out))


def phase_lines(log, needle):
    return [f"{name} prints {needle!r}: {'yes' if hits else 'no'} ({len(hits)} lines" + "".join(f"; '{h[:100]}'" for h in hits[:2]) + ")"
            for name, hits in phases(log, needle)]


def manifest(text, drop, add, no_driver=False, legacy=()):
    """A mkoem manifest's text without the [[file]] tables whose dest is in DROP (and without its [[driver]] tables when NO_DRIVER), with ADD's
    (dest, source) appended and LEGACY named in legacy_standins."""
    blocks = re.split(r"(?m)^(?=\[\[)", text)
    keep = [b for b in blocks if not (no_driver and b.startswith("[[driver]]"))
            and not any(re.search(rf'(?m)^dest = "{re.escape(d)}"$', b) for d in drop)]
    head = f"legacy_standins = {list(legacy)!r}\n\n".replace("'", '"') if legacy else ""
    return head + "".join(keep) + "".join(f'\n[[file]]\ndest = "{d}"\nsource = "{s}"\n' for d, s in add)


def driver_add(text):
    """The `extend` add-file for the [[driver]] tables of a manifest's TEXT."""
    lines = sifedit.driver_lines(tomllib.loads(text).get("driver", []))
    return "".join(f"[{sec}]\n" + "".join(f"{l}\n" for l in body) for sec, body in lines.items())


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("sections")
    s.add_argument("files", nargs="+")
    e = sub.add_parser("extend")
    e.add_argument("inp")
    e.add_argument("add")
    e.add_argument("out")
    r = sub.add_parser("retag")
    r.add_argument("file")
    r.add_argument("old")
    r.add_argument("new")
    ph = sub.add_parser("phases")
    ph.add_argument("log")
    ph.add_argument("needle")
    m = sub.add_parser("manifest")
    m.add_argument("inp")
    m.add_argument("out")
    m.add_argument("--drop", action="append", default=[])
    m.add_argument("--add", action="append", default=[])
    m.add_argument("--no-driver", action="store_true")
    m.add_argument("--legacy", action="append", default=[])
    dl = sub.add_parser("driverlines")
    dl.add_argument("inp")
    dl.add_argument("out")
    a = ap.parse_args(argv[1:])
    if a.cmd == "sections":
        for f in a.files:
            print(f"== {f.rsplit('/', 1)[-1]}")
            for name, n in section_counts(open(f, encoding="latin-1").read()):
                print(f"{n:5d} [{name}]")
    elif a.cmd == "extend":
        text = open(a.inp, encoding="latin-1", newline="").read()
        with open(a.out, "w", encoding="latin-1", newline="") as fh:
            fh.write(extend(text, parse_add(open(a.add, encoding="latin-1").read())))
    elif a.cmd == "retag":
        data = open(a.file, "rb").read()
        open(a.file, "wb").write(retag(data, a.old.encode(), a.new.encode()))
    elif a.cmd == "phases":
        print("\n".join(phase_lines(open(a.log, errors="replace").read(), a.needle)))
    elif a.cmd == "driverlines":
        open(a.out, "w").write(driver_add(open(a.inp).read()))
    else:
        text = open(a.inp).read()
        open(a.out, "w").write(manifest(text, a.drop, [tuple(x.split("=", 1)) for x in a.add], a.no_driver, a.legacy))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
