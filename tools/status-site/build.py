# /// script
# requires-python = ">=3.11"
# dependencies = ["markdown>=3.6"]
# ///
"""Build a static status site for shoji from origin/main: one card per machine, every notebook rendered."""
import html, re, shutil, subprocess, sys, tarfile, io, pathlib, datetime
import markdown

REPO = pathlib.Path(sys.argv[1])
OUT = pathlib.Path(sys.argv[2])

MACHINES = [
    ("Origin 200", "origint", "origin200", "OrigiNT"),
    ("Origin 2000", "origint", "origin2000", "OrigiNT"),
    ("Origin 300", "ip35", "origin300", "OrigiNT (IP35)"),
    ("Octane", "octane", "octane", "OrigiNT (IP30), emulator only"),
    ("Indy", "windy", "indy", "Windy"),
    ("O2", "windo2", "o2", "windo2"),
    ("O2 PROM rebuild", "prom", "", "PROM"),
]
NOTEBOOKS = ["origint", "windy", "windo2", "ip35", "octane", "prom", "shared"]

def git(*a):
    return subprocess.run(["git", "-C", str(REPO), *a], check=True, capture_output=True).stdout

git("fetch", "-q", "origin")
head = git("rev-parse", "--short", "origin/main").decode().strip()
subject = git("log", "-1", "--format=%s", "origin/main").decode().strip()
tmp = OUT.with_name(OUT.name + ".new")
shutil.rmtree(tmp, ignore_errors=True)
tmp.mkdir(parents=True)
tarfile.open(fileobj=io.BytesIO(git("archive", "origin/main", "docs")), mode="r:").extractall(tmp, filter="data")
docs = tmp / "docs"

CSS = """
:root{--bg:#f6f7f9;--fg:#1d2330;--card:#fff;--muted:#5b6475;--line:#dde1e8;--accent:#0b62d6}
@media (prefers-color-scheme:dark){:root{--bg:#12151b;--fg:#e6e9ef;--card:#1b2029;--muted:#9aa3b2;--line:#2c3340;--accent:#6aa8ff}}
body{margin:0;font:15px/1.5 system-ui,sans-serif;background:var(--bg);color:var(--fg)}
header{padding:16px 24px;border-bottom:1px solid var(--line)}header h1{margin:0;font-size:20px}
header p{margin:4px 0 0;color:var(--muted);font-size:13px}nav a{margin-right:14px}
a{color:var(--accent)}main{padding:16px 24px;max-width:1200px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(340px,1fr));gap:16px}
.card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:14px}
.card h2{margin:0 0 6px;font-size:17px}.card .port{color:var(--muted);font-size:13px}
.card img{width:100%;border-radius:6px;border:1px solid var(--line);margin-top:8px;image-rendering:auto}
.card .latest{font-size:14px}.nb img{max-width:100%;border:1px solid var(--line);border-radius:6px}
.nb li{margin-bottom:10px}code{font-size:13px}.shots{display:flex;flex-wrap:wrap;gap:8px}
.shots a img{height:120px;width:auto}
"""

def page(title, body):
    nav = '<nav><a href="index.html">Status</a>' + "".join(f'<a href="{n}.html">{n}</a>' for n in NOTEBOOKS) + "</nav>"
    when = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    return (f"<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>"
            f"<title>{html.escape(title)}</title><style>{CSS}</style><header><h1>shoji: Windows NT on SGI</h1>"
            f"<p>main {head}: {html.escape(subject)} · built {when}</p>{nav}</header><main>{body}</main>")

def first_entry(nb_text, key):
    for block in re.split(r"\n(?=- \*\*)", nb_text):
        if block.startswith("- **") and (not key or key in block.lower()):
            m = re.match(r"- \*\*(.+?)\*\*", block)
            return m.group(1) if m else block[:200]
    return ""

cards = []
for name, nb, key, port in MACHINES:
    text = (docs / "notebooks" / f"{nb}.md").read_text()
    latest = first_entry(text, key)
    imgs = sorted((docs / "notebooks" / nb).glob(f"{key}*.png") if key else (docs / "notebooks" / nb).glob("*.png"),
                  key=lambda p: ("desktop" not in p.name, "logon" not in p.name, p.name))
    img = f'<a href="notebooks/{nb}/{imgs[0].name}"><img src="notebooks/{nb}/{imgs[0].name}" alt="{html.escape(imgs[0].name)}"></a>' if imgs else ""
    cards.append(f'<div class=card><h2>{name}</h2><div class=port>{port} · <a href="{nb}.html">notebook</a></div>'
                 f'<div class=latest>{html.escape(latest)}</div>{img}</div>')

shots = []
for nb in NOTEBOOKS:
    for p in sorted((docs / "notebooks" / nb).glob("*.png")):
        shots.append(f'<a href="notebooks/{nb}/{p.name}" title="{nb}/{p.name}"><img src="notebooks/{nb}/{p.name}" alt="{p.name}"></a>')

(tmp / "index.html").write_text(page("shoji status",
    f'<div class=grid>{"".join(cards)}</div><h2>All screenshots</h2><div class=shots>{"".join(shots)}</div>'))

for nb in NOTEBOOKS:
    md = (docs / "notebooks" / f"{nb}.md").read_text()
    md = re.sub(r"\]\((?!https?:)([^)]+)\)", lambda m: f"](notebooks/{m.group(1)})", md)
    body = markdown.markdown(md, extensions=["fenced_code", "tables"])
    (tmp / f"{nb}.html").write_text(page(f"{nb} notebook", f"<div class=nb>{body}</div>"))

shutil.rmtree(OUT, ignore_errors=True)
(docs).rename(tmp / "_docs") if False else None
shutil.move(str(docs / "notebooks"), str(tmp / "notebooks"))
tmp.rename(OUT)
print("built", OUT, head)
