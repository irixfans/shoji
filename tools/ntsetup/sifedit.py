"""TXTSETUP.SIF editing shared by mktxtsetup, mkoem and the probes (tools/ntsetup/probes/oemprobe.py). Text only: nothing here reads the user's CD.

`extend` inserts lines after the last entry of each named section and keeps every original line; `driver_lines` is what a [[driver]] table adds
(the retail file's own forms, as the oem-kbd-* probes in tools/ntsetup/probes ran them); `retail_collisions` finds our names and identifiers that a retail line already uses."""
import re

TEXT_CLASSES = ("keyboard", "display")
SECTION = re.compile(r"\s*\[(.*)\]\s*$")


def entries(lines):
    return [l for l in lines if l.strip() not in ("", "\x1a") and not l.lstrip().startswith(";") and not l.lstrip().startswith("[")]


def split_sections(text):
    """[(name or None, [lines])]: the file as header and body, in order; line endings dropped."""
    out = [(None, [])]
    for line in text.split("\n"):
        line = line.rstrip("\r")
        m = SECTION.match(line)
        if m:
            out.append((m.group(1), []))
        else:
            out[-1][1].append(line)
    return out


def parse_add(text):
    """{section: [lines]} in the order given."""
    out, cur = {}, None
    for line in text.splitlines():
        m = SECTION.match(line)
        if m:
            cur = out.setdefault(m.group(1), [])
        elif line.strip() and not line.lstrip().startswith(";") and cur is not None:
            cur.append(line.rstrip())
    return out


def extend(text, add):
    """TEXT with ADD's lines inserted. Uses the file's own line ending and keeps every original line."""
    eol = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(eol)
    end_mark = lines[-1] in ("", "\x1a")
    mark = lines.pop() if end_mark else None
    heads = {}
    for i, l in enumerate(lines):
        m = SECTION.match(l)
        if m:
            heads.setdefault(m.group(1).lower(), []).append(i)
    inserts, tail = {}, []
    for sec, new in add.items():
        where = heads.get(sec.lower(), [])
        if len(where) > 1:
            raise ValueError(f"[{sec}] appears {len(where)} times in the file")
        if not where:
            tail += ["", f"[{sec}]"] + new
            continue
        nxt = next((j for j in sorted(h for hs in heads.values() for h in hs) if j > where[0]), len(lines))
        last = where[0]
        for j in range(where[0] + 1, nxt):
            if entries([lines[j]]):
                last = j
        inserts.setdefault(last + 1, []).extend(new)
    out = []
    for i, l in enumerate(lines):
        out += inserts.get(i, [])
        out.append(l)
    out += inserts.get(len(lines), [])
    out += tail
    new_text = eol.join(out) + (eol + mark if end_mark else "")
    if not added_only(text, new_text):
        raise ValueError("the extended file is not the original plus added lines")
    return new_text


def added_only(old, new):
    """True when OLD's lines are a subsequence of NEW's, in order, with the same line endings. Takes str or bytes; lines end at LF, so a CR stays in its line."""
    nl = b"\n" if isinstance(old, bytes) else "\n"
    a, b = old.split(nl), new.split(nl)
    i = 0
    for line in b:
        if i < len(a) and line == a[i]:
            i += 1
    return i == len(a)


def section_body(text, name):
    """The entry lines of the first section called NAME (any case), or None."""
    for sec, body in split_sections(text):
        if sec is not None and sec.lower() == name.lower():
            return entries(body)
    return None


def pairs(text, name):
    """[(key, value)] of `key = value` entries of a section, quotes off both and the key lower case."""
    out = []
    for l in section_body(text, name) or []:
        k, eq, v = l.partition("=")
        if eq:
            out.append((k.strip().strip('"').lower(), v.strip().strip('"')))
    return out


def quote(value, force=False):
    return f'"{value}"' if force or not re.fullmatch(r"[A-Za-z0-9_*\-]+", value) else value


