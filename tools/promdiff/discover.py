"""Find a machine's scenario files by name, so a new file needs no registry line.

Each file registers its scenarios when imported. `scenarios.py` and `scenarios_ip35.py` call `load` after their own
scenarios and helpers are defined, because the files import those helpers back from them.
"""
import importlib
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

# The IP27 files are the early lettered packages (w, aa, nw01 ...) and everything named for the port.
PATTERNS = {
    "ip27": re.compile(r"scenarios_(?:[a-z]{1,2}|nw\d+|ip27_\w+)\.py"),
    "ip35": re.compile(r"scenarios_ip35_\w+\.py"),
}


def names(machine, directory=HERE):
    """The module names of `machine`'s scenario files in `directory`, sorted."""
    return sorted(f[:-3] for f in os.listdir(directory) if PATTERNS[machine].fullmatch(f))


def load(machine, directory=HERE):
    """Import each of them, which registers their scenarios."""
    if directory not in sys.path:
        sys.path.insert(0, directory)
    for name in names(machine, directory):
        importlib.import_module(name)
