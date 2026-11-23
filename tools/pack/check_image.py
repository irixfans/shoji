#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Check a packed flash image against the stock one it was made from.

    check_image.py PROMKIT IMAGE STOCK.prom.json [--env NAME=VALUE]... [--replaced NAME]...

promkit unpacks IMAGE; every sum must be good, every segment not named by
--replaced must have the stock segment's sha256, a replaced segment keeps the
stock segment's length, and with --env the env segment must equal the one
pack.py seeds. Exit status 1 when a check fails.
"""
import argparse
import json
import pathlib
import subprocess
import sys
import tempfile


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("promkit")
    ap.add_argument("image")
    ap.add_argument("stock")
    ap.add_argument("--replaced", action="append", default=[])
    ap.add_argument("--env", action="append", default=[])
    a = ap.parse_args()
    here = pathlib.Path(__file__).resolve().parent
    sys.path.insert(0, str(here))
    import pack

    with tempfile.TemporaryDirectory(dir=None) as d:
        subprocess.run([sys.executable, a.promkit, "unpack", a.image, "--out", d],
                       check=True, capture_output=True)
        got = json.loads(next(pathlib.Path(d).glob("*.prom.json")).read_text())
    want = json.loads(pathlib.Path(a.stock).read_text())
    ws = {s["name"]: s for s in want["segments"]}
    bad = 0
    sums = [(s["name"], c["rule"], c["ok"]) for s in got["segments"] for c in s["checks"]]
    print("sums: %d checks, %d bad" % (len(sums), sum(not ok for _, _, ok in sums)))
    bad += sum(not ok for _, _, ok in sums)
    env = None
    if a.env:
        seeds = dict(e.partition("=")[::2] for e in a.env)
        header, defaults = pack.load_env_record(here / "env-record.json")
        env = pack.env_segment(header, defaults, seeds)
    for s in got["segments"]:
        name = s["name"]
        if name in a.replaced:
            ok = s["length"] == ws[name]["length"]
            print("%-9s replaced, length %s %s" % (name, s["length"], "ok" if ok else "DIFFERS from stock"))
        elif name == "env" and env is not None:
            raw = pathlib.Path(a.image).read_bytes()
            off = int(s["offset"], 16)
            ok = raw[off:off + len(env)] == env
            print("%-9s seeded, equals the pack.py env segment: %s" % (name, "ok" if ok else "DIFFERS"))
        else:
            ok = s["sha256"] == ws[name]["sha256"]
            print("%-9s sha256 %s the stock one" % (name, "equals" if ok else "DIFFERS from"))
        bad += not ok
    sys.exit(1 if bad else 0)


main()