def stock_entry(sif_text, sec, service, key=None):
    """(key, value) of the retail [SEC] line whose last field is SERVICE, or the one called KEY. ValueError unless exactly one matches."""
    found = []
    for l in section_body(sif_text or "", sec) or []:
        k, eq, v = l.partition("=")
        if eq and (k.strip().lower() == key.lower() if key else v.rsplit(",", 1)[-1].strip().strip('"').lower() == service.lower()):
            found.append((k.strip(), v.strip()))
    if len(found) != 1:
        raise ValueError(f"[{sec}] has {len(found)} retail entries for service {service}" + (f" and key {key}" if key else "") + "; name the one with stock_key")
    return found[0]


def dll_file(d):
    """The file name of a driver's display DLL: the build name its `dll` gives (`build:rad4disp.dll`), which is `NAME.dll` unless the DLL has a name of its own."""
    return d["dll"].partition(":")[2].lower() if d.get("dll") else None


def text_tables(manifest):
    """The tables a built manifest extends TXTSETUP.SIF from: its [[driver]]s, then its [[hal]]s and [[scsimap]]s as the classes computer and scsi."""
    extra = [{**t, "class": c, "routes": ["text"]} for k, c in (("hal", "computer"), ("scsimap", "scsi")) for t in manifest.get(k, [])]
    return list(manifest.get("driver", [])) + extra


def driver_lines(drivers, sif_text=None):
    """{section: [lines]} that the text-mode [[driver]] tables add: the maps for their identifiers, the entries, the file lists and the loader's list.
    The keyboard class is both keyboard and pointer (one service, as i8042prt is) and goes in [Extenders.Load] so the loader starts it.
    A `stock` driver adds only the maps and copies of the retail entries (read from SIF_TEXT) for that stock service: nothing of ours is loaded or installed."""
    add = {}

    def put(sec, line):
        # two computers of a family that share one HAL file name it once
        if line not in add.setdefault(sec, []):
            add[sec].append(line)

    for d in drivers:
        if "text" not in d.get("routes", []):
            continue
        n, cls = d["name"], d["class"]
        if cls == "computer":
            put("Computer", f'{n} = "{d["description"]}",files.none')
            put("Map.Computer", f"{n} = {quote(d['identifier'])}")
            put("Hal", f"{n} = {d['file']}, ,hal.dll")
            put("Hal.Load", f"{n} = {d['file']}")
            put("SourceDisksFiles.mips", f"{d['file']} = 1,,,,,,_x,1,3")
            continue
        if cls == "scsi":
            put("Map.SCSI", f"{n} = *{d['identifier']}")
            if d.get("sys"):
                put("SCSI.Load", f"{n} = {n}.sys,4")
                put("SCSI", f'{n} = "{d["description"]}"')
                put("SourceDisksFiles.mips", f"{n}.sys = 1,,,,,,_x,4,1")
            continue
        if d.get("stock"):
            put("Map.Keyboard", f"{n} = {quote(d['identifier'])}")
            put("Map.Mouse", f"{d['pointer_key']} = {quote(d['pointer_identifier'], True)}")
            put("Keyboard", f"{n} = {stock_entry(sif_text, 'Keyboard', d['stock'], d.get('stock_key'))[1]}")
            put("Mouse", f"{d['pointer_key']} = {stock_entry(sif_text, 'Mouse', d['stock'], d.get('stock_pointer_key'))[1]}")
            continue
        if cls == "net":
            # Microsoft's own adapters: the miniport in the drivers directory, the OEMNAD script left in the source directory for the network pages
            put("SourceDisksFiles.mips", f"{n}.sys = 1,,,,,,,4,1")
            put("SourceDisksFiles.mips", f"{d['inf']} = 1,,,,,,,2,0,0")
            # sgimkiso's PCI ID hints for Setup's adapter search, once
            if d.get("pci"):
                put("SourceDisksFiles.mips", "sgioemdh.inf = 1,,,,,,,20,0,0,netoemdh.inf")
            continue
        files = f"files.{n}"
        put("SourceDisksFiles.mips", f"{n}.sys = 1,,,,,,_x,4,1")
        if d.get("dll"):
            put("SourceDisksFiles.mips", f"{dll_file(d)} = 1,,,,,,,2,1")
        if cls == "keyboard":
            put("Map.Keyboard", f"{n} = {quote(d['identifier'])}")
            put("Map.Mouse", f"{d['pointer_key']} = {quote(d['pointer_identifier'], True)}")
            put("Keyboard", f'{n} = "{d["description"]}",{files},{n}')
            put("Mouse", f'{d["pointer_key"]} = "{d["pointer_description"]}",{files},{n}')
            put("Extenders.Load", f"{n} = {n}.sys,4")
        elif cls == "display":
            put("Map.Display", f"{n} = " + (f"*{d['identifier']}" if d.get("match", "substring") == "substring" else quote(d["identifier"], True)))
            put("Display.Load", f"{n} = {n}.sys")
            put("Display", f'{n} = "{d["description"]}",{files}')
        put(files, f"{n}.sys,4")
        if d.get("dll"):
            put(files, f"{dll_file(d)},2")
    return add


