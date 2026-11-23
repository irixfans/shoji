"""Set or check registry values in one hive, inside the ntdisk container.

usage: regedit.py set|check HIVE SPEC.json
SPEC is a list of {"key": "A\\B", "name": "V", "type": "dword|sz|expand_sz",
"value": "..."}. set creates missing key nodes. check fails unless every
value is there as given, and prints "reg KEY NAME TYPE VALUE" for each.
"""
import json
import struct
import sys

import hivex

TYPES = {"dword": 4, "sz": 1, "expand_sz": 2}


def encode(kind, value):
    if kind == "dword":
        return struct.pack("<I", int(value, 0))
    return (value + "\0").encode("utf-16-le")


def decode(kind, raw):
    if kind == "dword":
        return str(struct.unpack("<I", raw)[0])
    return raw.decode("utf-16-le").rstrip("\0")


def node_at(hive, key, create):
    node = hive.root()
    for part in filter(None, key.split("\\")):
        child = hive.node_get_child(node, part)
        if child is None:
            if not create:
                raise SystemExit(f"regedit: no key {key}")
            child = hive.node_add_child(node, part)
        node = child
    return node


def set_values(path, spec):
    hive = hivex.Hivex(path, write=True)
    for item in spec:
        node = node_at(hive, item["key"], create=True)
        hive.node_set_value(node, {"key": item["name"],
                                   "t": TYPES[item["type"]],
                                   "value": encode(item["type"], item["value"])})
    hive.commit(None)


def check_values(path, spec):
    hive = hivex.Hivex(path)
    for item in spec:
        node = node_at(hive, item["key"], create=False)
        value = hive.node_get_value(node, item["name"])
        kind = item["type"]
        found = decode(kind, hive.value_value(value)[1])
        if hive.value_type(value)[0] != TYPES[kind] or (
                found != str(int(item["value"], 0)) if kind == "dword"
                else found != item["value"]):
            raise SystemExit(f"regedit: {item['key']} {item['name']} is "
                             f"{found!r}, not {item['value']!r}")
        print("reg", item["key"], item["name"], kind, found)


if __name__ == "__main__":
    mode, path, spec_path = sys.argv[1:]
    spec = json.load(open(spec_path))
    {"set": set_values, "check": check_values}[mode](path, spec)
