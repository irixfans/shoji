#!/usr/bin/env python3
"""usage: check-hal.py HAL.DLL NT_MIPS_DIR HAL-DEBUG-STRINGS.TXT [HAL-EXTRA.DEF]   Image-shape checks for a shoji HAL.

NT_MIPS_DIR is the MIPS directory of the NT 4.0 media (HAL*.DLL, NTOSKRNL.EXE, NTKRNLMP.EXE). HAL-EXTRA.DEF lists the exports of this
port's own that no media HAL has (our drivers import them): the kernel binds by ordinal, so they must come after the media HALs' 69.
HAL-DEBUG-STRINGS.TXT is the port's own list of text its trace and tick-log builds carry (they differ per port); none may be in the image.
Exits non-zero if any check fails; every check prints one line.
"""
import glob
import os
import struct
import sys

import pefile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import debugstrings  # noqa: E402

failures = 0


def check(name, ok, detail=''):
    global failures
    print('%s  %s%s' % ('ok  ' if ok else 'FAIL', name, '  ' + detail if detail else ''))
    failures += 0 if ok else 1


def load(path):
    return pefile.PE(path)


def exports(pe):
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
    return {s.name.decode(): s.ordinal for s in pe.DIRECTORY_ENTRY_EXPORT.symbols if s.name}


def main(hal_path, media, debug_strings, extra_def=None):
    pe = load(hal_path)
    fh, oh = pe.FILE_HEADER, pe.OPTIONAL_HEADER
    ref = load(os.path.join(media, 'HALFXS.DLL'))

    check('machine is R4000 (0x166)', fh.Machine == 0x166, hex(fh.Machine))
    check('characteristics match the media HALs', fh.Characteristics == ref.FILE_HEADER.Characteristics,
          '%#x vs %#x' % (fh.Characteristics, ref.FILE_HEADER.Characteristics))
    check('native subsystem, version 4.0', (oh.Subsystem, oh.MajorSubsystemVersion, oh.MinorSubsystemVersion) == (1, 4, 0))
    check('operating system and image version 4.0',
          (oh.MajorOperatingSystemVersion, oh.MinorOperatingSystemVersion, oh.MajorImageVersion, oh.MinorImageVersion) == (4, 0, 4, 0))
    check('image base is the media HALs\'', oh.ImageBase == ref.OPTIONAL_HEADER.ImageBase, hex(oh.ImageBase))
    check('section alignment is a page', oh.SectionAlignment == 0x1000)
    check('every section has a virtual size', all(s.Misc_VirtualSize for s in pe.sections))
    check('checksum is set', oh.CheckSum == pe.generate_checksum())
    wanted = debugstrings.load(debug_strings)
    with open(hal_path, 'rb') as f:
        present = debugstrings.found_in(f.read(), wanted)
    check('none of the port\'s %d trace and tick-log strings is in the image' % len(wanted), wanted and not present,
          ', '.join(map(repr, present)))

    mine = exports(pe)
    extras = [l.split()[0] for l in open(extra_def) if l.strip()] if extra_def else []
    ours = {n: mine.pop(n) for n in extras if n in mine}
    check('each extra export is there, after the 69 the kernel binds by ordinal', sorted(ours) == sorted(extras) and
          all(o > max(mine.values()) for o in ours.values()), str(ours))
    media_hals = sorted(glob.glob(os.path.join(media, 'HAL*.DLL')))
    check('compared against %d media HALs' % len(media_hals), len(media_hals) == 15)
    same = [os.path.basename(p) for p in media_hals if set(exports(load(p))) == set(mine)]
    check('69 exports, the same names as every media HAL', len(mine) == 69 and len(same) == len(media_hals),
          'same as %d of %d' % (len(same), len(media_hals)))
    ref_ord = exports(ref)
    check('ordinals match halfxs.dll', mine == ref_ord)
    entry = oh.AddressOfEntryPoint
    check('entry point is HalInitSystem', entry == {s.name.decode(): s.address for s in pe.DIRECTORY_ENTRY_EXPORT.symbols if s.name}['HalInitSystem'])
    code = [(s.VirtualAddress, s.VirtualAddress + s.Misc_VirtualSize) for s in pe.sections if s.Characteristics & 0x20000000]
    data_exports = [s.name.decode() for s in pe.DIRECTORY_ENTRY_EXPORT.symbols
                    if s.name and not any(a <= s.address < b for a, b in code)]
    ref_data = [s.name.decode() for s in ref.DIRECTORY_ENTRY_EXPORT.symbols if s.name and not any(
        a <= s.address < b for a, b in [(x.VirtualAddress, x.VirtualAddress + x.Misc_VirtualSize) for x in ref.sections if x.Characteristics & 0x20000000])]
    check('data exports match the media HAL\'s', sorted(data_exports) == sorted(ref_data), str(data_exports))

    # imports: only ntoskrnl.exe, every name exported by both kernels
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_IMPORT']])
    dlls = [e.dll.decode().lower() for e in pe.DIRECTORY_ENTRY_IMPORT]
    check('imports only ntoskrnl.exe', dlls == ['ntoskrnl.exe'], str(dlls))
    imported = [i.name.decode() for e in pe.DIRECTORY_ENTRY_IMPORT for i in e.imports if i.name]
    for kernel in ('NTOSKRNL.EXE', 'NTKRNLMP.EXE'):
        k = set(exports(load(os.path.join(media, kernel))))
        missing = [n for n in imported if n not in k]
        check('all %d imports resolve in %s' % (len(imported), kernel), not missing, ', '.join(missing))

    # relocations: walk the blocks the way the loader does (a HIGHADJ entry takes the next
    # 16-bit entry as its low half)
    rd = oh.DATA_DIRECTORY[5]
    raw = pe.get_data(rd.VirtualAddress, rd.Size)
    types, at = {}, 0
    in_image = lambda rva: any(s.VirtualAddress <= rva < s.VirtualAddress + s.Misc_VirtualSize for s in pe.sections)
    bad = 0
    while at + 8 <= len(raw):
        page, size = struct.unpack_from('<II', raw, at)
        if size < 8:
            break
        k = 8
        while k < size:
            (e,) = struct.unpack_from('<H', raw, at + k)
            t, off = e >> 12, e & 0xfff
            k += 2
            if t == 4:
                k += 2
            types[t] = types.get(t, 0) + 1
            if t and not in_image(page + off):
                bad += 1
        at += size
    check('base relocations present, only types the loader handles', sum(types.values()) > 100 and set(types) <= {0, 1, 2, 3, 4, 5}, str(types))
    check('every relocation lies in the image', bad == 0, '%d outside' % bad)
    check('not relocation-stripped', not fh.Characteristics & 1)

    # function table
    ed = oh.DATA_DIRECTORY[3]
    raw = pe.get_data(ed.VirtualAddress, ed.Size)
    ents = [struct.unpack_from('<5I', raw, 20 * i) for i in range(len(raw) // 20)]
    base = oh.ImageBase
    in_code = lambda a: any(base + lo <= a < base + hi for lo, hi in code)
    check('function table has entries, a whole number of them', ed.Size and ed.Size % 20 == 0, '%d entries' % len(ents))
    check('function table sorted, no overlaps', all(a[1] <= b[0] for a, b in zip(ents, ents[1:])) and all(e[0] < e[1] for e in ents))
    check('every entry lies in code with its prologue end inside', all(in_code(e[0]) and in_code(e[1] - 4) and e[0] <= e[4] <= e[1] for e in ents))
    check('no handlers in the HAL\'s own function table', all(e[2] == 0 and e[3] == 0 for e in ents))
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main(*sys.argv[1:5])