def _maps(add):
    """[(section, key, pattern)] of our [Map.*] lines."""
    out = []
    for sec, lines in add.items():
        if sec.lower().startswith("map."):
            for l in lines:
                k, _, v = l.partition("=")
                out.append((sec.lower(), k.strip().lower(), v.strip().strip('"')))
    return out


def _clash(ours, retail):
    """Whether two Map patterns can match one identifier. `*X` is a substring match, anything else is the whole string; case is ignored (the safe side)."""
    o, r = ours.lstrip("*").lower(), retail.lstrip("*").lower()
    os_, rs = ours.startswith("*"), retail.startswith("*")
    if os_ and rs:
        return o in r or r in o
    if os_:
        return o in r
    if rs:
        return r in o
    return o == r


def retail_collisions(sif_text, drivers):
    """Problems between the text-mode drivers and the retail SIF: a map pattern one of its patterns matches (or ours match), a key or a file name it already has,
    and two drivers with one pattern."""
    try:
        add = driver_lines(drivers, sif_text)
    except ValueError as e:
        return [str(e)]
    bad = []
    mine = _maps(add)
    for i, (sec, key, pat) in enumerate(mine):
        for k, v in pairs(sif_text, sec):
            if _clash(pat, v):
                bad.append(f"[{sec}] {key} = {pat!r} matches the retail pattern {k} = {v!r}")
            if k == key:
                bad.append(f"[{sec}] key {key} is a retail key")
        for sec2, key2, pat2 in mine[:i]:
            if sec2 == sec and _clash(pat, pat2):
                bad.append(f"[{sec}] {key} = {pat!r} matches {key2} = {pat2!r}, a pattern of another driver")
    for sec, lines in add.items():
        if sec.lower().startswith(("map.", "sourcedisksfiles", "files.")):
            continue
        have = {k for k, _ in pairs(sif_text, sec)}
        bad += [f"[{sec}] key {l.partition('=')[0].strip()} is already in the retail file" for l in lines if l.partition("=")[0].strip().lower() in have]
    taken = {k for sec in ("SourceDisksFiles", "SourceDisksFiles.mips") for k, _ in pairs(sif_text, sec)}
    bad += [f"{l.partition('=')[0].strip()} is a retail source file" for l in add.get("SourceDisksFiles.mips", []) if l.partition("=")[0].strip().lower() in taken]
    return bad


def extended(sif, drivers):
    """The retail TXTSETUP.SIF (bytes) with the drivers' lines inserted, as bytes in the file's own line endings."""
    text = sif.decode("latin-1")
    bad = retail_collisions(text, drivers)
    if bad:
        raise ValueError("; ".join(bad))
    return extend(text, driver_lines(drivers, text)).encode("latin-1")
