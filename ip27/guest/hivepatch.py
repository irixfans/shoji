"""usage: hivepatch.py HIVE KEY VALUE DWORD|hex:BYTES

Sets an existing inline REG_DWORD (or, with hex:, the one to four bytes of an existing inline REG_BINARY) in a registry
hive without moving anything. hivexsh's setval rewrites the key and grows the hive by a bin each time. The edit is
tools/ntsetup/hivelib.py's; this is its command line, for bigdisk.sh and tools/bootcheck/exedisk.
"""
import importlib.util
import pathlib
import sys

spec = importlib.util.spec_from_file_location("hivelib", pathlib.Path(__file__).resolve().parents[2] / "tools/ntsetup/hivelib.py")
hivelib = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hivelib)
set_dword, set_binary = hivelib.set_dword, hivelib.set_binary

if __name__ == "__main__":
    path, key, name, value = sys.argv[1:5]
    data = bytearray(open(path, "rb").read())
    if value.startswith("hex:"):
        set_binary(data, key, name, bytes.fromhex(value[4:]))
    else:
        set_dword(data, key, name, int(value, 0))
    open(path, "wb").write(data)
